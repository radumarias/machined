//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person writes these tests or checks them. No person wrote or approved them.
//!
//! Hidden tests for change 22, `repair`. A separate agent wrote them from the accepted contract and
//! its criteria, without reading any code of the change. The agent that wrote the code never saw this file
//! while it worked. That ended with the change: the file is part of the ordinary tests now, open to everyone.
//! Change 42 corrected S16, S17, S18 and S20 afterwards, and three tests here follow the new text (`COMMITMENT.md`).
//! It needs nothing but the standard library and `minikv`. Its simulated disk is its own, by the
//! rules in `human/contracts/disk.md`, so that no change to the test tools can touch it.
//!
//! A `cN` in a test's name is the number of its criterion. The others are cases that the contract implies.

use minikv::codec::{decode_frame, decode_record};
use minikv::disk::Disk;
use minikv::store::{Error, SetAside, Store};
use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

type Files = BTreeMap<String, Vec<u8>>;
type Pairs = Vec<(Vec<u8>, Vec<u8>)>;

const STORE_FILES: [&str; 4] = ["wal", "wal.synced", "snapshot", "store.tmp"];

// ---------------------------------------------------------------------------------------------
// The real program
// ---------------------------------------------------------------------------------------------

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-hidden-repair-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Dir(dir)
    }
    /// `put k1 v1` to `put k10 v10`, each a command of its own.
    fn ten_writes(name: &str) -> Self {
        let d = Dir::new(name);
        d.puts(1..=10);
        d
    }
    /// `k1` to `k5`, `compact`, `k6` to `k10`.
    fn compacted_after_five(name: &str) -> Self {
        let d = Dir::new(name);
        d.puts(1..=5);
        assert_eq!(d.ok(&["compact"]), "ok 5\n");
        d.puts(6..=10);
        d
    }
    fn puts(&self, writes: std::ops::RangeInclusive<u64>) {
        for i in writes {
            assert_eq!(self.ok(&["put", &format!("k{i}"), &format!("v{i}")]), format!("ok {i}\n"));
        }
    }
    fn run(&self, args: &[&str]) -> Output {
        minikv(&self.0, args)
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out.stderr));
        text(&out.stdout)
    }
    fn code(&self, args: &[&str]) -> Option<i32> {
        self.run(args).status.code()
    }
    /// Stdout and stderr of a `repair` that worked.
    fn repair(&self) -> (String, String) {
        let out = self.run(&["repair"]);
        assert_eq!(out.status.code(), Some(0), "repair: {}", text(&out.stderr));
        (text(&out.stdout), text(&out.stderr))
    }
    fn change(&self, name: &str, how: impl FnOnce(&mut Vec<u8>)) {
        change_file(&self.0.join(name), how);
    }
    fn files(&self) -> Files {
        files_in(&self.0)
    }
    /// `k1` to `k<last>` are there with their values, and nothing else is.
    fn holds_exactly(&self, last: u64) {
        let mut want: Vec<String> = (1..=last).map(|i| format!("k{i}\tv{i}\n")).collect();
        want.sort();
        assert_eq!(self.ok(&["scan"]), want.concat());
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn minikv(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_minikv")).arg(dir).args(args).stdin(Stdio::null()).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn change_file(path: &Path, how: impl FnOnce(&mut Vec<u8>)) {
    let mut bytes = std::fs::read(path).unwrap();
    how(&mut bytes);
    std::fs::write(path, bytes).unwrap();
}

/// Everything in a folder but `lock`.
fn files_in(dir: &Path) -> Files {
    let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    let named = entries.map(|p| (p.file_name().unwrap().to_str().unwrap().to_string(), std::fs::read(&p).unwrap()));
    named.filter(|(name, _)| name != "lock").collect()
}

fn store_files(files: &Files) -> Files {
    files.iter().filter(|(name, _)| STORE_FILES.contains(&name.as_str())).map(|(n, b)| (n.clone(), b.clone())).collect()
}

/// The files with `.damaged-` in their name.
fn aside(files: &Files) -> Files {
    files.iter().filter(|(name, _)| name.contains(".damaged-")).map(|(n, b)| (n.clone(), b.clone())).collect()
}

/// What has to be set aside: each file of the store, whole, with this number.
fn copies(before: &Files, number: u64) -> Files {
    store_files(before).into_iter().map(|(name, bytes)| (format!("{name}.damaged-{number}"), bytes)).collect()
}

/// Where each frame of a log starts, and where the last one ends.
fn frame_starts(wal: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    while let Ok((_, used)) = decode_frame(&wal[starts[starts.len() - 1]..]) {
        starts.push(starts[starts.len() - 1] + used);
    }
    starts
}

/// Changes a byte in the middle of the `n`th frame of a log, counted from 1.
fn damage_frame(n: usize) -> impl Fn(&mut Vec<u8>) {
    move |wal| {
        let starts = frame_starts(wal);
        assert!(starts.len() > n, "the log has no frame {n}");
        wal[(starts[n - 1] + starts[n]) / 2] ^= 0x55;
    }
}

#[allow(clippy::ptr_arg)]
fn damage_middle(bytes: &mut Vec<u8>) {
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
}

#[allow(clippy::ptr_arg)]
fn damage_all(bytes: &mut Vec<u8>) {
    bytes.iter_mut().for_each(|b| *b ^= 0xA5);
}

fn given_up(number: u64, writes: u64) -> String {
    let writes = if writes == 1 { "1 write was".to_string() } else { format!("{writes} writes were") };
    format!("minikv: files were set aside with the number {number}, and at least {writes} given up\n")
}

fn cant_tell(number: u64) -> String {
    format!("minikv: files were set aside with the number {number}, and minikv can't tell whether writes are missing\n")
}

// rule: S16 v2
#[test]
fn s16_c1_the_example_from_the_brief() {
    let d = Dir::ten_writes("c1");
    d.change("wal", damage_frame(7));
    assert_eq!(d.code(&["get", "k1"]), Some(3));
    assert_eq!(d.repair().0, "ok 6\n");
    for i in 1..=6 {
        assert_eq!(d.ok(&["get", &format!("k{i}")]), format!("v{i}\n"));
    }
    for i in 7..=10 {
        let out = d.run(&["get", &format!("k{i}")]);
        assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0), "k{i}");
    }
    assert_eq!(d.ok(&["put", "k7", "new"]), "ok 7\n");
    assert_eq!(d.ok(&["get", "k7"]), "new\n");
}

// rule: S20 v3
#[test]
fn s20_c1_it_says_how_many_writes_were_given_up() {
    let d = Dir::ten_writes("c1-said");
    d.change("wal", damage_frame(7));
    assert_eq!(d.repair(), ("ok 6\n".into(), given_up(1, 4)));
}

// rule: S20 v3
#[test]
fn s20_one_write_is_not_called_writes() {
    let d = Dir::ten_writes("one");
    d.change("wal", damage_frame(10));
    assert_eq!(d.repair(), ("ok 9\n".into(), given_up(1, 1)));
    d.holds_exactly(9);
}

