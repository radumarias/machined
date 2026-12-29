//! End to end: `minikv <dir> backup <folder>` with the real program and real files.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MINIKV: &str = env!("CARGO_BIN_EXE_minikv");

/// A folder for one test, with everything of that test in it.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        Place(dir)
    }
    /// With ten writes in `mydir`.
    fn with_store(name: &str) -> Self {
        let p = Place::new(name);
        let lines: String = (1..=10).map(|i| format!("put k{i} v{i}\n")).collect();
        p.load("mydir", &lines);
        p
    }
    /// Runs `minikv` in this folder, so that all names can be short.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        text(Command::new(MINIKV).args(args).current_dir(&self.0).output().unwrap())
    }
    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.run(args);
        assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
        out
    }
    fn load(&self, dir: &str, lines: &str) {
        let mut child = Command::new(MINIKV).args([dir, "load"]).current_dir(&self.0).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    }
    /// Each file and folder in here and below, with what the files hold.
    fn everything(&self) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        fn walk(dir: &Path, all: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                // A link, too, is only its name here.
                let kind = fs::symlink_metadata(&path).unwrap();
                all.push((path.clone(), kind.is_file().then(|| fs::read(&path).unwrap())));
                if kind.is_dir() {
                    walk(&path, all);
                }
            }
        }
        let mut all = Vec::new();
        walk(&self.0, &mut all);
        all.sort();
        all
    }
    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
    /// The backup is refused with one line that has these words, and nothing changes.
    fn refused(&self, args: &[&str], words: &str) {
        let before = self.everything();
        let (code, out, err) = self.run(args);
        assert_eq!((code, out.as_str(), err.lines().count()), (3, "", 1), "{args:?}: {err}");
        assert!(err.contains(words), "{args:?}: {err}");
        assert!(self.everything() == before, "{args:?} changed something: {:?}", self.names());
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The exit code (-1 after a signal), stdout and stderr.
fn text(out: Output) -> (i32, String, String) {
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.code().unwrap_or(-1), text(out.stdout), text(out.stderr))
}

#[test]
fn the_example() {
    let p = Place::with_store("example");
    fs::create_dir(p.0.join("usb")).unwrap();
    let store = p.everything();
    assert_eq!(p.ok(&["mydir", "backup", "usb/monday"]), "ok 10\n");
    assert_eq!(p.ok(&["usb/monday", "get", "k3"]), "v3\n");
    assert_eq!(fs::read_dir(p.0.join("usb")).unwrap().count(), 1, "something else is left");
    let after = p.everything();
    assert!(store.iter().all(|file| after.contains(file)), "the store itself changed");
}

#[test]
fn every_command_works_on_the_copy_and_none_reaches_the_first_store() {
    let p = Place::with_store("commands");
    p.ok(&["mydir", "compact"]);
    p.ok(&["mydir", "del", "k1"]);
    p.ok(&["mydir", "put", "k2", "new"]);
    assert_eq!(p.ok(&["mydir", "backup", "copy/"]), "ok 12\n");
    let pairs = p.ok(&["mydir", "scan"]);
    assert_eq!(p.ok(&["copy", "scan"]), pairs);
    assert_eq!(p.ok(&["copy", "count", "k"]), "9\n");
    assert_eq!(p.ok(&["copy", "repair"]), "ok 12\n");
    assert_eq!(p.ok(&["copy", "put", "a", "1"]), "ok 13\n");
    assert_eq!(p.ok(&["copy", "put", "b", "1", "ttl", "1000"]), "ok 14\n");
    assert_eq!(p.ok(&["copy", "del", "k3"]), "ok 15\n");
    assert_eq!(p.ok(&["copy", "compact"]), "ok 15\n");
    p.load("copy", "put c 1\n");
    assert_eq!(p.ok(&["copy", "backup", "copy of copy"]), "ok 16\n");
    assert_eq!(p.ok(&["copy of copy", "scan"]), p.ok(&["copy", "scan"]));
    assert_eq!(p.ok(&["mydir", "scan"]), pairs);
    assert_eq!(p.ok(&["mydir", "put", "a", "2"]), "ok 13\n");
    assert_eq!(p.ok(&["copy", "get", "a"]), "1\n");
}

#[test]
fn an_empty_store_has_a_copy_too() {
    let p = Place::new("empty");
    p.ok(&["mydir", "count"]);
    assert_eq!(p.ok(&["mydir", "backup", "copy"]), "ok 0\n");
    assert_eq!(p.ok(&["copy", "scan"]), "");
    assert_eq!(p.ok(&["copy", "put", "a", "1"]), "ok 1\n");
}

#[test]
fn a_key_ends_in_the_copy_at_the_same_moment() {
    let p = Place::new("ttl");
    p.ok(&["mydir", "put", "short", "1", "ttl", "1"]);
    p.ok(&["mydir", "put", "long", "1", "ttl", "4"]);
    let put = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(p.ok(&["mydir", "backup", "copy"]), "ok 2\n");
    let there = p.run(&["copy", "scan"]);
    if put.elapsed().as_millis() < 3500 {
        assert_eq!(there, (0, "long\t1\n".into(), String::new()));
    }
    std::thread::sleep(std::time::Duration::from_millis(4100).saturating_sub(put.elapsed()));
    assert_eq!(p.ok(&["copy", "scan"]), "");
}

