//! HIDDEN TESTS of change 20, counting. The agent that wrote the code had to work without reading this file.
//! That ended with the change: the file is part of the ordinary tests now, open to everyone.
//!
//! HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE. A person's criteria in `human/changes/0020-count.md`,
//! turned into tests by an agent that writes none of the code. No person wrote or approved them.
//!
//! They need the standard library and the program, nothing else. A test that says "Criterion"
//! is one of the person's, the others follow from the contract.
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// A folder of its own for each test. The store is in `shop` in it, which nobody has made yet.
struct Shop(PathBuf);

/// What a command said, and its exit code.
#[derive(Debug, PartialEq)]
struct Said {
    out: String,
    err: String,
    code: Option<i32>,
}

impl Shop {
    fn new(name: &str) -> Self {
        let top = std::env::temp_dir().join(format!("minikv-count-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(&top).unwrap();
        Shop(top)
    }
    fn dir(&self) -> PathBuf {
        self.0.join("shop")
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir().join(name)
    }
    fn run<S: AsRef<OsStr>>(&self, args: &[S]) -> Said {
        said(start(&self.dir(), args))
    }
    /// A command that has to work.
    fn ok(&self, args: &[&str]) -> String {
        let said = self.run(args);
        assert_eq!(said.code, Some(0), "{args:?}: {said:?}");
        said.out
    }
    /// Many writes with one run of the program.
    fn load(&self, lines: &[u8]) {
        let mut child = start(&self.dir(), &["load"]);
        let mut stdin = child.stdin.take().unwrap();
        let lines = lines.to_vec();
        let feeder = std::thread::spawn(move || stdin.write_all(&lines).unwrap());
        assert_eq!(said(child).code, Some(0));
        feeder.join().unwrap();
    }
    fn counts<S: AsRef<OsStr>>(&self, args: &[S], number: usize) {
        let shown: Vec<_> = args.iter().map(|a| a.as_ref().to_owned()).collect();
        let said = self.run(&count(args));
        assert_eq!((said.out, said.code), (format!("{number}\n"), Some(0)), "count {shown:?}, stderr: {}", said.err);
    }
    /// No number, a reason, and this exit code.
    fn refuses(&self, args: &[&str], code: i32, when: &str) {
        let said = self.run(&count(args));
        assert!(said.out.is_empty() && !said.err.trim().is_empty() && said.code == Some(code), "count {args:?} {when}: {said:?}");
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::set_permissions(self.dir(), fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn count<S: AsRef<OsStr>>(args: &[S]) -> Vec<OsString> {
    std::iter::once("count".into()).chain(args.iter().map(|a| a.as_ref().to_owned())).collect()
}

fn start<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_minikv"));
    command.arg(dir).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

/// Waits for the end, but not forever. What these commands print fits into a pipe.
fn said(mut child: Child) -> Said {
    drop(child.stdin.take());
    let begin = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if begin.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the command never ended");
        }
        sleep(Duration::from_millis(1));
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    child.stderr.take().unwrap().read_to_end(&mut err).unwrap();
    Said { out: String::from_utf8_lossy(&out).into(), err: String::from_utf8_lossy(&err).into(), code }
}

/// Runs `check` once for each byte of the file, with that byte changed.
fn with_each_byte_changed(file: &Path, mut check: impl FnMut(usize)) {
    let good = fs::read(file).unwrap();
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 1 << (i % 8);
        fs::write(file, bad).unwrap();
        check(i);
    }
    fs::write(file, good).unwrap();
}

// Criterion 1: the example from the brief.
// rule: E2 v1
#[test]
fn e2_the_example_from_the_brief() {
    let shop = Shop::new("brief");
    shop.ok(&["put", "milk", "2"]);
    shop.ok(&["put", "milkshake", "4"]);
    shop.ok(&["put", "eggs", "12"]);
    shop.counts::<&str>(&[], 3);
    shop.counts(&["milk"], 2);
}

// Criterion 2: keys, not writes.
// rule: E2 v1
#[test]
fn e2_keys_are_counted_and_not_writes() {
    let shop = Shop::new("writes");
    shop.ok(&["put", "milk", "2"]);
    shop.ok(&["put", "milk", "3"]);
    shop.ok(&["put", "eggs", "12"]);
    shop.ok(&["del", "eggs"]);
    shop.counts::<&str>(&[], 1);
    shop.ok(&["compact"]);
    shop.counts::<&str>(&[], 1);
    // The same for a prefix, also when what is in the snapshot was deleted since.
    shop.counts(&["eggs"], 0);
    shop.ok(&["del", "milk"]);
    shop.counts(&["milk"], 0);
    shop.counts::<&str>(&[], 0);
}

// Criterion 3: nothing there.
// rule: E2 v1
#[test]
fn e2_nothing_there_is_zero_and_no_failure() {
    let shop = Shop::new("nothing");
    assert!(!shop.dir().exists());
    shop.counts::<&str>(&[], 0);
    let shop = Shop::new("nothing-fits");
    shop.ok(&["put", "milk", "2"]);
    for prefix in ["bread", "Milk", "m*"] {
        shop.counts(&[prefix], 0);
    }
}

// Criterion 4: neighbors.
// rule: E2 v1
#[test]
fn e2_neighbors_are_told_apart() {
    let shop = Shop::new("neighbors");
    for key in ["a", "a b", "ab", "abc", "abd", "b"] {
        shop.ok(&["put", key, "1"]);
    }
    for (prefix, number) in [("ab", 3), ("a", 5), ("a ", 1), ("", 6)] {
        shop.counts(&[prefix], number);
    }
}

// Criterion 5: counting changes no answer.
// rule: E3 v1
#[test]
fn e3_the_next_commands_answer_as_without_it() {
    let shop = Shop::new("next");
    shop.ok(&["put", "milk", "2"]);
    shop.ok(&["put", "eggs", "12"]);
    shop.counts::<&str>(&[], 2);
    shop.counts(&["milk"], 1);
    assert_eq!(shop.ok(&["put", "bread", "1"]), "ok 3\n");
    assert_eq!(shop.ok(&["scan"]), "bread\t1\neggs\t12\nmilk\t2\n");
}

/// A node that is alone in its list of addresses.
struct Lone {
    child: Child,
    addr: String,
}

impl Lone {
    fn start(shop: &Shop, addr: &str) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_minikv"))
            .arg(shop.dir())
            .args(["node", "0", addr])
            .stdin(Stdio::null())
            .stderr(File::options().create(true).append(true).open(shop.0.join("stderr")).unwrap())
            .spawn()
            .unwrap();
        Lone { child, addr: addr.into() }
    }
    /// Asks again until the answer is this one.
    fn answers(&self, line: &str, wanted: &str, within: Duration) {
        let begin = Instant::now();
        let mut last = None;
        while last.as_deref() != Some(wanted) {
            assert!(begin.elapsed() < within, "{line:?} never gave {wanted:?} within {within:?}, but {last:?}");
            sleep(Duration::from_millis(20));
            last = self.ask(line);
        }
    }
    fn ask(&self, line: &str) -> Option<String> {
        let mut conn = TcpStream::connect(&self.addr).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        writeln!(conn, "{line}").ok()?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).ok()?;
        (!answer.is_empty()).then(|| answer.trim_end().to_string())
    }
}

impl Drop for Lone {
    /// This is `kill -9`.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_address() -> String {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string()
}

// Criterion 6, the first half: the folder of a node that runs.
// rule: E4 v1
#[test]
fn e4_a_running_node_is_not_counted() {
    let shop = Shop::new("node-runs");
    let node = Lone::start(&shop, &free_address());
    node.answers("put milk 2", "ok 1", Duration::from_secs(10));
    shop.refuses(&[], 3, "while the node runs");
    shop.refuses(&["milk"], 3, "while the node runs");
    // The contract leaves this line out of scope, so it is wrong like any other.
    node.answers("count", "error", Duration::from_secs(2));
    node.answers("get milk", "value 2", Duration::from_secs(2));
    drop(node);
    shop.counts::<&str>(&[], 1);
}

// Criterion 6, the second half: the node stopped, and comes back afterwards. Then once more.
// rule: E3 v1
#[test]
fn e3_a_node_starts_again_after_its_folder_was_counted() {
    let shop = Shop::new("node-stops");
    let addr = free_address();
    let node = Lone::start(&shop, &addr);
    node.answers("put milk 2", "ok 1", Duration::from_secs(10));
    drop(node);
    shop.counts::<&str>(&[], 1);
    let node = Lone::start(&shop, &addr);
    node.answers("get milk", "value 2", Duration::from_secs(5));
    drop(node);
    // What a new leader adds for itself is no key.
    shop.counts::<&str>(&[], 1);
    shop.counts(&["milk"], 1);
    let node = Lone::start(&shop, &addr);
    node.answers("get milk", "value 2", Duration::from_secs(5));
}

// Criterion 7: a damaged store.
// rule: E4 v1
#[test]
fn e4_a_damaged_log_gives_no_number() {
    let shop = Shop::new("damage");
    shop.ok(&["put", "milk", "2"]);
    shop.ok(&["put", "eggs", "12"]);
    let good = fs::read(shop.file("wal")).unwrap();
    let mut bad = good.clone();
    bad[good.len() / 2] ^= 1;
    fs::write(shop.file("wal"), bad).unwrap();
    shop.refuses(&[], 3, "with a changed byte in the middle of the log");
    fs::write(shop.file("wal"), good).unwrap();
    shop.counts::<&str>(&[], 2);
}

// Criterion 8: wrong usage.
// rule: E4 v1
#[test]
fn e4_two_prefixes_are_wrong_usage() {
    let shop = Shop::new("usage");
    shop.ok(&["put", "milk", "2"]);
    shop.refuses(&["milk", "eggs"], 2, "with two prefixes");
    assert!(shop.run(&["count", "milk", "eggs"]).err.contains("usage"));
    // An empty one is still one too many.
    shop.refuses(&["milk", ""], 2, "with two prefixes");
    shop.counts(&["milk"], 1);
}

// From here on: what the contract implies and nobody wrote an example for.

// rule: E2 v1
#[test]
fn e2_a_prefix_is_bytes_and_not_letters() {
    let shop = Shop::new("bytes");
    let keys: [&[u8]; 7] = ["ä".as_bytes(), "äb".as_bytes(), "ö".as_bytes(), b"\xff", b"\xff\xff", b"\xff\xffa", b"*"];
    for key in keys {
        assert_eq!(shop.run(&[OsStr::new("put"), OsStr::from_bytes(key), OsStr::new("1")]).code, Some(0));
    }
    // The first byte of ä and ö is the same. It is no letter of its own.
    let wanted: [(&[u8], usize); 7] = [(b"\xc3", 3), ("ä".as_bytes(), 2), (b"\xff", 3), (b"\xff\xff", 2), (b"\xff\xff\xff", 0), (b"*", 1), (b"?", 0)];
    for (prefix, number) in wanted {
        shop.counts(&[OsStr::from_bytes(prefix)], number);
    }
}

// rule: E2 v1
#[test]
fn e2_pairs_are_counted_and_not_lines_or_values() {
    let shop = Shop::new("lines");
    shop.ok(&["put", "list", "milk\nmilk\nmilk"]);
    shop.ok(&["put", "two\nlines", "milk"]);
    shop.ok(&["put", "nothing", ""]);
    shop.counts::<&str>(&[], 3);
    shop.counts(&["milk"], 0);
    shop.counts(&["two\nl"], 1);
}

// rule: E2 v1
#[test]
fn e2_a_long_prefix_is_no_error() {
    let shop = Shop::new("long");
    let longest = "k".repeat(1024);
    shop.ok(&["put", &longest, "1"]);
    shop.counts(&[&longest], 1);
    // No key can be this long, so none starts with it.
    shop.counts(&["k".repeat(1025)], 0);
}

// rule: E2 v1
#[test]
fn e2_large_numbers_are_plain_digits() {
    let shop = Shop::new("large");
    let lines: String = (0..1234).map(|i| format!("put key{i} {i}\n")).collect();
    shop.load(lines.as_bytes());
    shop.counts::<&str>(&[], 1234);
    // key12, key120 to key129, key1200 to key1233.
    shop.counts(&["key12"], 1 + 10 + 34);
}

// rule: E2 v1
#[test]
fn e2_the_number_fits_whatever_was_written() {
    let shop = Shop::new("random");
    let mut state = 20u64;
    let mut roll = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    let pieces: [&[u8]; 6] = [b"a", b"b", b"*", b"\xc3", b"\xa4", b"\xff"];
    let mut keys = BTreeSet::new();
    for round in 0..4 {
        let mut lines = Vec::new();
        for _ in 0..120 {
            let length = 1 + roll(4);
            let key: Vec<u8> = (0..length).flat_map(|_| pieces[roll(6)].to_vec()).collect();
            if roll(3) == 0 {
                keys.remove(&key);
                lines.extend([b"del ", &key[..], b"\n"].concat());
            } else {
                lines.extend([b"put ", &key[..], b" v\n"].concat());
                keys.insert(key);
            }
        }
        if round % 2 == 1 {
            lines.extend(b"compact\n");
        }
        shop.load(&lines);
        shop.counts::<&str>(&[], keys.len());
        for _ in 0..40 {
            let length = roll(4);
            let prefix: Vec<u8> = (0..length).flat_map(|_| pieces[roll(6)].to_vec()).collect();
            let number = keys.iter().filter(|k| k.starts_with(&prefix)).count();
            shop.counts(&[OsStr::from_bytes(&prefix)], number);
        }
    }
}

// The constraint about a folder without a store.
// rule: E2 v1
#[test]
fn e2_a_folder_without_a_store_gets_an_empty_one() {
    let shop = Shop::new("no-store");
    fs::create_dir(shop.dir()).unwrap();
    fs::write(shop.file("notes.txt"), "mine").unwrap();
    shop.counts(&["milk"], 0);
    shop.counts::<&str>(&[], 0);
    assert_eq!(fs::read_to_string(shop.file("notes.txt")).unwrap(), "mine");
    assert_eq!(shop.ok(&["scan"]), "");
    assert_eq!(shop.ok(&["put", "milk", "2"]), "ok 1\n");
    shop.counts::<&str>(&[], 1);
}

// rule: E3 v1
#[test]
fn e3_half_a_write_after_a_crash_is_no_key_and_no_trouble() {
    let shop = Shop::new("crash");
    shop.ok(&["put", "milk", "2"]);
    let one = fs::read(shop.file("wal")).unwrap();
    shop.ok(&["put", "milk", "2"]);
    let two = fs::read(shop.file("wal")).unwrap();
    // A third write that the crash cut in the middle. It was never acknowledged.
    let third = &two[one.len()..];
    let torn = [&two[..], &third[..third.len() / 2]].concat();
    fs::write(shop.file("wal"), torn).unwrap();
    shop.counts::<&str>(&[], 1);
    shop.counts(&["m"], 1);
    assert_eq!(shop.ok(&["put", "eggs", "12"]), "ok 3\n");
    shop.counts::<&str>(&[], 2);
    assert_eq!(shop.ok(&["scan"]), "eggs\t12\nmilk\t2\n");
}

// rule: E3 v1
#[test]
fn e3_a_folder_that_cannot_be_written_to_is_refused() {
    let shop = Shop::new("read-only");
    shop.ok(&["put", "milk", "2"]);
    let files: Vec<PathBuf> = fs::read_dir(shop.dir()).unwrap().map(|e| e.unwrap().path()).collect();
    let all = |file_mode, dir_mode| {
        files.iter().for_each(|f| fs::set_permissions(f, fs::Permissions::from_mode(file_mode)).unwrap());
        fs::set_permissions(shop.dir(), fs::Permissions::from_mode(dir_mode)).unwrap();
    };
    all(0o444, 0o555);
    // The system lets root write everywhere, so root can't see this one.
    let can_write_anyway = File::create(shop.file("probe")).is_ok();
    if !can_write_anyway {
        shop.refuses(&[], 3, "in a folder that can't be written to");
        shop.refuses(&["milk"], 3, "in a folder that can't be written to");
    }
    all(0o644, 0o755);
    shop.counts::<&str>(&[], 1);
}

// The constraint about others while `count` runs. The log is a pipe here, so that `count` has to
// wait in the middle of its work until the test lets it go on.
// rule: E3 v1
#[test]
fn e3_others_are_refused_while_it_runs() {
    let shop = Shop::new("others");
    fs::create_dir(shop.dir()).unwrap();
    assert!(Command::new("mkfifo").arg(shop.file("wal")).status().unwrap().success());
    let counting = start(&shop.dir(), &["count"]);
    // A pipe can be opened like this only once somebody reads it.
    let no_wait = if cfg!(target_os = "linux") { 0o4000 } else { 4 };
    let begin = Instant::now();
    let pipe = loop {
        match File::options().write(true).custom_flags(no_wait).open(shop.file("wal")) {
            Ok(pipe) => break pipe,
            Err(e) => assert!(begin.elapsed() < Duration::from_secs(10), "count doesn't read the log: {e}"),
        }
        sleep(Duration::from_millis(5));
    };
    for other in [&["put", "milk", "2"][..], &["get", "milk"], &["scan"], &["count"]] {
        let said = shop.run(other);
        assert!(said.code == Some(3) && said.out.is_empty() && !said.err.is_empty(), "{other:?} while count runs: {said:?}");
    }
    drop(pipe);
    let said = said(counting);
    assert_eq!((said.out.as_str(), said.code), ("0\n", Some(0)), "{}", said.err);
    assert_eq!(shop.ok(&["scan"]), "", "the refused put wrote something");
    assert_eq!(shop.ok(&["put", "milk", "2"]), "ok 1\n");
}

// rule: E4 v1
#[test]
fn e4_a_folder_that_another_command_has_is_not_counted() {
    let shop = Shop::new("busy");
    let mut load = start(&shop.dir(), &["load"]);
    load.stdin.as_mut().unwrap().write_all(b"put milk 2\n").unwrap();
    let mut line = String::new();
    BufReader::new(load.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "ok 1\n");
    shop.refuses(&[], 3, "while load has the folder");
    shop.refuses(&["bread"], 3, "while load has the folder");
    assert_eq!(said(load).code, Some(0));
    shop.counts::<&str>(&[], 1);
}

// rule: E4 v1
#[test]
fn e4_no_damaged_byte_of_the_log_gives_a_number() {
    let shop = Shop::new("each-byte");
    shop.ok(&["put", "milk", "2"]);
    shop.ok(&["put", "eggs", "12"]);
    let wal = shop.file("wal");
    // No key starts with `bread`, and still 0 would be a wrong answer.
    let ask = |i: usize| if i.is_multiple_of(2) { vec![] } else { vec!["bread"] };
    with_each_byte_changed(&wal, |i| shop.refuses(&ask(i), 3, &format!("with byte {i} of the log changed")));
    let good = fs::read(&wal).unwrap();
    for i in 0..good.len() {
        fs::write(&wal, &good[..i]).unwrap();
        shop.refuses(&ask(i), 3, &format!("with a log cut to {i} bytes"));
    }
    fs::write(&wal, good).unwrap();
    shop.counts::<&str>(&[], 2);
}

/// Which other files there are is the author's choice, and a damaged byte there may not matter.
/// So here the right number is fine too, but never a wrong one.
// rule: E4 v1
#[test]
fn e4_no_damaged_byte_of_any_file_gives_a_wrong_number() {
    let shop = Shop::new("each-file");
    shop.ok(&["put", "milk", "2"]);
    shop.ok(&["put", "milkshake", "4"]);
    shop.ok(&["compact"]);
    shop.ok(&["put", "eggs", "12"]);
    let names: Vec<OsString> = fs::read_dir(shop.dir()).unwrap().map(|e| e.unwrap().file_name()).collect();
    let good: Vec<Vec<u8>> = names.iter().map(|n| fs::read(shop.dir().join(n)).unwrap()).collect();
    for name in &names {
        with_each_byte_changed(&shop.dir().join(name), |i| {
            let (args, number) = if i % 2 == 0 { (&["count"][..], "3\n") } else { (&["count", "milk"][..], "2\n") };
            let said = shop.run(args);
            let refused = said.out.is_empty() && !said.err.is_empty() && said.code == Some(3);
            let right = said.out == number && said.code == Some(0);
            assert!(refused || right, "{args:?} with byte {i} of {name:?} changed: {said:?}");
            // Opening may have repaired something. Each byte is damage in a store that was whole.
            names.iter().zip(&good).for_each(|(n, bytes)| fs::write(shop.dir().join(n), bytes).unwrap());
        });
    }
}

// rule: E4 v1
#[test]
fn e4_what_cannot_be_read_gives_no_number() {
    let shop = Shop::new("unreadable");
    fs::write(shop.dir(), "a file and no folder").unwrap();
    shop.refuses(&[], 3, "on a file");
    let shop = Shop::new("broken-log");
    shop.ok(&["put", "milk", "2"]);
    shop.counts::<&str>(&[], 1);
    fs::remove_file(shop.file("wal")).unwrap();
    fs::create_dir(shop.file("wal")).unwrap();
    shop.refuses(&[], 3, "with a folder in place of the log");
    shop.refuses(&["bread"], 3, "with a folder in place of the log");
}