// rule: S17 v3
#[test]
fn s17_c2_nothing_is_destroyed() {
    let d = Dir::ten_writes("c2");
    d.change("wal", damage_frame(7));
    let first = d.files();
    assert_eq!(d.repair().0, "ok 6\n");
    assert_eq!(aside(&d.files()), copies(&first, 1));

    d.change("wal", damage_frame(3));
    let second = d.files();
    assert_eq!(d.repair(), ("ok 2\n".into(), given_up(2, 4)));
    let mut want = copies(&first, 1);
    want.extend(copies(&second, 2));
    assert_eq!(aside(&d.files()), want, "S17: both sets of copies, and no copy of a copy");
    d.holds_exactly(2);
}

// rule: S18 v3, S20 v3
#[test]
fn s18_c3_a_store_that_is_fine_stays_as_it_is() {
    let d = Dir::ten_writes("c3");
    let before = d.files();
    assert_eq!(d.repair(), ("ok 10\n".into(), String::new()));
    assert_eq!(d.files(), before);

    d.change("wal", damage_frame(7));
    assert_eq!(d.repair().0, "ok 6\n");
    let repaired = d.files();
    assert_eq!(d.repair(), ("ok 6\n".into(), String::new()));
    assert_eq!(d.files(), repaired);
}

// rule: S18 v3
#[test]
fn s18_a_compacted_store_that_is_fine_stays_as_it_is() {
    let d = Dir::compacted_after_five("fine-compacted");
    for last in ["ok 10\n", "ok 11\n"] {
        let before = d.files();
        assert_eq!(d.repair(), (last.into(), String::new()));
        assert_eq!(d.files(), before);
        d.ok(&["del", "k1"]);
        d.ok(&["compact"]);
    }
}

// rule: S16 v2
#[test]
fn s16_c4_after_a_compaction() {
    let d = Dir::compacted_after_five("c4");
    // The log starts after write 5, so write 8 is its third frame.
    d.change("wal", damage_frame(3));
    assert_eq!(d.repair(), ("ok 7\n".into(), given_up(1, 3)));
    d.holds_exactly(7);
    assert_eq!(d.ok(&["put", "k8", "v8"]), "ok 8\n");
    d.holds_exactly(8);
}

// rule: S16 v2
#[test]
fn s16_c5_damage_in_the_compaction_itself() {
    let d = Dir::compacted_after_five("c5");
    d.change("snapshot", damage_middle);
    assert_eq!(d.repair().0, "ok 0\n");
    assert_eq!(d.ok(&["scan"]), "");
    assert_eq!(d.ok(&["put", "a", "1"]), "ok 1\n");
    assert_eq!(d.ok(&["scan"]), "a\t1\n");
}

// rule: S17 v3
#[test]
fn s17_c5_the_files_of_a_compacted_store_are_kept() {
    let d = Dir::compacted_after_five("c5-kept");
    d.change("snapshot", damage_middle);
    let before = d.files();
    d.repair();
    let after = d.files();
    assert_eq!(after.get("snapshot.damaged-1"), before.get("snapshot"));
    assert_eq!(after.get("wal.damaged-1"), before.get("wal"));
    assert_eq!(aside(&after), copies(&before, 1));
}

// rule: S16 v2
#[test]
fn s16_c6_a_cut_log_and_a_missing_log() {
    let d = Dir::ten_writes("c6-cut");
    d.change("wal", |wal| wal.truncate(frame_starts(wal)[6]));
    assert_eq!(d.repair(), ("ok 6\n".into(), given_up(1, 4)));
    d.holds_exactly(6);

    let d = Dir::ten_writes("c6-missing");
    std::fs::remove_file(d.0.join("wal")).unwrap();
    let before = d.files();
    assert_eq!(d.repair(), ("ok 0\n".into(), given_up(1, 10)));
    d.holds_exactly(0);
    assert_eq!(aside(&d.files()), copies(&before, 1));
}

// rule: S16 v2
#[test]
fn s16_c6_a_damaged_note_costs_no_write() {
    let d = Dir::ten_writes("c6-note");
    d.change("wal.synced", damage_all);
    assert_eq!(d.repair().0, "ok 10\n");
    d.holds_exactly(10);
    let d = Dir::compacted_after_five("c6-note-compacted");
    d.change("wal.synced", damage_all);
    assert_eq!(d.repair().0, "ok 10\n");
    d.holds_exactly(10);
}

// rule: S20 v3
#[test]
fn s20_c6_a_damaged_note_leaves_the_question_open() {
    let d = Dir::ten_writes("c6-open");
    d.change("wal.synced", damage_all);
    assert_eq!(d.repair(), ("ok 10\n".into(), cant_tell(1)));
}

// rule: S17 v3
#[test]
fn s17_all_files_of_one_repair_get_a_number_that_no_older_copy_has() {
    // The number 1 is taken by a file that this store doesn't even have now.
    for (taken, number) in [("snapshot.damaged-1", 2), ("wal.synced.damaged-2", 1), ("store.tmp.damaged-1", 2)] {
        let d = Dir::ten_writes("number");
        d.change("wal", damage_frame(7));
        let before = d.files();
        std::fs::write(d.0.join(taken), "from an earlier repair").unwrap();
        assert_eq!(d.repair(), ("ok 6\n".into(), given_up(number, 4)), "with {taken}");
        let mut want = copies(&before, number);
        want.insert(taken.into(), b"from an earlier repair".to_vec());
        assert_eq!(aside(&d.files()), want, "with {taken}");
    }
}

// rule: S17 v3
#[test]
fn s17_a_leftover_store_tmp_is_kept_and_other_files_are_left_alone() {
    let d = Dir::ten_writes("leftover");
    d.change("wal", damage_frame(7));
    std::fs::write(d.0.join("store.tmp"), "half of something").unwrap();
    std::fs::write(d.0.join("notes.txt"), "not from minikv").unwrap();
    let before = d.files();
    assert_eq!(d.repair().0, "ok 6\n");
    let after = d.files();
    assert_eq!(aside(&after), copies(&before, 1));
    assert_eq!(after.get("store.tmp.damaged-1").map(Vec::as_slice), Some(&b"half of something"[..]));
    assert_eq!(after.get("notes.txt"), before.get("notes.txt"));
}

/// Nothing on stdout, a message on stderr, exit code 3.
fn refused(out: &Output) {
    assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(3), ""));
    assert!(!text(&out.stderr).trim().is_empty(), "S21: no message");
}

// rule: S21 v2
#[test]
fn s21_c10_no_store_there() {
    let d = Dir::new("c10");
    refused(&d.run(&["repair"]));
    assert!(!d.0.exists(), "S21: repair made the folder");
    let deeper = d.0.join("a").join("b");
    refused(&minikv(&deeper, &["repair"]));
    assert!(!d.0.exists(), "S21: repair made a folder on the way");

    std::fs::create_dir_all(&d.0).unwrap();
    refused(&d.run(&["repair"]));
    assert_eq!(d.files(), Files::new());
    let lock = d.0.join("lock");
    assert!(!lock.exists() || std::fs::read(&lock).unwrap().is_empty(), "S21: a lock with something in it");
    // The folder is as good as new for the other commands.
    assert_eq!(d.ok(&["put", "a", "1"]), "ok 1\n");
}

// rule: S21 v2
#[test]
fn s21_other_files_make_no_store() {
    let d = Dir::new("others");
    std::fs::create_dir_all(&d.0).unwrap();
    for name in ["notes.txt", "raft", "store.tmp", "wal.damaged-1"] {
        std::fs::write(d.0.join(name), name).unwrap();
        let before = d.files();
        refused(&d.run(&["repair"]));
        assert_eq!(d.files(), before, "with {name}");
    }
}