#[test]
fn nothing_that_is_there_is_touched() {
    let p = Place::with_store("there");
    p.ok(&["mydir", "backup", "monday"]);
    p.ok(&["mydir", "put", "k11", "v11"]);
    fs::create_dir(p.0.join("empty")).unwrap();
    fs::write(p.0.join("file"), "mine").unwrap();
    std::os::unix::fs::symlink("nowhere", p.0.join("link")).unwrap();
    for there in ["monday", "monday/", "./monday", "empty", "file", "file/", "link", "link/", "mydir", ".", "..", "", "/"] {
        p.refused(&["mydir", "backup", there], "invalid: ");
    }
    assert_eq!(p.ok(&["monday", "count"]), "10\n");
}

/// Under a name like `snapshot` it would even break the store.
#[test]
fn a_copy_inside_the_store_is_refused() {
    let p = Place::with_store("inside");
    fs::create_dir(p.0.join("mydir/deeper")).unwrap();
    std::os::unix::fs::symlink("mydir", p.0.join("link")).unwrap();
    for inside in ["mydir/snapshot", "mydir/deeper/copy", "link/snapshot", "mydir/../mydir/snapshot"] {
        p.refused(&["mydir", "backup", inside], "inside");
    }
    // The name only starts the same.
    assert_eq!(p.ok(&["mydir", "backup", "mydir2/."]), "ok 10\n");
}

/// A disk that isn't mounted often looks like this. A new folder there would be a copy on the wrong disk.
#[test]
fn the_folder_around_the_copy_has_to_be_there() {
    let p = Place::with_store("around");
    p.refused(&["mydir", "backup", "usb/monday"], "usb");
}

#[test]
fn without_a_good_store_there_is_no_copy() {
    let p = Place::with_store("source");
    p.refused(&["mydri", "backup", "copy"], "no store");
    fs::create_dir(p.0.join("nothing")).unwrap();
    p.refused(&["nothing", "backup", "copy"], "no store");

    let lock = fs::File::create(p.0.join("mydir/lock")).unwrap();
    lock.try_lock().unwrap();
    p.refused(&["mydir", "backup", "copy"], "another process");
    drop(lock);

    let mut log = fs::read(p.0.join("mydir/wal")).unwrap();
    log[50] ^= 1;
    fs::write(p.0.join("mydir/wal"), log).unwrap();
    p.refused(&["mydir", "backup", "copy"], "corrupt");
}

#[test]
fn wrong_words_are_wrong_usage() {
    let p = Place::with_store("usage");
    for words in [&["mydir", "backup"][..], &["mydir", "backup", "a", "b"]] {
        let (code, out, err) = p.run(words);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("backup FOLDER"), "{err}");
    }
    assert_eq!(p.names(), ["mydir"]);
}

/// The store of a node takes no writes from the command line. Its copy belongs to no node, so it does.
#[test]
fn the_copy_of_a_nodes_store_is_a_plain_store() {
    let p = Place::with_store("node");
    fs::write(p.0.join("mydir/raft"), "").unwrap();
    assert_eq!(p.run(&["mydir", "put", "a", "1"]).0, 3);
    assert_eq!(p.ok(&["mydir", "backup", "copy"]), "ok 10\n");
    assert_eq!(p.ok(&["copy", "put", "a", "1"]), "ok 11\n");
}

impl Place {
    /// A backup of a store of 200 kB to `copy`, by a process that may write only a few kB to a file.
    /// The system ends it there in the middle of the write, or with `trap` lets the write fail.
    fn stopped_backup(&self, trap: &str) -> (i32, String, String) {
        self.load("mydir", &format!("put big {}\ncompact\n", "x".repeat(200_000)));
        let script = format!("{trap} ulimit -c 0; ulimit -f 16; exec \"$0\" mydir backup copy");
        text(Command::new("sh").args(["-c", &script, MINIKV]).current_dir(&self.0).output().unwrap())
    }
}

#[test]
fn a_disk_error_leaves_nothing_behind() {
    let p = Place::with_store("error");
    let (code, out, err) = p.stopped_backup("trap '' XFSZ;");
    assert_eq!((code, out.as_str(), err.lines().count()), (3, "", 1), "{err}");
    assert_eq!(p.names(), ["mydir"]);
    assert_eq!(p.ok(&["mydir", "backup", "copy"]), "ok 11\n");
}

#[test]
fn a_killed_backup_leaves_no_copy_and_is_not_in_the_way() {
    let p = Place::with_store("killed");
    assert_eq!(p.stopped_backup(""), (-1, String::new(), String::new()));
    assert_eq!(p.names(), ["copy.unfinished-1", "mydir"]);
    assert_eq!(p.run(&["copy.unfinished-1", "scan"]).0, 3, "half a copy passes for a store");
    let half = || fs::read_dir(p.0.join("copy.unfinished-1")).unwrap().count();
    let before = half();
    assert_eq!(p.ok(&["mydir", "backup", "copy"]), "ok 11\n");
    assert_eq!(p.ok(&["copy", "scan"]), p.ok(&["mydir", "scan"]));
    assert_eq!((p.names(), half()), (vec!["copy".into(), "copy.unfinished-1".into(), "mydir".into()], before));
}

/// The copy is whole, but nobody hears `ok`.
#[test]
fn an_ok_that_cant_be_printed_is_an_error() {
    let p = Place::with_store("full");
    // Only Linux has this file, on which every write fails.
    let Ok(full) = fs::File::options().write(true).open("/dev/full") else { return };
    let out = Command::new(MINIKV).args(["mydir", "backup", "copy"]).current_dir(&p.0).stdout(full).output().unwrap();
    let (code, _, err) = text(out);
    assert_eq!((code, err.lines().count()), (3, 1), "{err}");
    assert!(err.contains("the copy is whole"), "{err}");
    assert_eq!(p.ok(&["copy", "count"]), "10\n");
}
