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

// rule: S10 v1, S11 v1, S12 v1, E1 v1, E2 v1, E6 v1
#[test]
fn s10_a_login_ends_by_itself() {
    let d = Dir::new("ttl");
    assert_eq!(d.ok(&["put", "session", "anna", "ttl", "3"]), "ok 1\n");
    assert_eq!(d.ok(&["get", "session"]), "anna\n");
    assert_eq!(d.ok(&["scan"]), "session\tanna\n");
    assert_eq!(d.ok(&["count"]), "1\n");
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
    assert_eq!((d.ok(&["count"]), d.ok(&["count", "se"])), ("1\n".into(), "0\n".into()));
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

// rule: E5 v2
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
        ("g", "ttl "),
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
    for wrong in ["see ttl below", "x ttl 0", "x ttl -5", "x ttl 1000000001", " ttl soon", "x ttl 5\r", "x ttl ", " ttl "] {
        let d = Dir::new("load-wrong-ttl");
        assert_eq!(d.load(&format!("put d 1\nput note {wrong}\nput e 1\n")), ("ok 1\n".into(), Some(2)), "{wrong:?}");
        assert_eq!(d.ok(&["scan"]), "d\t1\n");
    }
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

/// A link in the folder may lead anywhere. The file behind it is none of our business.
// rule: E1 v1
#[test]
fn e1_the_lock_empties_no_file() {
    let d = Dir::new("lock-link");
    d.ok(&["put", "a", "1"]);
    let (lock, other) = (d.0.join("lock"), d.0.join("letter"));
    std::fs::write(&other, "dear").unwrap();
    for target in ["letter", "not-there"] {
        std::fs::remove_file(&lock).unwrap();
        std::os::unix::fs::symlink(target, &lock).unwrap();
        for args in [&["get", "a"][..], &["put", "a", "2"], &["repair"], &["node", "0", "127.0.0.1:1"]] {
            let out = d.run(args);
            assert_eq!((out.status.code(), &out.stdout[..]), (Some(3), &b""[..]), "{args:?} with a link to {target}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("lock"), "{args:?}: {out:?}");
        }
        assert_eq!(std::fs::read(&other).unwrap(), b"dear");
        assert!(!d.0.join("not-there").exists());
    }
    // A second name for the same file can't be told from the first, but nothing is emptied.
    std::fs::remove_file(&lock).unwrap();
    std::fs::hard_link(&other, &lock).unwrap();
    assert_eq!(d.ok(&["get", "a"]), "1\n");
    assert_eq!(std::fs::read(&other).unwrap(), b"dear");
}