// ---------------------------------------------------------------------------------------------
// Real nodes
// ---------------------------------------------------------------------------------------------

struct Cluster {
    dir: PathBuf,
    addrs: Vec<String>,
    nodes: Vec<Option<Child>>,
}

impl Cluster {
    /// Three nodes with ten writes that every one of them has. Then node 2 is stopped.
    fn with_node_2_stopped(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-hidden-repair-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let held: Vec<TcpListener> = (0..3).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
        let addrs = held.iter().map(|l| l.local_addr().unwrap().to_string()).collect();
        drop(held);
        let mut c = Cluster { dir, addrs, nodes: vec![None, None, None] };
        (0..3).for_each(|id| c.up(id));
        for i in 1..=10 {
            c.write(&format!("put k{i} v{i}"));
        }
        for id in 0..3 {
            assert!(c.answers(id, "get k10", "value v10", Duration::from_secs(10)), "node {id} never got k10");
        }
        let mut node = c.nodes[2].take().unwrap();
        node.kill().unwrap();
        node.wait().unwrap();
        c
    }
    fn folder(&self, id: usize) -> PathBuf {
        self.dir.join(id.to_string())
    }
    fn up(&mut self, id: usize) {
        let child = Command::new(env!("CARGO_BIN_EXE_minikv"))
            .arg(self.folder(id))
            .args(["node", &id.to_string(), &self.addrs.join(",")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        self.nodes[id] = Some(child);
    }
    fn ask(&self, id: usize, line: &str) -> Option<String> {
        let mut conn = TcpStream::connect(&self.addrs[id]).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        writeln!(conn, "{line}").ok()?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).ok()?;
        Some(answer.trim_end().to_string())
    }
    fn answers(&self, id: usize, line: &str, want: &str, within: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < within {
            if self.ask(id, line).as_deref() == Some(want) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
    fn write(&self, line: &str) {
        let start = Instant::now();
        while !(0..3).any(|id| self.ask(id, line).is_some_and(|a| a.starts_with("ok "))) {
            assert!(start.elapsed() < Duration::from_secs(15), "no node took {line:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        for node in self.nodes.iter_mut().flatten() {
            let _ = node.kill();
            let _ = node.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rafts(files: &Files) -> Files {
    files.iter().filter(|(name, _)| name.starts_with("raft")).map(|(n, b)| (n.clone(), b.clone())).collect()
}

// rule: S17 v3, S16 v2, S18 v3
#[test]
fn s17_c8_a_nodes_store_that_the_other_commands_take() {
    let mut c = Cluster::with_node_2_stopped("c8");
    let folder = c.folder(2);
    change_file(&folder.join("wal"), damage_frame(7));
    let before = files_in(&folder);
    let out = minikv(&folder, &["repair"]);
    assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(0), "ok 6\n"), "{}", text(&out.stderr));
    let after = files_in(&folder);
    assert_eq!(after.get("wal.damaged-1"), before.get("wal"));
    assert_eq!(aside(&after), copies(&before, 1));
    assert_eq!(rafts(&after), rafts(&before), "repair touched the node's own files");
    c.up(2);
    assert!(c.answers(2, "get k10", "value v10", Duration::from_secs(5)));
}

// rule: S16 v2
#[test]
fn s16_c9_a_nodes_store_that_is_refused() {
    let mut c = Cluster::with_node_2_stopped("c9");
    let folder = c.folder(2);
    assert_eq!(minikv(&folder, &["compact"]).status.code(), Some(0));
    change_file(&folder.join("snapshot"), damage_middle);
    assert_eq!(minikv(&folder, &["get", "k1"]).status.code(), Some(3));
    let before = files_in(&folder);
    let out = minikv(&folder, &["repair"]);
    assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(0), "ok 0\n"), "{}", text(&out.stderr));
    assert_eq!(rafts(&files_in(&folder)), rafts(&before), "repair touched the node's own files");
    c.up(2);
    let start = Instant::now();
    for (line, want) in [("get k1", "value v1"), ("get k10", "value v10")] {
        assert!(c.answers(2, line, want, Duration::from_secs(5).saturating_sub(start.elapsed())), "{line}");
    }
}

// ---------------------------------------------------------------------------------------------
// A disk that loses power
// ---------------------------------------------------------------------------------------------

#[derive(Clone)]
enum Change {
    Append(Vec<u8>),
    Truncate(usize),
}

#[derive(Clone, Default)]
struct Content {
    durable: Vec<u8>,
    pending: Vec<Change>,
    /// A sync failed. Later ones say Ok, and what was pending is still not durable.
    lying: bool,
}

fn apply(bytes: &mut Vec<u8>, change: &Change) {
    match change {
        Change::Append(more) => bytes.extend(more),
        Change::Truncate(len) => bytes.truncate(*len),
    }
}

impl Content {
    fn now(&self) -> Vec<u8> {
        let mut bytes = self.durable.clone();
        self.pending.iter().for_each(|c| apply(&mut bytes, c));
        bytes
    }
}

type Names = BTreeMap<String, usize>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    /// This call and all later ones fail, until the power is back.
    Power,
    /// Only this call fails.
    Once,
}

#[derive(Clone, Default)]
struct Inner {
    contents: Vec<Content>,
    names: Names,
    /// The names as they were after each change that isn't durable yet. The first is the durable state.
    history: Vec<Names>,
    calls: usize,
    fault: Option<(usize, Fault)>,
    off: bool,
    unreadable: Option<String>,
}

impl Inner {
    fn call(&mut self) -> io::Result<()> {
        let this = self.calls;
        self.calls += 1;
        match self.fault {
            _ if self.off => Err(io::Error::other("no power")),
            Some((at, fault)) if at == this => {
                self.off = fault == Fault::Power;
                Err(io::Error::other("this call fails"))
            }
            _ => Ok(()),
        }
    }
    fn id(&self, name: &str) -> io::Result<usize> {
        self.names.get(name).copied().ok_or_else(|| io::ErrorKind::NotFound.into())
    }
    fn renamed(&mut self, change: impl FnOnce(&mut Names)) {
        change(&mut self.names);
        self.history.push(self.names.clone());
    }
}

/// A handle: clones share the disk. `fork` makes another one.
#[derive(Clone)]
struct Sim(Rc<RefCell<Inner>>);

impl Sim {
    fn new() -> Self {
        Self::with(&Files::new())
    }
    /// A disk on which these files are durable.
    fn with(files: &Files) -> Self {
        let names: Names = files.keys().enumerate().map(|(id, name)| (name.clone(), id)).collect();
        let contents = files.values().map(|b| Content { durable: b.clone(), ..Content::default() }).collect();
        Sim(Rc::new(RefCell::new(Inner { contents, history: vec![names.clone()], names, ..Inner::default() })))
    }
    fn inner(&self) -> RefMut<'_, Inner> {
        self.0.borrow_mut()
    }
    fn fork(&self) -> Self {
        Sim(Rc::new(RefCell::new(self.inner().clone())))
    }
    fn files(&self) -> Files {
        let d = self.inner();
        d.names.iter().map(|(name, id)| (name.clone(), d.contents[*id].now())).collect()
    }
    fn calls(&self) -> usize {
        self.inner().calls
    }
    /// The call after `n` more fails.
    fn fail_after(&self, n: usize, fault: Fault) {
        let mut d = self.inner();
        d.fault = Some((d.calls + n, fault));
    }
    /// The names that a power cut can't take away any more.
    fn durable_names(&self) -> Vec<String> {
        self.inner().history[0].keys().cloned().collect()
    }
    /// Whether a power cut now would leave every name as it is, for the same file.
    fn names_survive(&self) -> bool {
        let d = self.inner();
        d.history[0] == d.names
    }
    /// Only the process ended. The files are as it left them, durable or not.
    fn restart(self) -> Self {
        {
            let mut d = self.inner();
            d.fault = None;
            d.off = false;
        }
        self
    }
    /// The power goes and comes back. With no chance given, everything that wasn't synced is gone.
    /// Otherwise a part of it stays, and the last append may be torn.
    fn power_cut(self, mut chance: Option<Chance>) -> Self {
        {
            let mut d = self.inner();
            for content in &mut d.contents {
                let pending = std::mem::take(&mut content.pending);
                content.lying = false;
                let Some(chance) = &mut chance else { continue };
                let kept = chance.below(pending.len() + 1);
                pending[..kept].iter().for_each(|c| apply(&mut content.durable, c));
                if let Some(Change::Append(bytes)) = pending.get(kept) {
                    let cut = chance.below(bytes.len() + 1);
                    content.durable.extend(&bytes[..cut]);
                    if chance.below(2) == 0 {
                        content.durable.resize(content.durable.len() + bytes.len() - cut, 0);
                    }
                }
            }
            let kept = chance.map_or(0, |mut c| c.below(d.history.len()));
            let names = d.history[kept].clone();
            d.history = vec![names.clone()];
            d.names = names;
        }
        self.restart()
    }
}

impl Disk for Sim {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut d = self.inner();
        d.call()?;
        if d.unreadable.as_deref() == Some(name) {
            return Err(io::Error::other("a bad sector"));
        }
        Ok(d.names.get(name).map(|id| d.contents[*id].now()))
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut d = self.inner();
        let result = d.call();
        // A failed append may have written a part, or made only the file.
        let written = if result.is_ok() { data } else { &data[..data.len() / 2] };
        let id = match d.names.get(name) {
            Some(id) => *id,
            None => {
                d.contents.push(Content::default());
                let id = d.contents.len() - 1;
                d.renamed(|names| {
                    names.insert(name.into(), id);
                });
                id
            }
        };
        d.contents[id].pending.push(Change::Append(written.to_vec()));
        result
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        let mut d = self.inner();
        let id = d.id(name)?;
        d.call()?;
        if len as usize > d.contents[id].now().len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        d.contents[id].pending.push(Change::Truncate(len as usize));
        Ok(())
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.inner();
        let id = d.id(name)?;
        if let Err(e) = d.call() {
            d.contents[id].lying = true;
            return Err(e);
        }
        if !d.contents[id].lying {
            d.contents[id].durable = d.contents[id].now();
            d.contents[id].pending.clear();
        }
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let mut d = self.inner();
        let id = d.id(from)?;
        d.call()?;
        d.renamed(|names| {
            names.remove(from);
            names.insert(to.into(), id);
        });
        Ok(())
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.inner();
        d.call()?;
        d.renamed(|names| {
            names.remove(name);
        });
        Ok(())
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        let mut d = self.inner();
        d.call()?;
        d.history = vec![d.names.clone()];
        Ok(())
    }
}

