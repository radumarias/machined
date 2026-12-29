//! Runs the program, watches it, and looks at its folder.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub type Check = Result<(), String>;
pub type Files = BTreeMap<String, Vec<u8>>;

/// How long a command may take before it counts as stuck. It is long, because the machine may be busy.
pub const STUCK: Duration = Duration::from_secs(40);

pub struct Env {
    pub new: PathBuf,
    pub old: PathBuf,
    pub shim: PathBuf,
    pub root: PathBuf,
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Whether a child of ours is stopped or has ended.
pub fn halted(child: &Child) -> bool {
    let stat = fs::read_to_string(format!("/proc/{}/stat", child.id())).unwrap_or_default();
    stat.rsplit(") ").next().and_then(|s| s.chars().next()).is_none_or(|state| "TtZX".contains(state))
}

pub fn go_on(child: &Child) {
    unsafe { kill(child.id() as i32, 18) };
}

/// Waits for a child, but not forever.
pub fn finish(child: Child, what: &str) -> Result<Out, String> {
    let (pid, end) = (child.id(), Instant::now() + STUCK);
    WATCHED.lock().unwrap().push((pid, end));
    let out = child.wait_with_output().unwrap();
    WATCHED.lock().unwrap().retain(|(p, _)| *p != pid);
    if Instant::now() >= end {
        return Err(format!("{what} never ends"));
    }
    Ok(Out { code: out.status.code(), signal: out.status.signal(), stuck: false, out: out.stdout, err: String::from_utf8_lossy(&out.stderr).into_owned() })
}

static WATCHED: Mutex<Vec<(u32, Instant)>> = Mutex::new(Vec::new());

/// Kills what runs too long.
pub fn watch() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(200));
        let now = Instant::now();
        for (pid, _) in WATCHED.lock().unwrap().iter().filter(|(_, end)| *end < now) {
            unsafe { kill(*pid as i32, 9) };
        }
    });
}

/// One check's own space.
pub struct T<'a> {
    pub env: &'a Env,
    pub dir: PathBuf,
    count: Cell<u32>,
}

impl<'a> T<'a> {
    pub fn new(env: &'a Env, id: &str) -> Self {
        let dir = env.root.join(id);
        fs::create_dir_all(&dir).unwrap();
        T { env, dir, count: Cell::new(0) }
    }
    pub fn path(&self, what: &str) -> PathBuf {
        self.count.set(self.count.get() + 1);
        self.dir.join(format!("{what}{}", self.count.get()))
    }
    /// The path of a new store. The folder doesn't exist yet.
    pub fn store(&self) -> PathBuf {
        self.path("store")
    }
    /// A folder with these files.
    pub fn store_of(&self, files: &Files) -> PathBuf {
        let dir = self.store();
        write_files(&dir, files);
        dir
    }
    pub fn new_bin(&self, dir: &Path) -> Cmd<'_> {
        Cmd::new(self, &self.env.new, dir)
    }
    pub fn old_bin(&self, dir: &Path) -> Cmd<'_> {
        Cmd::new(self, &self.env.old, dir)
    }
    /// A store that the old program makes from these `load` lines.
    pub fn old_store(&self, lines: &[u8]) -> PathBuf {
        let dir = self.store();
        self.old_load(&dir, lines);
        dir
    }
    pub fn old_load(&self, dir: &Path, lines: &[u8]) {
        let out = self.old_bin(dir).stdin(lines).run(&["load"]);
        assert!(out.code == Some(0), "the old program can't make the store: {out:?}");
    }
    pub fn drop_dir(&self, dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }
}

pub fn write_files(dir: &Path, files: &Files) {
    fs::create_dir_all(dir).unwrap();
    for (name, data) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
}

/// Everything in the folder, also in folders inside it, but not the empty `lock`.
pub fn read_files(dir: &Path) -> Files {
    fn walk(dir: &Path, prefix: &str, files: &mut Files) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries {
            let entry = entry.unwrap();
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), &format!("{name}/"), files);
            } else if name != "lock" {
                files.insert(name, fs::read(entry.path()).unwrap_or_default());
            }
        }
    }
    let mut files = Files::new();
    walk(dir, "", &mut files);
    files
}

