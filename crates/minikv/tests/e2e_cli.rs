//! End to end: the real program, real files, and `kill -9`.
use minikv::disk::FsDisk;
use minikv::store::Store;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use testkit::Rng;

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

/// E4: an exit code, a message, and nothing that could be taken for a number.
fn assert_no_number(out: &Output, code: i32, why: &str) {
    assert_eq!((out.status.code(), &out.stdout[..]), (Some(code), &b""[..]), "E4, {why}: {out:?}");
    assert!(!out.stderr.is_empty(), "E4, {why}: no message");
}

// rule: E2 v1
#[test]
fn e2_count_says_how_many_keys_there_are() {
    let d = Dir::new("count");
    assert_eq!(d.ok(&["count"]), "0\n", "a folder that wasn't there");
    d.ok(&["put", "milk", "2"]);
    d.ok(&["put", "milkshake", "4"]);
    d.ok(&["put", "eggs", "12"]);
    assert_eq!(d.ok(&["count"]), "3\n");
    assert_eq!(d.ok(&["count", "milk"]), "2\n");
    assert_eq!(d.ok(&["count", ""]), "3\n");
    for nothing in ["bread", "Milk", "m*", "milkshakes", "milk ", "z"] {
        assert_eq!(d.ok(&["count", nothing]), "0\n", "{nothing:?}");
    }
    d.ok(&["put", "milk", "3"]);
    d.ok(&["del", "eggs"]);
    assert_eq!(d.ok(&["count"]), "2\n");
    d.ok(&["compact"]);
    assert_eq!(d.ok(&["count"]), "2\n");
}

/// Few different bytes, so that many keys share a start. 255 has no byte after it.
// rule: E2 v1
#[test]
fn e2_count_is_right_for_any_keys_and_any_prefix() {
    let some_bytes = |rng: &mut Rng, len: usize| -> Vec<u8> { (0..len).map(|_| b"ab \n\xff"[rng.below(5)]).collect() };
    for seed in 0..12 {
        let mut rng = Rng::new(seed);
        let d = Dir::new(&format!("count-any-{seed}"));
        let mut store = Store::open(FsDisk::open(&d.0).unwrap()).unwrap();
        let mut keys = BTreeSet::new();
        for _ in 0..rng.below(80) {
            let len = 1 + rng.below(4);
            let key = some_bytes(&mut rng, len);
            if rng.percent(80) {
                store.put(&key, b"line\nline").unwrap();
                keys.insert(key);
            } else {
                store.delete(&key).unwrap();
                keys.remove(&key);
            }
        }
        store.sync().unwrap();
        drop(store);
        for _ in 0..25 {
            let len = rng.below(4);
            let prefix = some_bytes(&mut rng, len);
            let expected = keys.iter().filter(|key| key.starts_with(&prefix)).count();
            let out = d.cmd().arg("count").arg(OsStr::from_bytes(&prefix)).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{expected}\n"), "seed {seed}, prefix {prefix:?}: {out:?}");
            assert_eq!(out.status.code(), Some(0));
        }
    }
}

// rule: E3 v1
#[test]
fn e3_count_changes_no_answer() {
    let d = Dir::new("count-reads");
    d.ok(&["put", "milk", "2"]);
    d.ok(&["put", "eggs", "12"]);
    let files = || ["wal", "wal.synced"].map(|name| std::fs::read(d.0.join(name)).unwrap());
    let before = files();
    assert_eq!(d.ok(&["count"]), "2\n");
    assert_eq!(d.ok(&["count", "milk"]), "1\n");
    assert_eq!(files(), before);
    assert_eq!(d.ok(&["put", "bread", "1"]), "ok 3\n");
    assert_eq!(d.ok(&["scan"]), "bread\t1\neggs\t12\nmilk\t2\n");
}

/// A crash left half a write at the end of the log. It was never acknowledged.
// rule: E2 v1, E3 v1
#[test]
fn e3_count_after_a_crash_changes_no_answer() {
    let d = Dir::new("count-torn");
    d.ok(&["put", "milk", "2"]);
    d.ok(&["put", "eggs", "12"]);
    let mut wal = std::fs::File::options().append(true).open(d.0.join("wal")).unwrap();
    wal.write_all(&[30, 0, 0, 0, 1]).unwrap();
    assert_eq!(d.ok(&["count"]), "2\n");
    assert_eq!(d.ok(&["put", "bread", "1"]), "ok 3\n");
    assert_eq!(d.ok(&["count"]), "3\n");
}

// rule: E4 v1
#[test]
fn e4_damage_in_one_place_never_gives_a_wrong_number() {
    let d = Dir::new("count-damage");
    d.ok(&["put", "milk", "2"]);
    d.ok(&["put", "eggs", "12"]);
    let good = ["wal", "wal.synced"].map(|name| (d.0.join(name), std::fs::read(d.0.join(name)).unwrap()));
    for (path, bytes) in &good {
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 1;
            std::fs::write(path, bad).unwrap();
            let out = d.run(&["count"]);
            // The log holds the pairs. The note beside it can be wrong without any harm to them.
            if path.ends_with("wal") || !out.status.success() {
                assert_no_number(&out, 3, &format!("byte {i} of {path:?}"));
            } else {
                assert_eq!(out.stdout, b"2\n", "E4: byte {i} of {path:?}");
            }
            for (path, bytes) in &good {
                std::fs::write(path, bytes).unwrap();
            }
        }
    }
    assert_eq!(d.ok(&["count"]), "2\n");
}

// rule: E4 v1
#[test]
fn e4_count_gives_no_number_when_it_cannot_count() {
    let d = Dir::new("count-refused");
    d.ok(&["put", "milk", "2"]);
    assert_no_number(&d.run(&["count", "milk", "eggs"]), 2, "two prefixes");

    let mut other = d.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = other.stdin.take().unwrap();
    writeln!(stdin, "put eggs 12").unwrap();
    let mut answer = String::new();
    BufReader::new(other.stdout.take().unwrap()).read_line(&mut answer).unwrap();
    assert_eq!(answer, "ok 2\n");
    assert_no_number(&d.run(&["count"]), 3, "another process has the folder");
    drop(stdin);
    assert!(other.wait().unwrap().success());
    assert_eq!(d.ok(&["count"]), "2\n");

    let file = Dir(d.0.join("wal"));
    assert_no_number(&file.run(&["count"]), 3, "a file and no folder");
    std::mem::forget(file);
}