/// Numbers that look random and are the same in each run.
#[derive(Clone, Copy)]
struct Chance(u64);

impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

// ---------------------------------------------------------------------------------------------
// Stores on that disk
// ---------------------------------------------------------------------------------------------

const WRITES: u64 = 10;

/// Write number `n`: a key, and its value or a delete. Later writes change what earlier ones did.
fn nth(n: u64) -> (&'static [u8], Option<&'static [u8]>) {
    match n {
        1 => (b"a", Some(b"one")),
        2 => (b"b", Some(b"two")),
        3 => (b"a", Some(b"three, longer than before")),
        4 => (b"b", None),
        5 => (b"c", Some(b"")),
        6 => (b"b", Some(b"six")),
        7 => (b"a", None),
        8 => (b"d", Some(b"eight")),
        9 => (b"c", Some(b"nine")),
        10 => (b"nobody", None),
        _ => (b"later", Some(b"x")),
    }
}

/// The pairs after the first `p` writes.
fn pairs(p: u64) -> Pairs {
    let mut map = BTreeMap::new();
    for (key, value) in (1..=p).map(nth) {
        match value {
            Some(value) => drop(map.insert(key.to_vec(), value.to_vec())),
            None => drop(map.remove(key)),
        }
    }
    map.into_iter().collect()
}

fn write_nth(s: &mut Store<Sim>, n: u64) {
    let (key, value) = nth(n);
    let seq = match value {
        Some(value) => s.put(key, value),
        None => s.delete(key),
    };
    assert_eq!(seq.unwrap(), n);
}

fn is_exactly(s: &Store<Sim>, p: u64) -> bool {
    s.last_seq() == p && s.scan(b"", None) == pairs(p)
}

/// A store on a disk, and what is known about it.
#[derive(Clone)]
struct Case {
    what: String,
    files: Files,
    /// The number of the last write that a `sync` or a `compact` made safe.
    synced: u64,
    /// The `snapshot` files that are whole, with the last write in each.
    snapshots: Vec<(Vec<u8>, u64)>,
}

/// Ten writes: a compaction after write `compacted` if it isn't 0, and a sync after each write or none.
fn case(compacted: u64, sync: bool) -> Case {
    let disk = Sim::new();
    let mut s = Store::open(disk.clone()).unwrap();
    let (mut synced, mut snapshots) = (0, vec![]);
    for n in 1..=WRITES {
        write_nth(&mut s, n);
        if sync {
            s.sync().unwrap();
            synced = n;
        }
        if n == compacted {
            s.compact().unwrap();
            synced = n;
            snapshots.push((disk.files()["snapshot"].clone(), n));
        }
    }
    Case { what: format!("compacted after {compacted}, synced {sync}"), files: disk.files(), synced, snapshots }
}

/// Stores that a power cut in the middle of `compact` left behind, one for each moment.
fn cut_compactions(before: Case) -> Vec<Case> {
    let whole = Sim::with(&before.files);
    let mut s = Store::open(whole.clone()).unwrap();
    let start = whole.calls();
    s.compact().unwrap();
    let calls = whole.calls() - start;
    let mut snapshots = before.snapshots.clone();
    snapshots.push((whole.files()["snapshot"].clone(), WRITES));
    let mut cases = vec![];
    for at in 0..calls {
        let disk = Sim::with(&before.files);
        let mut s = Store::open(disk.clone()).unwrap();
        disk.fail_after(at, Fault::Power);
        assert!(s.compact().is_err());
        for (cut, chance) in [("all", None), ("some", Some(Chance(at as u64)))] {
            let files = disk.fork().power_cut(chance).files();
            let what = format!("{}, power cut at call {at} of a compaction, {cut} lost", before.what);
            cases.push(Case { what, files, synced: before.synced, snapshots: snapshots.clone() });
        }
    }
    cases
}

