//! End to end: `minikv <dir> repair` with the real program and real files. Rules S16 to S21.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-repair-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Dir(dir)
    }
    /// The exit code, stdout and stderr.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_minikv")).arg(&self.0).args(args).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
    }
    /// Runs `load` with these lines.
    fn load(&self, lines: &str) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_minikv")).arg(&self.0).arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.run(args);
        assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
        out
    }
    fn write(&self, from: usize, to: usize) {
        for i in from..=to {
            assert_eq!(self.ok(&["put", &format!("k{i}"), &format!("v{i}")]), format!("ok {i}\n"));
        }
    }
    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }
    fn change(&self, name: &str, change: impl FnOnce(&mut Vec<u8>)) {
        let mut bytes = self.read(name);
        change(&mut bytes);
        std::fs::write(self.0.join(name), bytes).unwrap();
    }
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let names = std::fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
        let mut files: Vec<_> = names.map(|n| (n.clone(), self.read(&n))).collect();
        files.sort();
        files
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `put k1 v1` takes 31 bytes in the log, and so does each up to `put k9 v9`.
const FRAME: usize = 31;

fn the_brief(name: &str) -> Dir {
    let d = Dir::new(name);
    d.write(1, 10);
    d.change("wal", |b| b[6 * FRAME + 20] ^= 1);
    assert_eq!(d.run(&["get", "k1"]).0, 3);
    d
}

// rule: S16 v2, S17 v3, S18 v3, S20 v3
#[test]
fn s16_the_example_from_the_brief() {
    let d = the_brief("brief");
    let before = d.files();
    let line = "minikv: files were set aside with the number 1, and at least 4 writes were given up\n";
    assert_eq!(d.run(&["repair"]), (0, "ok 6\n".into(), line.into()));
    for name in ["wal", "wal.synced"] {
        assert_eq!(d.read(&format!("{name}.damaged-1")), before.iter().find(|f| f.0 == name).unwrap().1);
    }
    let after = d.files();
    assert_eq!(after.len(), before.len() + 2, "no other new file");
    assert_eq!(d.run(&["repair"]), (0, "ok 6\n".into(), String::new()));
    assert_eq!(d.files(), after);

    for i in 1..=10 {
        let expected = if i <= 6 { (0, format!("v{i}\n"), String::new()) } else { (1, String::new(), String::new()) };
        assert_eq!(d.run(&["get", &format!("k{i}")]), expected);
    }
    assert_eq!(d.ok(&["put", "k7", "new"]), "ok 7\n");
}

// rule: S20 v3
#[test]
fn s20_the_line_fits_one_write_and_an_unreadable_note() {
    let d = Dir::new("lines");
    d.write(1, 2);
    d.change("wal", |b| b.truncate(FRAME));
    let line = "minikv: files were set aside with the number 1, and at least 1 write was given up\n";
    assert_eq!(d.run(&["repair"]), (0, "ok 1\n".into(), line.into()));
    d.change("wal.synced", |b| b.iter_mut().for_each(|b| *b ^= 1));
    let line = "minikv: files were set aside with the number 2, and minikv can't tell whether writes are missing\n";
    assert_eq!(d.run(&["repair"]), (0, "ok 1\n".into(), line.into()));
}

// rule: S16 v2, S18 v3
#[test]
fn s18_a_good_store_and_one_with_a_damaged_compaction() {
    let d = Dir::new("compacted");
    d.write(1, 5);
    d.ok(&["compact"]);
    d.write(6, 10);
    let before = d.files();
    assert_eq!(d.ok(&["repair"]), "ok 10\n");
    assert_eq!(d.files(), before);

    d.change("snapshot", |b| {
        let middle = b.len() / 2;
        b[middle] ^= 1;
    });
    let snapshot = d.read("snapshot");
    assert_eq!(d.run(&["repair"]).1, "ok 0\n");
    assert_eq!(d.ok(&["scan"]), "");
    assert_eq!(d.ok(&["put", "a", "1"]), "ok 1\n");
    assert_eq!(d.read("snapshot.damaged-1"), snapshot);
}

// rule: S17 v3, S20 v3
#[test]
fn s17_a_file_that_cant_be_read_stops_repair_before_it_copies_anything() {
    let d = the_brief("unreadable");
    // Reading a folder as a file fails, for every user.
    std::fs::create_dir(d.0.join("store.tmp")).unwrap();
    let names = || std::fs::read_dir(&d.0).unwrap().count();
    let before = names();
    let (code, out, err) = d.run(&["repair"]);
    assert_eq!((code, out.as_str(), names()), (3, "", before), "{err}");
    assert!(!err.contains("set aside"), "{err}");
    assert!(err.starts_with("minikv: I/O error: ") && err.contains("store.tmp"), "{err}");
}