pub struct Cmd<'a> {
    t: &'a T<'a>,
    bin: &'a Path,
    dir: PathBuf,
    stdin: Option<Vec<u8>>,
    env: Vec<(&'static str, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Out {
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub stuck: bool,
    pub out: Vec<u8>,
    pub err: String,
}

impl<'a> Cmd<'a> {
    fn new(t: &'a T<'a>, bin: &'a Path, dir: &Path) -> Self {
        Cmd { t, bin, dir: dir.into(), stdin: None, env: vec![] }
    }
    pub fn stdin(mut self, lines: &[u8]) -> Self {
        self.stdin = Some(lines.to_vec());
        self
    }
    pub fn env(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.env.push((name, value.into()));
        self
    }
    pub fn clock(self, clock: &Clock) -> Self {
        let path = clock.path.to_str().unwrap().to_string();
        self.env("MK_CLOCK", path)
    }
    pub fn fail(self, how: String) -> Self {
        let dir = self.dir.to_str().unwrap().to_string();
        self.env("MK_DIR", dir).env("MK_FAIL", how)
    }
    pub fn trace(self, to: &Path) -> Self {
        let dir = self.dir.to_str().unwrap().to_string();
        self.env("MK_DIR", dir).env("MK_TRACE", to.to_str().unwrap())
    }
    fn command(&self) -> Command {
        let mut c = Command::new(self.bin);
        c.arg(&self.dir);
        if !self.env.is_empty() {
            c.env("LD_PRELOAD", &self.t.env.shim);
            c.envs(self.env.iter().map(|(k, v)| (k, v)));
        }
        c
    }
    pub fn run(self, args: &[&str]) -> Out {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.run_bytes(&args)
    }
    pub fn run_bytes(self, args: &[&[u8]]) -> Out {
        self.run_to(args, Stdio::piped())
    }
    pub fn run_to(self, args: &[&[u8]], stdout: Stdio) -> Out {
        let mut c = self.command();
        c.args(args.iter().map(|a| OsStr::from_bytes(a)));
        let mut lines = None;
        c.stdin(match &self.stdin {
            None => Stdio::null(),
            Some(data) => {
                let path = self.t.path("stdin");
                fs::write(&path, data).unwrap();
                let file = fs::File::open(&path).unwrap();
                lines = Some(path);
                file.into()
            }
        });
        let child = c.stdout(stdout).stderr(Stdio::piped()).spawn().expect("the program doesn't start");
        let pid = child.id();
        let end = Instant::now() + STUCK;
        WATCHED.lock().unwrap().push((pid, end));
        let out = child.wait_with_output().unwrap();
        WATCHED.lock().unwrap().retain(|(p, _)| *p != pid);
        if let Some(path) = lines {
            let _ = fs::remove_file(path);
        }
        Out {
            code: out.status.code(),
            signal: out.status.signal(),
            stuck: out.status.signal() == Some(9) && Instant::now() >= end,
            out: out.stdout,
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }
    /// Starts it and doesn't wait. The caller must.
    pub fn spawn(self, args: &[&str]) -> Child {
        let stdin = match &self.stdin {
            None => Stdio::null(),
            Some(data) => {
                let path = self.t.path("stdin");
                fs::write(&path, data).unwrap();
                fs::File::open(&path).unwrap().into()
            }
        };
        self.command().args(args).stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("the program doesn't start")
    }
    /// `load`, with this end holding the pipe.
    pub fn start_load(self) -> Running {
        let mut child = self
            .command()
            .arg("load")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the program doesn't start");
        let out = child.stdout.take().unwrap();
        let (send, answers) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Running { stdin: child.stdin.take(), child, answers }
    }
}

pub struct Running {
    child: Child,
    pub stdin: Option<ChildStdin>,
    pub answers: Receiver<String>,
}

impl Running {
    /// Sends one line and waits for the answer.
    pub fn ask(&mut self, line: &str) -> Result<String, String> {
        writeln!(self.stdin.as_mut().unwrap(), "{line}").map_err(|e| format!("`load` ended before the line {line:?}: {e}"))?;
        match self.answers.recv_timeout(STUCK) {
            Ok(a) if a.starts_with("ok ") => Ok(a),
            Ok(a) => Err(format!("`load` answered {a:?} to the line {line:?}")),
            Err(RecvTimeoutError::Timeout) => Err(format!("`load` gives no answer to the line {line:?}")),
            Err(_) => Err(format!("`load` ended at the line {line:?}")),
        }
    }
    pub fn end(mut self) -> Option<i32> {
        drop(self.stdin.take());
        self.child.wait().unwrap().code()
    }
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.kill();
    }
}