fn all_cases() -> Vec<Case> {
    let mut cases = vec![case(0, true), case(5, true), case(WRITES, true), case(0, false), case(5, false)];
    cases.extend(cut_compactions(case(0, true)));
    cases.extend(cut_compactions(case(5, true)));
    cases
}

impl Case {
    fn with(&self, how: &str, change: impl FnOnce(&mut Files)) -> Case {
        let mut case = self.clone();
        change(&mut case.files);
        case.what = format!("{}; {how}", self.what);
        case
    }
    /// S16, from the words of the contract: how many writes from the first one on can be read.
    fn readable(&self) -> u64 {
        let whole = |bytes: &Vec<u8>| self.snapshots.iter().find(|(good, _)| bytes.starts_with(good));
        let mut p = self.files.get("snapshot").and_then(whole).map_or(0, |(_, last)| *last);
        let wal = self.files.get("wal").map_or(&[][..], Vec::as_slice);
        for start in frame_starts(wal) {
            let Ok((payload, _)) = decode_frame(&wal[start..]) else { break };
            match decode_record(payload) {
                Ok(rec) if rec.seq <= p => {}
                Ok(rec) if rec.seq == p + 1 => p += 1,
                _ => break,
            }
        }
        p
    }
    /// S18: `open` takes it, nothing would be cut off the log, and every entry of the note is whole.
    fn is_fine(&self) -> bool {
        Store::open(Sim::with(&self.files)).is_ok() && !self.has_bad_end() && !note_is_broken(&self.files)
    }
    /// Whether the log ends in something that is no whole write, so that a repair would cut it off.
    fn has_bad_end(&self) -> bool {
        self.files.get("wal").is_some_and(|wal| frame_starts(wal).last() != Some(&wal.len()))
    }
}

/// Whether an entry of the note is damaged or only half there. Each entry is a frame. The contract leaves
/// the form of the note to the author. If it changes, whole notes look broken here and the tests say so.
fn note_is_broken(files: &Files) -> bool {
    files.get("wal.synced").is_some_and(|note| frame_starts(note).last() != Some(&note.len()))
}

/// One of the store's files damaged in each way in turn: every byte, every length, gone, more at the end.
fn each_damage(case: &Case, mut check: impl FnMut(&Case, &str)) {
    for name in ["wal", "wal.synced", "snapshot"] {
        let Some(bytes) = case.files.get(name) else { continue };
        let changed = |how: String, new: Vec<u8>| case.with(&how, |f| drop(f.insert(name.into(), new)));
        for i in 0..bytes.len() {
            let mut new = bytes.clone();
            new[i] ^= 1 + (i % 255) as u8;
            check(&changed(format!("byte {i} of {name} damaged"), new), name);
            check(&changed(format!("{name} cut to {i} bytes"), bytes[..i].to_vec()), name);
        }
        let more = [&bytes[..], &[7; 5]].concat();
        check(&changed(format!("5 more bytes in {name}"), more), name);
        check(&case.with(&format!("{name} gone"), |f| drop(f.remove(name))), name);
    }
}

fn repaired(case: &Case) -> (Sim, Store<Sim>, Option<SetAside>) {
    let disk = Sim::with(&case.files);
    match Store::repair(disk.clone()) {
        Ok((store, set_aside)) => (disk, store, set_aside),
        Err(e) => panic!("{}: {e}", case.what),
    }
}

fn nothing_there(files: &Files) -> bool {
    !["wal", "wal.synced", "snapshot"].iter().any(|name| files.contains_key(*name))
}

// rule: S16 v2
#[test]
fn s16_c1_the_example_on_a_simulated_disk() {
    let case = case(0, true).with("write 7 damaged", |f| damage_frame(7)(f.get_mut("wal").unwrap()));
    assert!(matches!(Store::open(Sim::with(&case.files)), Err(Error::Corrupt(_))));
    let (_, mut s, _) = repaired(&case);
    assert!(is_exactly(&s, 6));
    write_nth(&mut s, 7);
    assert!(is_exactly(&s, 7));
}

// rule: S16 v2
#[test]
fn s16_any_damage_keeps_every_write_up_to_it() {
    for start in all_cases() {
        each_damage(&start, |case, _| {
            if nothing_there(&case.files) {
                return;
            }
            let p = case.readable();
            let (disk, mut s, _) = repaired(case);
            assert!(is_exactly(&s, p), "S16: {}: {p} writes can be read, the store has {}", case.what, s.last_seq());
            // S2, S3 and S4 go on from there.
            write_nth(&mut s, p + 1);
            s.sync().unwrap();
            drop(s);
            let mut s = Store::open(disk.clone().power_cut(None)).unwrap_or_else(|e| panic!("{}: {e}", case.what));
            assert!(is_exactly(&s, p + 1), "S16: {}: a write after the repair is gone", case.what);
            s.compact().unwrap();
            drop(s);
            assert!(is_exactly(&Store::open(disk).unwrap(), p + 1), "S16: {}: after a compaction", case.what);
        });
    }
}

// rule: S16 v2
#[test]
fn s16_two_damaged_files_and_garbage() {
    let base = case(5, true);
    let both = base.with("log and snapshot damaged", |f| {
        damage_frame(2)(f.get_mut("wal").unwrap());
        damage_middle(f.get_mut("snapshot").unwrap());
    });
    let note = base.with("log and note damaged", |f| {
        damage_frame(2)(f.get_mut("wal").unwrap());
        damage_all(f.get_mut("wal.synced").unwrap());
    });
    let alone = base.with("only the log is left", |f| f.retain(|name, _| name == "wal"));
    let mut cases = vec![both, note, alone];
    let mut chance = Chance(1);
    for round in 0..200 {
        cases.push(base.with(&format!("garbage {round}"), |f| {
            for bytes in f.values_mut() {
                if chance.below(2) == 0 {
                    *bytes = (0..chance.below(80)).map(|_| chance.below(256) as u8).collect();
                }
            }
        }));
    }
    for case in cases {
        let (disk, s, _) = repaired(&case);
        assert!(is_exactly(&s, case.readable()), "S16: {}: the store has {}", case.what, s.last_seq());
        drop(s);
        assert!(is_exactly(&Store::open(disk).unwrap(), case.readable()), "S16: {}: after a reopen", case.what);
    }
}

// rule: S17 v3, S18 v3
#[test]
fn s17_copies_are_made_exactly_when_the_store_is_not_fine() {
    for start in all_cases() {
        each_damage(&start, |case, _| {
            if nothing_there(&case.files) {
                return;
            }
            let (disk, _, set_aside) = repaired(case);
            if case.is_fine() {
                let opened = Sim::with(&case.files);
                drop(Store::open(opened.clone()));
                assert!(set_aside.is_none(), "S18: {}: it is fine, and files were set aside", case.what);
                assert_eq!(disk.files(), opened.files(), "S18: {}: not what `open` does", case.what);
            } else {
                assert_eq!(set_aside.map(|a| a.number), Some(1), "S17: {}", case.what);
                assert_eq!(aside(&disk.files()), copies(&case.files, 1), "S17: {}", case.what);
            }
        });
    }
}

