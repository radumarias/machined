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
fn count_prints_how_many_keys_there_are() {
    let d = Dir::new("count");
    assert_eq!(d.ok(&["count"]), "0\n");
    for key in ["milk", "milkshake", "eggs"] {
        d.ok(&["put", key, "1"]);
    }
    assert_eq!(d.ok(&["count"]), "3\n");
    assert_eq!(d.ok(&["count", "milk"]), "2\n");
    assert_eq!(d.ok(&["count", "bread"]), "0\n");
    assert_eq!(d.ok(&["count", ""]), "3\n");
    assert_eq!(d.ok(&["put", "milk", "2"]), "ok 4\n", "count is no write");
    assert_eq!(d.ok(&["count"]), "3\n");
    let two = d.run(&["count", "milk", "eggs"]);
    assert_eq!((two.status.code(), two.stdout.len()), (Some(2), 0));
    assert!(String::from_utf8(two.stderr).unwrap().contains("count [PREFIX]"));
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