impl Out {
    /// Crashed or never ended: wrong whatever was asked.
    pub fn died(&self) -> Option<String> {
        if self.stuck {
            return Some("never ends".into());
        }
        if let Some(s) = self.signal {
            return Some(format!("is killed by signal {s}"));
        }
        if self.code == Some(101) || self.err.contains("panicked at") {
            return Some(format!("crashes: {}", short(self.err.as_bytes())));
        }
        None
    }
    pub fn no_crash(&self, what: &str) -> Check {
        self.died().map_or(Ok(()), |d| Err(format!("{what} {d}")))
    }
    /// Exit code 0 and exactly this output.
    pub fn prints(&self, what: &str, expected: &[u8]) -> Check {
        self.no_crash(what)?;
        if self.code == Some(0) && self.out == expected {
            return Ok(());
        }
        Err(format!("{what} gives {}, expected {}", self.show(), short(expected)))
    }
    /// The number after `ok `, and exit code 0.
    pub fn ok(&self, what: &str) -> Result<u64, String> {
        self.no_crash(what)?;
        let text = String::from_utf8_lossy(&self.out);
        let mut numbers = text.lines().filter_map(|l| l.trim_end().strip_prefix("ok ")?.parse().ok());
        match (self.code, numbers.next(), numbers.next()) {
            (Some(0), Some(n), None) => Ok(n),
            _ => Err(format!("{what} gives {}, expected one line `ok <number>`", self.show())),
        }
    }
    /// Like a key that was never there: exit code 1, nothing printed.
    pub fn nothing(&self, what: &str) -> Check {
        self.no_crash(what)?;
        if self.code == Some(1) && self.out.is_empty() {
            return Ok(());
        }
        Err(format!("{what} gives {}, expected nothing and exit code 1, as for a key that was never there", self.show()))
    }
    /// How many lines say `ok`.
    pub fn acks(&self) -> usize {
        self.out.split(|b| *b == b'\n').filter(|l| l.starts_with(b"ok ")).count()
    }
    pub fn show(&self) -> String {
        let err = if self.err.is_empty() { String::new() } else { format!(" ({})", short(self.err.trim().as_bytes())) };
        match self.code {
            Some(c) => format!("exit code {c}, {}{err}", short(&self.out)),
            None => format!("signal {:?}{err}", self.signal),
        }
    }
}

pub fn short(b: &[u8]) -> String {
    let text = String::from_utf8_lossy(&b[..b.len().min(160)]);
    let more = if b.len() > 160 { format!("... ({} bytes)", b.len()) } else { String::new() };
    if b.is_empty() { "nothing".into() } else { format!("{text:?}{more}") }
}

/// The clock that the program sees. Real time goes on from wherever it is set to.
pub struct Clock {
    path: PathBuf,
    start: Instant,
}

impl Clock {
    /// It shows the real time, which is second 0 for `at`.
    pub fn new(t: &T) -> Self {
        let c = Clock { path: t.path("clock"), start: Instant::now() };
        c.write(0, 0);
        c
    }
    fn write(&self, wall: i64, boot: i64) {
        // In one step, because a running program reads it too.
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, format!("{wall} {boot}\n")).unwrap();
        fs::rename(tmp, &self.path).unwrap();
    }
    fn shift(&self, second: i64) -> i64 {
        second - self.start.elapsed().as_secs() as i64
    }
    /// It is now this many seconds after `new`.
    pub fn at(&self, second: i64) -> &Self {
        self.write(self.shift(second), self.shift(second));
        self
    }
    /// The same, but the machine has just started, so the clocks that count from boot are near 0.
    pub fn at_after_reboot(&self, second: i64) -> &Self {
        self.write(self.shift(second), -(1 << 40));
        self
    }
    /// Somebody sets the wall clock. The clocks that count from boot don't notice.
    pub fn set_wall(&self, second: i64) -> &Self {
        self.write(self.shift(second), 0);
        self
    }
    /// The wall clock says this many seconds after 1970 began.
    pub fn set_unix(&self, second: i64) -> &Self {
        let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        self.write(second - real, 0);
        self
    }
}