// rule: S18 v3
#[test]
fn s18_what_a_stopped_program_left_is_tidied_up_as_by_open() {
    // Whole writes that were never synced, and compactions that a power cut stopped. Nothing is cut off,
    // and no entry of the note is half there.
    for case in all_cases() {
        assert!(!note_is_broken(&case.files), "{}: not a case for this test", case.what);
        let opened = Sim::with(&case.files);
        drop(Store::open(opened.clone()).unwrap());
        let (disk, s, set_aside) = repaired(&case);
        assert!(is_exactly(&s, WRITES), "S18: {}", case.what);
        assert!(set_aside.is_none(), "S18: {}", case.what);
        assert_eq!(disk.files(), opened.files(), "S18: {}", case.what);
    }
}

// rule: S18 v3
#[test]
fn s18_a_torn_end_is_set_aside_though_the_other_commands_take_the_store() {
    let torn = case(0, true).with("half of write 11", |f| {
        let wal = f.get_mut("wal").unwrap();
        let half = wal[..frame_starts(wal)[1] / 2].to_vec();
        wal.extend(half);
    });
    let unsynced = case(0, false).with("write 7 damaged", |f| damage_frame(7)(f.get_mut("wal").unwrap()));
    for (case, p) in [(torn, 10), (unsynced, 6)] {
        assert!(is_exactly(&Store::open(Sim::with(&case.files)).unwrap(), p));
        let (disk, s, set_aside) = repaired(&case);
        assert!(is_exactly(&s, p), "S18: {}", case.what);
        let set_aside = set_aside.unwrap_or_else(|| panic!("S18: {}: nothing was set aside", case.what));
        assert_eq!((set_aside.number, set_aside.given_up), (1, None), "S20: {}", case.what);
        assert_eq!(aside(&disk.files()), copies(&case.files, 1), "S17: {}", case.what);
    }
}

// rule: S20 v3
#[test]
fn s20_the_answer_goes_by_the_note_as_it_was() {
    for start in all_cases() {
        each_damage(&start, |case, damaged| {
            if nothing_there(&case.files) {
                return;
            }
            let Some(answer) = repaired(case).2 else { return };
            let missing = case.synced.saturating_sub(case.readable());
            if damaged != "wal.synced" {
                assert_eq!(answer.given_up, Some(missing).filter(|n| *n > 0), "S20: {}", case.what);
            } else {
                // Which part of a damaged note can still be read is the author's choice. It may not claim too much.
                assert!(answer.given_up.is_none_or(|n| 0 < n && n <= missing), "S20: {}: {answer:?}", case.what);
            }
        });
    }
}

// rule: S6 v1, S16 v2
#[test]
fn s6_what_repair_kept_is_guarded_as_after_a_sync() {
    // "When `repair` did set files aside, its answer promises as much as a `sync`."
    for (start, p) in [(case(0, true), 6), (case(0, false), 6), (case(5, true), 9), (case(5, false), 9)] {
        let frame = 7 - if p == 9 { 2 } else { 0 };
        let case = start.with("a write damaged", |f| damage_frame(frame)(f.get_mut("wal").unwrap()));
        let (disk, s, set_aside) = repaired(&case);
        assert!(is_exactly(&s, p) && set_aside.is_some(), "{}: {}", case.what, s.last_seq());
        drop(s);
        let mut files = disk.power_cut(None).files();
        damage_frame(frame - 1)(files.get_mut("wal").unwrap());
        let again = Store::open(Sim::with(&files));
        assert!(matches!(again, Err(Error::Corrupt(_))), "S6: {}: later damage goes unnoticed", case.what);
    }
}

// rule: S21 v2
#[test]
fn s21_a_disk_without_a_store_is_refused_and_not_changed() {
    let tmp = Files::from([("store.tmp".to_string(), b"x".to_vec()), ("wal.damaged-1".to_string(), b"y".to_vec())]);
    for files in [Files::new(), tmp] {
        let disk = Sim::with(&files);
        assert!(matches!(Store::repair(disk.clone()), Err(Error::Invalid(_))));
        assert_eq!(disk.files(), files);
    }
}

// rule: S17 v3
#[test]
fn s17_a_file_that_the_disk_cant_read_changes_nothing() {
    let case = case(5, true).with("write 7 damaged", |f| damage_frame(2)(f.get_mut("wal").unwrap()));
    for name in ["wal", "wal.synced", "snapshot"] {
        let disk = Sim::with(&case.files);
        disk.inner().unreadable = Some(name.into());
        assert!(matches!(Store::repair(disk.clone()), Err(Error::Io(_))), "{name} can't be read");
        assert_eq!(disk.files(), case.files, "{name} can't be read");
    }
}

// ---------------------------------------------------------------------------------------------
// Stopped halfway
// ---------------------------------------------------------------------------------------------

/// Damaged stores of different kinds. Each one needs other steps to get well.
fn damaged_cases() -> Vec<Case> {
    let wal = |n: usize| move |f: &mut Files| damage_frame(n)(f.get_mut("wal").unwrap());
    let snapshot = |f: &mut Files| damage_middle(f.get_mut("snapshot").unwrap());
    let mut cases = vec![
        case(0, true).with("write 7 damaged", wal(7)),
        case(0, true).with("write 1 damaged", wal(1)),
        case(0, true).with("log gone", |f| drop(f.remove("wal"))),
        case(0, true).with("note damaged", |f| damage_all(f.get_mut("wal.synced").unwrap())),
        case(0, true).with("only a damaged log is left", |f| {
            wal(7)(f);
            f.remove("wal.synced");
        }),
        case(0, true).with("write 7 damaged, a leftover file and an older copy", |f| {
            wal(7)(f);
            f.insert("store.tmp".into(), b"left over".to_vec());
            f.insert("wal.damaged-1".into(), b"an older copy".to_vec());
        }),
        case(0, false).with("write 7 damaged", wal(7)),
        case(5, true).with("write 8 damaged", wal(3)),
        case(5, true).with("snapshot damaged", snapshot),
        case(5, true).with("snapshot gone", |f| drop(f.remove("snapshot"))),
        case(5, true).with("only a damaged snapshot is left", |f| {
            snapshot(f);
            f.retain(|name, _| name == "snapshot");
        }),
        case(5, true).with("snapshot and write 7 damaged", |f| {
            snapshot(f);
            wal(2)(f);
        }),
    ];
    // The log and the new snapshot both hold everything. Only the snapshot is damaged.
    let both = cut_compactions(case(0, true)).into_iter().find(|c| {
        c.files.contains_key("snapshot") && c.files.get("wal").is_some_and(|wal| !wal.is_empty())
    });
    cases.push(both.expect("a moment with both files").with("snapshot damaged", snapshot));
    cases
}

/// The name of the file that a copy was made from.
fn origin(copy: &str) -> &str {
    copy.split(".damaged-").next().unwrap()
}