/// Criteria 1, 2 and 6 of change 42.
// rule: S16 v2, S17 v3, S20 v3
#[test]
fn s16_one_byte_behind_the_snapshot() {
    for (damaged_log, kept, line) in [(false, 10, "minikv can't tell whether writes are missing"), (true, 7, "at least 3 writes were given up")] {
        let d = Dir::new(&format!("behind-{kept}"));
        d.write(1, 5);
        d.ok(&["compact"]);
        d.write(6, 10);
        d.change("snapshot", |b| b.push(b'x'));
        if damaged_log {
            d.change("wal", |b| b[2 * FRAME + 20] ^= 1);
        }
        let before = d.files();
        assert_eq!(d.run(&["get", "k1"]).0, 3);
        let line = format!("minikv: files were set aside with the number 1, and {line}\n");
        assert_eq!(d.run(&["repair"]), (0, format!("ok {kept}\n"), line));
        for i in 1..=kept {
            assert_eq!(d.ok(&["get", &format!("k{i}")]), format!("v{i}\n"));
        }
        assert_eq!(d.ok(&["count"]), format!("{kept}\n"));
        for (name, bytes) in before.iter().filter(|f| f.0 != "lock") {
            assert_eq!(&d.read(&format!("{name}.damaged-1")), bytes, "{name}");
        }
        if damaged_log {
            d.change("wal", |b| b[20] ^= 1);
            let before = d.files();
            assert_eq!(d.run(&["repair"]).1, "ok 5\n");
            assert_eq!(d.read("wal.damaged-2"), before.iter().find(|f| f.0 == "wal").unwrap().1);
            assert_eq!(d.read("wal.damaged-1"), before.iter().find(|f| f.0 == "wal.damaged-1").unwrap().1);
        } else {
            assert_eq!(d.ok(&["put", "a", "1"]), "ok 11\n");
        }
    }
}

/// Criterion 4 of change 42.
// rule: S17 v3, S18 v3, S20 v3
#[test]
fn s18_a_damaged_note_is_set_aside_also_if_the_store_opens() {
    let lines: String = (1..=10).map(|i| format!("put k{i} v{i}\n")).collect();
    let spoil: [fn(&mut Vec<u8>); 2] = [|b| b[5] ^= 1, |b| b.truncate(b.len() - 1)];
    for (which, spoil) in spoil.into_iter().enumerate() {
        let d = Dir::new(&format!("note-{which}"));
        assert!(d.load(&lines).ends_with("ok 10\n"));
        d.change("wal.synced", spoil);
        let note = d.read("wal.synced");
        if which == 0 {
            assert_eq!(d.ok(&["get", "k1"]), "v1\n");
        }
        assert_eq!(d.read("wal.synced"), note);
        let line = "minikv: files were set aside with the number 1, and minikv can't tell whether writes are missing; it may only have been a power cut\n";
        assert_eq!(d.run(&["repair"]), (0, "ok 10\n".into(), line.into()));
        assert_eq!(d.read("wal.synced.damaged-1"), note);
        let after = d.files();
        assert_eq!(d.ok(&["repair"]), "ok 10\n");
        assert_eq!(d.files(), after);
    }
}

/// Something else was broken than the note alone, so nothing is said about a power cut.
// rule: S20 v3
#[test]
fn s20_no_power_cut_is_named_if_the_log_or_the_snapshot_is_damaged_too() {
    for name in ["wal", "snapshot"] {
        let d = Dir::new(&format!("note-and-{name}"));
        d.write(1, 1);
        d.ok(&["compact"]);
        assert!(d.load("put k2 v2\nput k3 v3\n").ends_with("ok 3\n"));
        d.change("wal.synced", |b| b.truncate(b.len() - 1));
        d.change(name, |b| b.push(b'x'));
        let line = "minikv: files were set aside with the number 1, and minikv can't tell whether writes are missing\n";
        assert_eq!(d.run(&["repair"]), (0, "ok 3\n".into(), line.into()), "{name}");
    }
}

