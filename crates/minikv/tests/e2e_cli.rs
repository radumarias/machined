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

/// Ten writes, then the seventh is damaged on the disk.
#[test]
fn repair_keeps_the_writes_before_the_damage() {
    let d = Dir::new("repair");
    let mut end_of_six = 0;
    for i in 1..=10 {
        d.ok(&["put", &format!("k{i}"), &format!("v{i}")]);
        if i == 6 {
            end_of_six = std::fs::read(d.0.join("wal")).unwrap().len();
        }
    }
    let mut damaged = std::fs::read(d.0.join("wal")).unwrap();
    damaged[end_of_six + 12] ^= 1;
    std::fs::write(d.0.join("wal"), &damaged).unwrap();
    assert_eq!(d.run(&["get", "k1"]).status.code(), Some(3));
    assert_eq!(d.run(&["put", "a", "1"]).status.code(), Some(3));

    let out = d.run(&["repair"]);
    assert_eq!((out.status.code(), &out.stdout[..]), (Some(0), &b"ok 6\n"[..]), "{out:?}");
    assert!(String::from_utf8(out.stderr).unwrap().contains("wal.before-repair-1"));
    assert_eq!(std::fs::read(d.0.join("wal.before-repair-1")).unwrap(), damaged);

    assert_eq!(d.ok(&["get", "k6"]), "v6\n");
    assert_eq!(d.run(&["get", "k7"]).status.code(), Some(1));
    assert_eq!(d.ok(&["put", "new", "1"]), "ok 7\n");
    assert_eq!(d.ok(&["compact"]), "ok 7\n");
    assert_eq!(d.ok(&["get", "new"]), "1\n");
    assert_eq!(std::fs::read(d.0.join("wal.before-repair-1")).unwrap(), damaged);
}

#[test]
fn repair_changes_nothing_in_a_store_that_is_fine() {
    let d = Dir::new("repair-fine");
    let out = d.run(&["repair"]);
    assert_eq!((out.status.code(), out.stdout.len()), (Some(3), 0), "a mistyped name is no empty store");
    assert!(!d.0.exists());

    std::fs::create_dir(&d.0).unwrap();
    assert_eq!(d.ok(&["repair"]), "ok 0\n");
    d.ok(&["put", "a", "1"]);
    d.ok(&["compact"]);
    d.ok(&["put", "b", "2"]);
    let files = || {
        let files = std::fs::read_dir(&d.0).unwrap().map(|f| f.unwrap().path());
        files.map(|f| (std::fs::read(&f).unwrap(), f.metadata().unwrap().modified().unwrap(), f)).collect::<Vec<_>>()
    };
    let without_lock = || files().into_iter().filter(|(_, _, f)| !f.ends_with("lock")).collect::<Vec<_>>();
    let before = without_lock();
    let out = d.run(&["repair"]);
    assert_eq!((&out.stdout[..], &out.stderr[..]), (&b"ok 2\n"[..], &b""[..]));
    assert_eq!(without_lock(), before);
}

#[test]
fn repair_waits_for_no_other_process_but_refuses() {
    let d = Dir::new("repair-lock");
    let mut child = d.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    writeln!(child.stdin.as_mut().unwrap(), "put a 1").unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "ok 1\n");
    assert_eq!(d.run(&["repair"]).status.code(), Some(3));
    drop(child.stdin.take());
    child.wait().unwrap();
    assert_eq!(d.ok(&["repair"]), "ok 1\n");
}

/// The store of a node lost writes that the node has acknowledged. After a repair it gets them again
/// from the node's own `raft` file. One node is a cluster of its own here.
#[test]
fn a_node_whose_store_was_repaired_has_every_write_again() {
    let d = Dir::new("repair-node");
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let ask = |line: &str| {
        let mut conn = std::net::TcpStream::connect(&addr).ok()?;
        writeln!(conn, "{line}").ok()?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).ok()?;
        Some(answer)
    };
    let soon = |line: &str, want: &str| {
        let start = std::time::Instant::now();
        while ask(line).as_deref() != Some(want) {
            assert!(start.elapsed().as_secs() < 10, "{line:?} never gave {want:?}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let mut node = d.cmd().args(["node", "0", &addr]).spawn().unwrap();
    soon("put a 1", "ok 1\n");
    soon("put b 2", "ok 2\n");
    node.kill().unwrap();
    node.wait().unwrap();

    d.ok(&["compact"]);
    std::fs::write(d.0.join("snapshot"), "damaged").unwrap();
    assert_eq!(d.run(&["scan"]).status.code(), Some(3));
    let raft = std::fs::read(d.0.join("raft")).unwrap();
    assert_eq!(d.ok(&["repair"]), "ok 0\n");
    assert_eq!(std::fs::read(d.0.join("raft")).unwrap(), raft);

    let mut node = d.cmd().args(["node", "0", &addr]).spawn().unwrap();
    soon("get a", "value 1\n");
    soon("get b", "value 2\n");
    node.kill().unwrap();
    node.wait().unwrap();
}