/// Whether this is the name of `name`, `.damaged-` and a number.
fn is_copy_of(copy: &str, name: &str) -> bool {
    let number = copy.strip_prefix(name).and_then(|rest| rest.strip_prefix(".damaged-"));
    number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Every file of the store from before is there as a whole, under its old name or set aside.
fn nothing_lost(before: &Files, now: &Files, what: &str) {
    for (name, bytes) in store_files(before) {
        let kept = now.get(&name) == Some(&bytes)
            || now.iter().any(|(n, b)| *b == bytes && is_copy_of(n, &name));
        assert!(kept, "S19: {what}: {name} is lost");
    }
}

/// Every copy that wasn't there before has all the bytes of a file it can have been made from.
fn copies_are_whole(sources: &[&Files], now: &Files, what: &str) {
    for (copy, bytes) in aside(now) {
        let whole = sources.iter().any(|f| f.get(&copy) == Some(&bytes) || f.get(origin(&copy)) == Some(&bytes));
        assert!(whole, "S19: {what}: {copy} is not whole");
    }
}

fn after_a_stop(case: &Case, p: u64, disk: &Sim, what: &str) {
    let stopped = disk.files();
    nothing_lost(&case.files, &stopped, what);
    copies_are_whole(&[&case.files], &stopped, what);
    match Store::open(disk.fork()) {
        Ok(s) => assert!(is_exactly(&s, p), "S19: {what}: `open` gives {} writes, not {p}", s.last_seq()),
        Err(Error::Corrupt(_)) => {}
        Err(e) => panic!("S19: {what}: `open` says {e}"),
    }
    let (s, set_aside) = Store::repair(disk.clone()).unwrap_or_else(|e| panic!("S19: {what}: the next `repair` says {e}"));
    assert!(is_exactly(&s, p), "S19: {what}: the next `repair` gives {} writes, not {p}", s.last_seq());
    drop(s);
    for (copy, bytes) in aside(&stopped) {
        assert_eq!(disk.files().get(&copy), Some(&bytes), "S17: {what}: the next `repair` changed {copy}");
    }
    if set_aside.is_some() {
        finished(case, &stopped, p, disk, what);
        return;
    }
    // The first `repair` had done everything but was told that the disk failed. The next one found a
    // store that is fine (S18). It reports that, and makes sure that the names survive.
    assert!(disk.names_survive(), "S18: {what}: the next `repair` says ok, and a power cut can still take names back");
    let disk = disk.fork().power_cut(None);
    nothing_lost(&case.files, &disk.files(), what);
    copies_are_whole(&[&case.files, &stopped], &disk.files(), what);
    match Store::repair(disk) {
        Ok((s, _)) => assert!(is_exactly(&s, p), "S19: {what}: after one more power cut: {}", s.last_seq()),
        Err(e) => panic!("S19: {what}: after one more power cut `repair` says {e}"),
    }
}

/// `repair` returned. Also a power cut takes nothing back now.
fn finished(case: &Case, stopped: &Files, p: u64, disk: &Sim, what: &str) {
    for cut in [None, Some(Chance(3))] {
        let disk = disk.fork().power_cut(cut);
        nothing_lost(&case.files, &disk.files(), what);
        copies_are_whole(&[&case.files, stopped], &disk.files(), what);
        let s = Store::open(disk).unwrap_or_else(|e| panic!("S19: {what}: after `repair` and a power cut: {e}"));
        assert!(is_exactly(&s, p), "S19: {what}: a power cut after `repair` leaves {} writes", s.last_seq());
    }
}

/// The disk after a stop: only the process ended, or the power went and took more or less with it.
fn endings(disk: &Sim, fault: Fault, cuts: u64) -> Vec<(String, Sim)> {
    let mut all = vec![("everything unsynced lost".to_string(), disk.fork().power_cut(None))];
    all.extend((0..cuts).map(|n| (format!("power cut {n}"), disk.fork().power_cut(Some(Chance(n))))));
    if fault == Fault::Once {
        all.push(("only the process ended".into(), disk.fork().restart()));
    }
    all
}

/// How many disk calls a `repair` of this disk takes when nothing fails.
fn calls_of_repair(disk: &Sim) -> usize {
    let disk = disk.fork();
    let before = disk.calls();
    drop(Store::repair(disk.clone()).unwrap());
    disk.calls() - before
}

// rule: S19 v1
#[test]
fn s19_c7_a_stop_at_every_disk_call() {
    for case in damaged_cases() {
        let p = case.readable();
        let start = Sim::with(&case.files);
        for at in 0..calls_of_repair(&start) {
            for fault in [Fault::Power, Fault::Once] {
                let disk = start.fork();
                disk.fail_after(at, fault);
                let what = format!("{}: {fault:?} at call {at}", case.what);
                match Store::repair(disk.clone()) {
                    Ok((s, _)) => {
                        // It went on without that call. Then everything has to be right all the same.
                        assert!(is_exactly(&s, p), "S19: {what}");
                        drop(s);
                        finished(&case, &case.files, p, &disk, &what);
                    }
                    Err(Error::Io(_)) => {}
                    Err(e) => panic!("S19: {what}: `repair` says {e}"),
                }
                for (ending, disk) in endings(&disk, fault, 8) {
                    after_a_stop(&case, p, &disk, &format!("{what}, {ending}"));
                }
            }
        }
    }
}

// rule: S19 v1
#[test]
fn s19_c7_the_power_goes_right_after_repair_returned() {
    for case in damaged_cases() {
        let (disk, s, _) = repaired(&case);
        drop(s);
        finished(&case, &case.files, case.readable(), &disk, &case.what);
    }
}

// rule: S19 v1, S21 v2
#[test]
fn s19_a_second_stop_in_the_next_repair() {
    // Every pair of moments, so it is the longest test here. The cases don't touch each other and run side by side.
    std::thread::scope(|all| {
        for case in damaged_cases() {
            all.spawn(move || stopped_twice(&case));
        }
    });
}

fn stopped_twice(case: &Case) {
    let p = case.readable();
    let start = Sim::with(&case.files);
    for (first, fault) in (0..calls_of_repair(&start)).flat_map(|at| [(at, Fault::Power), (at, Fault::Once)]) {
        let disk = start.fork();
        disk.fail_after(first, fault);
        drop(Store::repair(disk.clone()));
        let disk = if fault == Fault::Once { disk.restart() } else { disk.power_cut(None) };
        let middle = disk.files();
        for second in 0..calls_of_repair(&disk) {
            let disk = disk.fork();
            disk.fail_after(second, Fault::Power);
            drop(Store::repair(disk.clone()));
            let disk = disk.power_cut(Some(Chance(second as u64)));
            let what = format!("{}: {fault:?} at call {first}, then the power at call {second}", case.what);
            nothing_lost(&case.files, &disk.files(), &what);
            copies_are_whole(&[&case.files, &middle], &disk.files(), &what);
            match Store::open(disk.fork()) {
                Ok(s) => assert!(is_exactly(&s, p), "S19: {what}: `open` gives {}", s.last_seq()),
                Err(Error::Corrupt(_)) => {}
                Err(e) => panic!("S19: {what}: `open` says {e}"),
            }
            let (s, _) = Store::repair(disk).unwrap_or_else(|e| panic!("S19: {what}: the third says {e}"));
            assert!(is_exactly(&s, p), "S19: {what}: the third gives {}", s.last_seq());
        }
    }
}

// rule: S19 v1, S4 v1
#[test]
fn s4_a_write_after_a_stopped_repair_survives_a_power_cut() {
    for case in damaged_cases() {
        let p = case.readable();
        let start = Sim::with(&case.files);
        for at in 0..calls_of_repair(&start) {
            let disk = start.fork();
            disk.fail_after(at, Fault::Once);
            drop(Store::repair(disk.clone()));
            let disk = disk.restart();
            for again in [false, true] {
                let disk = disk.fork();
                let what = format!("{}: call {at} failed, repaired again: {again}", case.what);
                let mut s = if again {
                    Store::repair(disk.clone()).unwrap_or_else(|e| panic!("S19: {what}: {e}")).0
                } else {
                    // Still refused is fine here. The other tests say when that is allowed.
                    let Ok(s) = Store::open(disk.clone()) else { continue };
                    s
                };
                write_nth(&mut s, p + 1);
                s.sync().unwrap();
                drop(s);
                for cut in [None, Some(Chance(5))] {
                    let s = Store::open(disk.fork().power_cut(cut)).unwrap_or_else(|e| panic!("S4: {what}: {e}"));
                    assert!(is_exactly(&s, p + 1), "S4: {what}: {} writes are left", s.last_seq());
                }
            }
        }
    }
}

// rule: S18 v3
#[test]
fn s18_names_survive_a_power_cut_also_on_a_good_store() {
    // One call fails while a program writes or compacts. It ends, and the machine stays up.
    let mut seen = 0;
    for start in [case(0, true), case(5, true)] {
        let begin = Sim::with(&start.files);
        let run = |disk: &Sim| -> Result<(), Error> {
            let mut s = Store::open(disk.clone())?;
            s.compact()
        };
        let whole = begin.fork();
        run(&whole).unwrap();
        for at in 0..whole.calls() {
            let disk = begin.fork();
            disk.fail_after(at, Fault::Once);
            drop(run(&disk));
            let disk = disk.restart();
            seen += usize::from(!disk.names_survive());
            let what = format!("{}: call {at} of a compaction failed", start.what);
            assert!(!note_is_broken(&disk.files()), "{what}: not a case for this test");
            let (s, set_aside) = Store::repair(disk.clone()).unwrap_or_else(|e| panic!("S18: {what}: {e}"));
            assert!(is_exactly(&s, WRITES) && set_aside.is_none(), "S18: {what}: the store was fine");
            drop(s);
            assert!(disk.names_survive(), "S18: {what}: a power cut can still take names back");
            let s = Store::open(disk.power_cut(None)).unwrap_or_else(|e| panic!("S18: {what}, then a power cut: {e}"));
            assert!(is_exactly(&s, WRITES), "S18: {what}, then a power cut");
        }
    }
    assert!(seen > 0, "no case had a name that could get lost, so this test shows nothing");
}

// rule: S18 v3
#[test]
fn s18_no_ok_when_the_names_could_not_be_made_safe() {
    for case in [case(0, true), case(5, true), case(WRITES, true)] {
        let start = Sim::with(&case.files);
        // A name that is there but not durable yet.
        start.inner().history.insert(0, Names::new());
        assert!(!start.names_survive());
        let healthy = start.fork();
        drop(Store::repair(healthy.clone()).unwrap());
        assert!(healthy.names_survive(), "S18: {}", case.what);
        for at in 0..calls_of_repair(&start) {
            for fault in [Fault::Power, Fault::Once] {
                let disk = start.fork();
                disk.fail_after(at, fault);
                match Store::repair(disk.clone()) {
                    Ok((s, _)) => {
                        assert!(is_exactly(&s, WRITES) && disk.names_survive(), "S18: {}: ok though call {at} failed", case.what);
                    }
                    Err(Error::Io(_)) => {}
                    Err(e) => panic!("S18: {}: call {at} failed, and `repair` says {e}", case.what),
                }
                assert_eq!(disk.files(), case.files, "S18: {}: call {at} failed", case.what);
            }
        }
    }
}

// rule: S20 v3
#[test]
fn s20_an_error_after_files_were_set_aside_says_so() {
    let given_up = |n: u64| if n == 1 { "at least 1 write was given up".into() } else { format!("at least {n} writes were given up") };
    let wal = |n: usize| move |f: &mut Files| damage_frame(n)(f.get_mut("wal").unwrap());
    let cases = [
        (case(0, true).with("write 7 damaged", wal(7)), given_up(4)),
        (case(0, true).with("write 10 damaged", wal(10)), given_up(1)),
        (case(5, true).with("snapshot damaged", |f| damage_middle(f.get_mut("snapshot").unwrap())), given_up(10)),
        (
            case(0, true).with("note damaged", |f| damage_all(f.get_mut("wal.synced").unwrap())),
            "minikv can't tell whether writes are missing".to_string(),
        ),
    ];
    for (case, lost) in cases {
        let start = Sim::with(&case.files);
        let copies: Vec<String> = copies(&case.files, 1).into_keys().collect();
        let (mut said, mut silent) = (0, 0);
        for at in 0..calls_of_repair(&start) {
            for fault in [Fault::Power, Fault::Once] {
                let disk = start.fork();
                disk.fail_after(at, fault);
                let Err(e) = Store::repair(disk.clone()) else { continue };
                let message = e.to_string();
                let what = format!("{}: {fault:?} at call {at}: the message is {message:?}", case.what);
                let there = disk.files();
                if copies.iter().all(|name| disk.durable_names().contains(name)) {
                    let end = format!("; files were set aside with the number 1, and {lost}; run repair again");
                    assert!(message.ends_with(&end), "S20: {what}");
                    assert!(message.len() > end.len() && !message.contains('\n'), "S20: {what}");
                    said += 1;
                } else if !copies.iter().all(|name| there.contains_key(name)) {
                    assert!(!message.contains("were set aside"), "S20: {what}, and not all copies are there");
                    silent += 1;
                }
            }
        }
        assert!(said > 0 && silent > 0, "{}: {said} and {silent} errors, so this test shows nothing", case.what);
    }
}

// rule: S12 v1, S16 v2
#[test]
fn s12_keys_with_a_time_still_end_at_their_moment_after_a_repair() {
    let start = Instant::now();
    let stores = [Dir::new("ttl-log"), Dir::new("ttl-snapshot")];
    for (d, compact) in stores.iter().zip([false, true]) {
        assert_eq!(d.ok(&["put", "session", "anna", "ttl", "6"]), "ok 1\n");
        assert_eq!(d.ok(&["put", "later", "x", "ttl", "100000"]), "ok 2\n");
        assert_eq!(d.ok(&["put", "milk", "2"]), "ok 3\n");
        if compact {
            assert_eq!(d.ok(&["compact"]), "ok 3\n");
        }
        assert_eq!(d.ok(&["put", "eggs", "12"]), "ok 4\n");
        d.change("wal", damage_frame(if compact { 1 } else { 4 }));
        assert_eq!(d.repair(), ("ok 3\n".into(), given_up(1, 1)));
        let scan = d.ok(&["scan"]);
        if start.elapsed() < Duration::from_secs(5) {
            assert_eq!(scan, "later\tx\nmilk\t2\nsession\tanna\n");
        }
    }
    std::thread::sleep(Duration::from_millis(7000).saturating_sub(start.elapsed()));
    for d in &stores {
        assert_eq!(d.ok(&["scan"]), "later\tx\nmilk\t2\n");
        assert_eq!(d.code(&["get", "session"]), Some(1));
        assert_eq!(d.repair(), ("ok 3\n".into(), String::new()));
    }
}