/// The repair is done, but nobody hears `ok`. That is an error too, and it says everything in one line.
// rule: S20 v3
#[test]
fn s20_an_ok_that_cant_be_printed_is_an_error_with_the_same_words() {
    let note = Dir::new("full-note");
    assert!(note.load("put k1 v1\nput k2 v2\n").ends_with("ok 2\n"));
    note.change("wal.synced", |b| b.truncate(b.len() - 1));
    let cases = [
        (the_brief("full"), "at least 4 writes were given up", "ok 6\n"),
        (note, "minikv can't tell whether writes are missing; it may only have been a power cut", "ok 2\n"),
    ];
    for (d, words, ok) in cases {
        // Only Linux has this file, on which every write fails.
        let Ok(full) = std::fs::File::options().write(true).open("/dev/full") else { return };
        let out = Command::new(env!("CARGO_BIN_EXE_minikv")).arg(&d.0).arg("repair").stdout(full).output().unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!((out.status.code(), err.lines().count()), (Some(3), 1), "{err}");
        let end = format!("; files were set aside with the number 1, and {words}; run repair again\n");
        assert!(err.starts_with("minikv: I/O error: ") && err.ends_with(&end), "{err}");
        assert_eq!(d.ok(&["repair"]), ok);
    }
}

// rule: S12 v1, S16 v2
#[test]
fn s12_a_login_ends_on_time_also_after_a_repair() {
    let d = Dir::new("times");
    // The program takes the time somewhere between these two.
    let before = std::time::Instant::now();
    d.ok(&["put", "session", "anna", "ttl", "4"]);
    let after = std::time::Instant::now();
    d.ok(&["put", "milk", "2"]);
    d.ok(&["put", "eggs", "12"]);
    d.change("wal", |b| *b.last_mut().unwrap() ^= 1);
    assert_eq!(d.run(&["repair"]).1, "ok 2\n");
    let there = d.run(&["get", "session"]);
    if before.elapsed().as_millis() < 4000 {
        assert_eq!(there, (0, "anna\n".into(), String::new()));
    }
    std::thread::sleep(std::time::Duration::from_millis(4100).saturating_sub(after.elapsed()));
    assert_eq!(d.run(&["get", "session"]), (1, String::new(), String::new()));
    assert_eq!(d.ok(&["scan"]), "milk\t2\n");
}

// rule: S21 v2
#[test]
fn s21_a_mistyped_folder_is_an_error_and_not_a_new_store() {
    let refused = |d: &Dir| {
        let (code, out, err) = d.run(&["repair"]);
        assert_eq!((code, out.as_str()), (3, ""));
        assert!(!err.is_empty());
    };
    let d = Dir::new("missing");
    refused(&d);
    assert!(!Path::new(&d.0).exists());
    std::fs::create_dir(&d.0).unwrap();
    refused(&d);
    assert_eq!(d.files(), []);
    std::fs::write(d.0.join("raft"), "").unwrap();
    refused(&d);
    assert_eq!(d.files().len(), 1);
}

/// A folder that can't be looked into is not one without a store. A link to itself is such a folder for every
/// user, also for one who may do everything.
// rule: S21 v2
#[test]
fn s21_a_folder_that_cant_be_looked_into_is_an_error_of_its_own() {
    let d = Dir::new("loop");
    std::os::unix::fs::symlink(&d.0, &d.0).unwrap();
    let (code, out, err) = d.run(&["repair"]);
    let (_, _, err_of_scan) = d.run(&["scan"]);
    std::fs::remove_file(&d.0).unwrap();
    assert_eq!((code, out.as_str()), (3, ""));
    assert!(!err.contains("no store"), "{err}");
    assert!(err.starts_with("minikv: I/O error: ") && err_of_scan.starts_with("minikv: I/O error: "), "{err}{err_of_scan}");
}

/// Two of the files, because the program looks for the first before the store does.
// rule: S17 v3
#[test]
fn s17_a_file_that_is_a_link_to_itself_is_named() {
    for name in ["wal", "snapshot"] {
        let d = the_brief(&format!("loop-{name}"));
        let path = d.0.join(name);
        let _ = std::fs::remove_file(&path);
        std::os::unix::fs::symlink(&path, &path).unwrap();
        let count = || std::fs::read_dir(&d.0).unwrap().count();
        let before = count();
        let (code, out, err) = d.run(&["repair"]);
        assert_eq!((code, out.as_str(), count()), (3, "", before), "{err}");
        assert!(err.starts_with("minikv: I/O error: ") && err.contains(&format!(" {name}: ")), "{err}");
    }
}

// rule: S16 v2
#[test]
fn s16_a_store_in_use_is_not_repaired() {
    let d = the_brief("in-use");
    let before = d.files();
    let lock = std::fs::File::create(d.0.join("lock")).unwrap();
    lock.try_lock().unwrap();
    assert_eq!(d.run(&["repair"]).0, 3);
    drop(lock);
    assert_eq!(d.files(), before);
    assert_eq!(d.run(&["repair", "now"]).0, 2);
}
