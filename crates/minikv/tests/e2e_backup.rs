//! End to end: `minikv <dir> backup <folder>` with the real program and real files.
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PROGRAM: &str = env!("CARGO_BIN_EXE_minikv");

/// A folder for one test, with the store `mydir` in it and `usb` for the copies.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("usb")).unwrap();
        Place(dir)
    }
    /// With the writes `k1 v1` to `k10 v10`.
    fn with_ten(name: &str) -> Self {
        let p = Self::new(name);
        for i in 1..=10 {
            assert_eq!(p.ok(&["mydir", "put", &format!("k{i}"), &format!("v{i}")]), format!("ok {i}\n"));
        }
        p
    }
    /// The program runs in this folder, so the names can be short.
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(PROGRAM);
        c.args(args).current_dir(&self.0);
        c
    }
    /// The exit code, stdout and stderr.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = self.cmd(args).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
    }
    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.run(args);
        assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
        out
    }
    /// One line on stderr with this in it, exit code 3, and not one file or folder more, less or different.
    fn refused(&self, args: &[&str], why: &str) {
        let before = tree(&self.0);
        let (code, out, err) = self.run(args);
        assert_eq!((code, out.as_str(), err.lines().count()), (3, "", 1), "{args:?}: {err}");
        assert!(err.starts_with("minikv: ") && err.contains(why), "{args:?}: {err}");
        assert_eq!(tree(&self.0), before, "{args:?}");
    }
    fn names(&self, dir: &str) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.0.join(dir)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
    /// A `load` that has made one write and waits for more.
    fn busy(&self) -> Child {
        let mut child = self.cmd(&["mydir", "load"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.as_mut().unwrap().write_all(b"put more 1\n").unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line, "ok 11\n");
        child
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every path below `dir`, with the bytes of the files. `lock` is left out: every command makes it.
fn tree(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.is_symlink() {
            found.extend(tree(&path));
            found.push((path, None));
        } else if path.file_name() != Some(OsStr::new("lock")) {
            found.push((path.clone(), fs::read(&path).ok()));
        }
    }
    found.sort();
    found
}

#[test]
fn the_example_of_the_brief() {
    let p = Place::with_ten("brief");
    let before = tree(&p.0.join("mydir"));
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 10\n");
    assert_eq!(tree(&p.0.join("mydir")), before);
    assert_eq!(p.names("usb"), ["monday"]);
    assert_eq!(p.ok(&["usb/monday", "get", "k3"]), "v3\n");
    assert_eq!(p.ok(&["usb/monday", "scan"]), p.ok(&["mydir", "scan"]));
}

#[test]
fn every_command_works_on_the_copy_and_only_on_the_copy() {
    let p = Place::with_ten("commands");
    p.ok(&["mydir", "del", "k1"]);
    p.ok(&["mydir", "put", "login", "anna", "ttl", "1000"]);
    let first = p.ok(&["mydir", "scan"]);
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday/"]), "ok 12\n", "a slash at the end is no other name");
    let c = "usb/monday";
    assert_eq!(p.ok(&[c, "repair"]), "ok 12\n");
    assert_eq!(p.ok(&[c, "count"]), "10\n");
    assert_eq!(p.ok(&[c, "count", "k"]), "9\n");
    assert_eq!(p.ok(&[c, "put", "k2", "other"]), "ok 13\n");
    assert_eq!(p.ok(&[c, "put", "b", "1", "ttl", "1000"]), "ok 14\n");
    assert_eq!(p.ok(&[c, "del", "k3"]), "ok 15\n");
    assert_eq!(p.ok(&[c, "compact"]), "ok 15\n");
    assert_eq!(p.ok(&[c, "backup", "usb/tuesday"]), "ok 15\n");
    assert_eq!(p.ok(&["usb/tuesday", "scan"]), p.ok(&[c, "scan"]));
    let mut load = p.cmd(&[c, "load"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    load.stdin.take().unwrap().write_all(b"put z 1\n").unwrap();
    assert!(load.wait().unwrap().success());
    assert_eq!(p.ok(&[c, "get", "z"]), "1\n");
    assert_eq!(p.ok(&["mydir", "scan"]), first);
    // The copy needs nothing of the first store.
    fs::remove_dir_all(p.0.join("mydir")).unwrap();
    assert_eq!(p.ok(&[c, "get", "k2"]), "other\n");
}

#[test]
fn a_wrong_first_folder_makes_nothing() {
    let p = Place::with_ten("typo");
    fs::create_dir(p.0.join("empty")).unwrap();
    fs::write(p.0.join("file"), "x").unwrap();
    for dir in ["mydri", "deep/er", "empty"] {
        p.refused(&[dir, "backup", "usb/monday"], "no store");
    }
    p.refused(&["file", "backup", "usb/monday"], "");
    assert!(!p.0.join("empty/lock").exists());
}

#[test]
fn nothing_that_is_there_is_touched() {
    let p = Place::with_ten("exists");
    fs::create_dir_all(p.0.join("usb/empty")).unwrap();
    fs::create_dir_all(p.0.join("usb/full")).unwrap();
    fs::write(p.0.join("usb/full/letter"), "dear anna").unwrap();
    fs::write(p.0.join("usb/file"), "x").unwrap();
    std::os::unix::fs::symlink("nowhere", p.0.join("usb/dangling")).unwrap();
    std::os::unix::fs::symlink("empty", p.0.join("usb/link")).unwrap();
    p.ok(&["mydir", "backup", "usb/monday"]);
    p.ok(&["mydir", "put", "k3", "newer"]);
    for name in ["empty", "empty/", "full", "file", "file/", "dangling", "link", "monday", ".", "../usb", "full/.."] {
        p.refused(&["mydir", "backup", &format!("usb/{name}")], "already there");
    }
    p.refused(&["mydir", "backup", "/"], "already there");
    p.refused(&["mydir", "backup", "."], "already there");
    p.refused(&["mydir", "backup", "mydir"], "already there");
    assert_eq!(p.ok(&["usb/monday", "get", "k3"]), "v3\n");
}

#[test]
fn a_disk_that_is_not_plugged_in_is_noticed() {
    let p = Place::with_ten("unplugged");
    fs::write(p.0.join("file"), "x").unwrap();
    p.refused(&["mydir", "backup", "stick/monday"], "stick");
    p.refused(&["mydir", "backup", "stick/2026/monday"], "stick/2026");
    p.refused(&["mydir", "backup", "file/monday"], "file");
    p.refused(&["mydir", "backup", ""], "");
}

#[test]
fn no_copy_goes_into_a_store() {
    let p = Place::with_ten("inside");
    p.ok(&["other", "put", "a", "1"]);
    fs::create_dir_all(p.0.join("mydir/sub/deep")).unwrap();
    std::os::unix::fs::symlink("mydir/sub", p.0.join("way")).unwrap();
    for to in ["mydir/snapshot", "mydir/monday", "mydir/sub/deep/monday", "way/monday", "usb/../mydir/x", "other/snapshot"] {
        p.refused(&["mydir", "backup", to], "inside a store");
    }
    let mut c = Command::new(PROGRAM);
    let out = c.args([".", "backup", "monday"]).current_dir(p.0.join("mydir")).output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(p.ok(&["mydir", "count"]), "10\n");
    // `mydir2` only starts like `mydir`, and a copy can have the name of a store's file.
    fs::create_dir(p.0.join("mydir2")).unwrap();
    p.ok(&["mydir", "backup", "mydir2/snapshot"]);
    p.ok(&["mydir", "backup", "mydir2/monday"]);
}

#[test]
fn a_store_in_use_is_not_copied() {
    let p = Place::with_ten("busy");
    let mut load = p.busy();
    p.refused(&["mydir", "backup", "usb/monday"], "another process is using this store");
    drop(load.stdin.take());
    assert!(load.wait().unwrap().success());
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 11\n");
}

#[test]
fn a_damaged_store_is_not_copied_until_it_is_repaired() {
    let p = Place::with_ten("damaged");
    let wal = p.0.join("mydir/wal");
    let mut bytes = fs::read(&wal).unwrap();
    bytes[200] ^= 1;
    fs::write(&wal, bytes).unwrap();
    p.refused(&["mydir", "backup", "usb/monday"], "corrupt: ");
    p.refused(&["mydir", "backup", "usb/monday"], "repair");
    assert_eq!(p.run(&["mydir", "repair"]).1, "ok 6\n");
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 6\n");
    assert_eq!(p.names("usb/monday"), ["snapshot", "wal", "wal.synced"], "the damaged files stay behind");
}

#[test]
fn a_stopped_node_gives_an_ordinary_store() {
    let p = Place::new("node");
    let addr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let mut node = p.cmd(&["mydir", "node", "0", &addr]).stderr(Stdio::null()).spawn().unwrap();
    let start = Instant::now();
    let said = loop {
        assert!(start.elapsed() < Duration::from_secs(20), "the node doesn't take the write");
        std::thread::sleep(Duration::from_millis(50));
        let Ok(mut conn) = std::net::TcpStream::connect(&addr) else { continue };
        conn.write_all(b"put a 1\n").unwrap();
        let mut line = String::new();
        if BufReader::new(conn).read_line(&mut line).is_ok() && line.starts_with("ok") {
            break line;
        }
    };
    let running = p.run(&["mydir", "backup", "usb/monday"]);
    node.kill().unwrap();
    node.wait().unwrap();
    assert!(running.0 == 3 && running.2.contains("another process is using this store"), "{running:?}");
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), said);
    assert_eq!(p.ok(&["usb/monday", "get", "a"]), "1\n");
    p.ok(&["usb/monday", "put", "b", "2"]);
    let (code, _, err) = p.run(&["usb/monday", "node", "0", &addr]);
    assert!(code == 3 && err.contains("belongs to no node"), "{err}");
}

/// What a power cut leaves has a name of its own. No command takes it, and it is in nobody's way.
#[test]
fn an_unfinished_copy_is_no_store_and_blocks_nothing() {
    let p = Place::with_ten("unfinished");
    // One where nothing had begun, and one that only missed its name.
    fs::create_dir(p.0.join("usb/monday.unfinished-1")).unwrap();
    p.ok(&["mydir", "backup", "usb/whole"]);
    fs::rename(p.0.join("usb/whole"), p.0.join("usb/monday.unfinished-2")).unwrap();
    for n in ["1", "2"] {
        let dir = &format!("usb/monday.unfinished-{n}");
        for command in [&["scan"][..], &["count"], &["get", "k3"], &["put", "a", "1"], &["compact"], &["load"], &["repair"], &["node", "0", "127.0.0.1:1"], &["backup", "usb/x"]] {
            p.refused(&[&[dir.as_str()], command].concat(), "unfinished");
        }
        let inside = Command::new(PROGRAM).args([".", "scan"]).current_dir(p.0.join(dir)).output().unwrap();
        assert_eq!(inside.status.code(), Some(3));
    }
    p.refused(&["mydir", "backup", "usb/friday.unfinished-7"], "unfinished");
    let left = |p: &Place| (tree(&p.0.join("usb/monday.unfinished-1")), tree(&p.0.join("usb/monday.unfinished-2")));
    let before = left(&p);
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 10\n");
    assert_eq!(left(&p), before);
    assert_eq!(p.names("usb"), ["monday", "monday.unfinished-1", "monday.unfinished-2"]);
    assert_eq!(p.ok(&["usb/monday", "count"]), "10\n");
    // Other names are names like any other.
    for name in ["unfinished-1", "a.unfinished-", "a.unfinished-1b", "a.unfinished"] {
        p.ok(&["mydir", "backup", &format!("usb/{name}")]);
        assert_eq!(p.ok(&[&format!("usb/{name}"), "count"]), "10\n");
    }
}

/// A limit on the size of files stands for a full disk.
#[test]
fn a_full_disk_leaves_nothing_behind() {
    let p = Place::with_ten("full");
    p.ok(&["mydir", "put", "big", &"x".repeat(100_000)]);
    let run = r#"trap "" XFSZ; ulimit -f 8; exec "$0" mydir backup usb/monday"#;
    let out = Command::new("sh").args(["-c", run, PROGRAM]).current_dir(&p.0).output().unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!((out.status.code(), out.stdout.len(), err.lines().count()), (Some(3), 0, 1), "{err}");
    assert!(p.names("usb").is_empty(), "{:?}", p.names("usb"));
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 11\n");
}

/// `kill -9` at many moments: `monday` is the whole copy, or it isn't there and the next backup makes it.
#[test]
fn a_killed_backup_never_leaves_half_a_copy_under_the_name() {
    let p = Place::new("killed");
    let mut load = p.cmd(&["mydir", "load"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let lines: String = (0..200).map(|i| format!("put k{i} {}\n", "x".repeat(20_000))).collect();
    load.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
    assert!(load.wait().unwrap().success());
    let all = p.ok(&["mydir", "scan"]);
    let start = Instant::now();
    p.ok(&["mydir", "backup", "usb/first"]);
    let whole_run = start.elapsed();
    let mut killed = 0;
    for i in 0..30 {
        let mut backup = p.cmd(&["mydir", "backup", "usb/monday"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        std::thread::sleep(whole_run * i / 25);
        backup.kill().unwrap();
        backup.wait().unwrap();
        if !p.0.join("usb/monday").exists() {
            killed += 1;
            assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 200\n");
        }
        assert!(p.ok(&["usb/monday", "scan"]) == all, "run {i}");
        fs::remove_dir_all(p.0.join("usb/monday")).unwrap();
    }
    assert!(killed > 0);
}

/// Two at once for one name: one makes it, and the other says that it is there.
#[test]
fn two_backups_at_once_make_one_copy() {
    let p = Place::with_ten("two");
    p.ok(&["other", "put", "a", "1"]);
    for _ in 0..20 {
        let start = |dir| p.cmd(&[dir, "backup", "usb/monday"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let runs = [start("mydir"), start("other")].map(|child| child.wait_with_output().unwrap());
        let made: Vec<_> = runs.iter().filter(|out| out.status.success()).collect();
        assert_eq!(made.len(), 1, "{runs:?}");
        let count = if made[0].stdout == b"ok 10\n" { "10\n" } else { "1\n" };
        assert_eq!(p.ok(&["usb/monday", "count"]), count);
        assert!(runs.iter().any(|out| String::from_utf8_lossy(&out.stderr).contains("already there")), "{runs:?}");
        assert_eq!(p.names("usb"), ["monday"]);
        fs::remove_dir_all(p.0.join("usb/monday")).unwrap();
    }
}

#[test]
fn a_name_can_have_any_bytes() {
    let p = Place::with_ten("bytes");
    let name = OsStr::from_bytes(b"usb/m\xff\n day");
    let run = |args: &[&OsStr]| Command::new(PROGRAM).args(args).current_dir(&p.0).output().unwrap().stdout;
    assert_eq!(run(&["mydir".as_ref(), "backup".as_ref(), name]), b"ok 10\n");
    assert_eq!(run(&[name, "get".as_ref(), "k3".as_ref()]), b"v3\n");
}

#[test]
fn a_wrong_number_of_words_is_a_wrong_usage() {
    let p = Place::with_ten("usage");
    for args in [&["mydir", "backup"][..], &["mydir", "backup", "usb/a", "usb/b"]] {
        let (code, out, err) = p.run(args);
        assert!(code == 2 && out.is_empty() && err.contains("backup FOLDER"), "{err}");
    }
    assert!(p.names("usb").is_empty());
}

/// The copy is made then, and nobody would know from the error alone.
#[test]
fn an_ok_that_nobody_can_read_says_that_the_copy_is_there() {
    let p = Place::with_ten("stdout");
    let full = fs::File::options().write(true).open("/dev/full").unwrap();
    let out = p.cmd(&["mydir", "backup", "usb/monday"]).stdout(full).output().unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.code() == Some(3) && err.contains("the copy is whole"), "{err}");
    assert_eq!(p.ok(&["usb/monday", "count"]), "10\n");
}
