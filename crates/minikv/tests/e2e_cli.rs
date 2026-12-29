//! End to end: the real program, real files, and `kill -9`.
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Dir(dir)
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_minikv"));
        c.arg(&self.0);
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }
    fn load(&self, lines: &str) -> Output {
        let mut child = self.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn commands_work_across_runs() {
    let d = Dir::new("commands");
    assert_eq!(d.ok(&["put", "b", "2"]), "ok 1\n");
    assert_eq!(d.ok(&["put", "a", "1 and more"]), "ok 2\n");
    assert_eq!(d.ok(&["get", "a"]), "1 and more\n");
    assert_eq!(d.ok(&["compact"]), "ok 2\n");
    assert_eq!(d.ok(&["del", "b"]), "ok 3\n");
    assert_eq!(d.ok(&["scan"]), "a\t1 and more\n");
    let missing = d.run(&["get", "b"]);
    assert_eq!((missing.status.code(), missing.stdout.len()), (Some(1), 0));
    assert_eq!(d.run(&["nonsense"]).status.code(), Some(2));
}

#[test]
fn a_damaged_log_is_an_error_not_an_empty_store() {
    let d = Dir::new("damage");
    d.ok(&["put", "a", "1"]);
    d.ok(&["put", "b", "2"]);
    let wal = d.0.join("wal");
    let mut bytes = std::fs::read(&wal).unwrap();
    bytes[10] ^= 1;
    std::fs::write(&wal, bytes).unwrap();
    let out = d.run(&["get", "b"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert!(!out.stderr.is_empty());
}

#[test]
fn what_was_acknowledged_survives_kill_9() {
    let d = Dir::new("kill");
    let mut acked = 0u64;
    for round in 0..5 {
        let mut child = d.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let from = acked;
        let feeder = std::thread::spawn(move || {
            for i in from + 1.. {
                // Every tenth write is followed by a compaction.
                let more = if i % 10 == 0 { "compact\n" } else { "" };
                if write!(stdin, "put k{i} v{i}\n{more}").is_err() {
                    break;
                }
            }
        });
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        for _ in 0..30 + round * 7 {
            let line = lines.next().unwrap().unwrap();
            acked = line.strip_prefix("ok ").expect(&line).parse().unwrap();
        }
        child.kill().unwrap();
        child.wait().unwrap();
        for line in lines.map_while(Result::ok) {
            if let Some(n) = line.strip_prefix("ok ").and_then(|n| n.parse().ok()) {
                acked = n;
            }
        }
        feeder.join().unwrap();
        let all = d.ok(&["scan"]);
        let there = all.lines().count() as u64;
        assert!(there >= acked, "round {round}: {acked} acknowledged, {there} there");
        for i in 1..=there {
            assert!(all.contains(&format!("k{i}\tv{i}\n")), "k{i} is missing");
        }
        acked = there;
    }
}

#[test]
fn folders_can_be_created_at_the_same_moment() {
    for round in 0..30 {
        let d = Dir::new(&format!("race-{round}"));
        std::thread::scope(|s| {
            for i in 0..6 {
                let dir = d.0.join("missing").join(i.to_string());
                s.spawn(move || minikv::disk::FsDisk::open(dir).expect("two stores under one new folder"));
            }
        });
    }
}

#[test]
fn the_message_says_that_the_store_is_damaged() {
    let d = Dir::new("message");
    d.ok(&["put", "a", "1"]);
    std::fs::write(d.0.join("wal"), "").unwrap();
    let out = d.run(&["get", "a"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let message = String::from_utf8(out.stderr).unwrap();
    assert!(["corrupt", "damage"].iter().any(|w| message.contains(w)), "the message is only {message:?}");
}

/// Asks for `key` until it is gone. It was put at some moment between `before` and `after`, so
/// however slow the machine is, this knows when it has to be there and when it may not be.
fn ends_on_time(d: &Dir, key: &str, value: &str, ttl: Duration, before: Instant, after: Instant) {
    loop {
        let asked = Instant::now();
        let out = d.run(&["get", key]);
        if out.status.success() {
            assert_eq!(out.stdout, format!("{value}\n").as_bytes());
            assert!(asked - after < ttl, "{key} is still there after {:?}", asked - after);
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0), "{out:?}");
        assert!(before.elapsed() >= ttl, "{key} is gone after {:?} already", before.elapsed());
        return;
    }
}

#[test]
fn a_key_with_a_ttl_goes_away() {
    let d = Dir::new("ttl");
    let before = Instant::now();
    assert_eq!(d.ok(&["put", "session", "anna", "ttl", "2"]), "ok 1\n");
    let after = Instant::now();
    d.ok(&["put", "milk", "2"]);
    d.ok(&["put", "later", "x", "ttl", "1800"]);
    ends_on_time(&d, "session", "anna", Duration::from_secs(2), before, after);
    assert_eq!(d.ok(&["scan"]), "later\tx\nmilk\t2\n");
    assert_eq!(d.ok(&["compact"]), "ok 3\n");
    assert_eq!(d.ok(&["scan"]), "later\tx\nmilk\t2\n");
    assert_eq!(d.ok(&["del", "session"]), "ok 4\n");
}

#[test]
fn a_ttl_survives_kill_9() {
    let d = Dir::new("ttl-kill");
    let mut child = d.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let before = Instant::now();
    writeln!(stdin, "put session anna b ttl 2").unwrap();
    let mut answer = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut answer).unwrap();
    let after = Instant::now();
    assert_eq!(answer, "ok 1\n");
    child.kill().unwrap();
    child.wait().unwrap();
    ends_on_time(&d, "session", "anna b", Duration::from_secs(2), before, after);
}

#[test]
fn a_ttl_is_a_whole_number_of_seconds_above_zero() {
    let d = Dir::new("ttl-wrong");
    for wrong in ["0", "-1", "+1", "1.5", "30m", "soon", "", "99999999999999999999999"] {
        assert_eq!(d.run(&["put", "a", "1", "ttl", wrong]).status.code(), Some(2), "put, ttl {wrong:?}");
        // Not a value that ends in "ttl 30m" and stays forever.
        assert_eq!(d.load(&format!("put a 1 ttl {wrong}\n")).status.code(), Some(2), "load, ttl {wrong:?}");
    }
    assert_eq!(d.run(&["put", "a", "1", "ttl"]).status.code(), Some(2));
    assert_eq!(d.run(&["put", "a", "1", "for", "5"]).status.code(), Some(2));
    assert_eq!(d.ok(&["scan"]), "");
    d.ok(&["put", "a", "1", "ttl", &u64::MAX.to_string()]);
    assert_eq!(d.ok(&["get", "a"]), "1\n");
}

#[test]
fn load_finds_the_ttl_after_a_value_with_spaces() {
    let d = Dir::new("ttl-load");
    let out = d.load("put a one two ttl 1800\nput b ttl 5\nput c the ttl of c\nput d  ttl 1800\nput e x ttl 7 ttl 1800\nput f ttl\n");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(d.ok(&["scan"]), "a\tone two\nb\tttl 5\nc\tthe ttl of c\nd\t\ne\tx ttl 7\nf\tttl\n");
}
