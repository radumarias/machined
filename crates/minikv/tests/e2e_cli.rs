//! End to end: the real program, real files, and `kill -9`.
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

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

// rule: E1 v1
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

// rule: S6 v1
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

// rule: E1 v1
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

// rule: E1 v1
#[test]
fn e1_folders_can_be_created_at_the_same_moment() {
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

// rule: S6 v1
#[test]
fn s6_the_message_says_that_the_store_is_damaged() {
    let d = Dir::new("message");
    d.ok(&["put", "a", "1"]);
    std::fs::write(d.0.join("wal"), "").unwrap();
    let out = d.run(&["get", "a"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let message = String::from_utf8(out.stderr).unwrap();
    assert!(["corrupt", "damage"].iter().any(|w| message.contains(w)), "S6: the message is only {message:?}");
}

const SHORT: std::time::Duration = std::time::Duration::from_secs(4);

impl Dir {
    /// What `load` prints for these lines, and its exit code.
    fn load(&self, lines: &str) -> (String, Option<i32>) {
        let mut child = self.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        // It may have stopped at an earlier line.
        let _ = child.stdin.take().unwrap().write_all(lines.as_bytes());
        let out = child.wait_with_output().unwrap();
        (String::from_utf8(out.stdout).unwrap(), out.status.code())
    }
    fn is_gone(&self, key: &str) {
        let out = self.run(&["get", key]);
        assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0), "{key}");
    }
}

// rule: S10 v1, S11 v1, S12 v1, E1 v1, E6 v1
#[test]
fn s10_a_login_ends_by_itself() {
    let d = Dir::new("ttl");
    assert_eq!(d.ok(&["put", "session", "anna", "ttl", "3"]), "ok 1\n");
    assert_eq!(d.ok(&["get", "session"]), "anna\n");
    assert_eq!(d.ok(&["scan"]), "session\tanna\n");
    assert_eq!(d.ok(&["put", "tea", "hot", "ttl", "0003"]), "ok 2\n");
    assert_eq!(d.ok(&["put", "milk", "1"]), "ok 3\n");
    assert_eq!(d.ok(&["put", "milk", "2", "ttl", "3"]), "ok 4\n");
    assert_eq!(d.ok(&["compact"]), "ok 4\n");
    assert_eq!(d.ok(&["put", "note", "see ttl 3"]), "ok 5\n");
    assert_eq!(d.ok(&["get", "tea"]), "hot\n");
    std::thread::sleep(SHORT);
    for key in ["session", "tea", "milk"] {
        d.is_gone(key);
    }
    assert_eq!(d.ok(&["scan"]), "note\tsee ttl 3\n");
    assert_eq!(d.ok(&["put", "bread", "1"]), "ok 6\n");
}

// rule: E6 v1, S14 v1
#[test]
fn e6_a_wrong_time_changes_nothing() {
    let d = Dir::new("wrong-ttl");
    d.ok(&["put", "milk", "2"]);
    for wrong in ["0", "000", "-5", "+5", "1.5", "soon", "", " 5", "1000000001", "99999999999999999999999"] {
        let out = d.run(&["put", "milk", "3", "ttl", wrong]);
        assert_eq!((out.status.code(), out.stdout.len()), (Some(2), 0), "ttl {wrong:?}");
        assert!(!out.stderr.is_empty());
    }
    for words in [&["put", "milk", "3", "ttl"][..], &["put", "milk", "3", "TTL", "5"], &["put", "milk", "3", "ttl", "5", "6"]] {
        assert_eq!(d.run(words).status.code(), Some(2), "{words:?}");
    }
    assert_eq!(d.ok(&["get", "milk"]), "2\n");
    assert_eq!(d.ok(&["put", "milk", "4", "ttl", "1000000000"]), "ok 2\n");
}

// rule: E5 v1
#[test]
fn e5_only_some_lines_have_a_time() {
    let d = Dir::new("load-ttl");
    let kept = [
        ("a", "ttl 3"),
        ("b", "see ttl"),
        ("c", "3"),
        ("d", "anna TTL 3"),
        ("e", "anna ttl  3"),
        ("f", "anna ttl 3 "),
        ("g", "anna ttl "),
        ("h", "attl 3"),
    ];
    let mut lines: String = kept.iter().map(|(k, v)| format!("put {k} {v}\n")).collect();
    lines += "put session anna b ttl 3\nput empty  ttl 3\nput twice x ttl 1 ttl 3\nput spaces x  ttl 3\n";
    let numbers: String = (1..=12).map(|n| format!("ok {n}\n")).collect();
    assert_eq!(d.load(&lines), (numbers, Some(0)));
    let timed = [("session", "anna b"), ("empty", ""), ("twice", "x ttl 1"), ("spaces", "x ")];
    for (key, value) in kept.iter().chain(&timed) {
        assert_eq!(d.ok(&["get", key]), format!("{value}\n"), "{key}");
    }
    std::thread::sleep(SHORT);
    for (key, _) in timed {
        d.is_gone(key);
    }
    for (key, value) in kept {
        assert_eq!(d.ok(&["get", key]), format!("{value}\n"), "{key}");
    }
}

// rule: E6 v1
#[test]
fn e6_load_stops_at_a_time_it_doesnt_understand() {
    for wrong in ["see ttl below", "x ttl 0", "x ttl -5", "x ttl 1000000001", " ttl soon", "x ttl 5\r"] {
        let d = Dir::new("load-wrong-ttl");
        assert_eq!(d.load(&format!("put d 1\nput note {wrong}\nput e 1\n")), ("ok 1\n".into(), Some(2)), "{wrong:?}");
        assert_eq!(d.ok(&["scan"]), "d\t1\n");
    }
}
