//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person writes these tests or checks them. No person wrote or approved them.
//!
//! Hidden tests for change 47, `backup`. A separate agent wrote them from the accepted contract and its criteria,
//! without reading any code of the change. The agent that writes the code never sees this file while it works.
//! It needs nothing but the standard library and `minikv`. Its simulated disk is its own, by the rules in
//! `human/contracts/disk.md`, so that no change to the test tools can touch it.
//!
//! A `cN` in a test's name is the number of its criterion. The others are cases that the contract implies.
//! What a stop or a second program does while `backup` is at work depends on time. Those tests judge only what they
//! saw for certain, try again if the moment had passed, and fail if they never met one.

use minikv::codec::{decode_frame, Op, MAX_KEY};
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use std::cell::{Cell, RefCell, RefMut};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

type Files = BTreeMap<String, Vec<u8>>;

// ---------------------------------------------------------------------------------------------
// The real program
// ---------------------------------------------------------------------------------------------

/// A folder for one test, with an empty folder `usb` in it. Every command runs in it, so `shop` and `usb/monday`
/// are what the criteria call them.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-hidden-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("usb")).unwrap();
        Place(dir)
    }
    /// `put k1 v1` to `put k10 v10`, each a command of its own, in `shop`.
    fn ten_writes(name: &str) -> Self {
        let p = Place::new(name);
        for i in 1..=10 {
            p.says("shop", &["put", &format!("k{i}"), &format!("v{i}")], &format!("ok {i}\n"));
        }
        p
    }
    fn path(&self, name: impl AsRef<Path>) -> PathBuf {
        self.0.join(name)
    }
    fn exists(&self, name: &str) -> bool {
        self.path(name).symlink_metadata().is_ok()
    }
    fn command(&self, args: &[&OsStr]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_minikv"));
        c.args(args).current_dir(&self.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c
    }
    fn run(&self, dir: &str, args: &[&str]) -> Output {
        let args: Vec<&OsStr> = std::iter::once(dir).chain(args.iter().copied()).map(OsStr::new).collect();
        self.command(&args).output().unwrap()
    }
    /// Runs it with these lines on stdin.
    fn load(&self, dir: &str, lines: &str) -> Output {
        let mut child = self.command(&[dir.as_ref(), "load".as_ref()]).stdin(Stdio::piped()).spawn().unwrap();
        let (mut stdin, lines) = (child.stdin.take().unwrap(), lines.to_string());
        let feeder = std::thread::spawn(move || drop(stdin.write_all(lines.as_bytes())));
        let out = child.wait_with_output().unwrap();
        feeder.join().unwrap();
        out
    }
    fn code(&self, dir: &str, args: &[&str]) -> Option<i32> {
        self.run(dir, args).status.code()
    }
    /// The command works, and this is all it prints on stdout.
    fn says(&self, dir: &str, args: &[&str], want: &str) {
        let out = self.run(dir, args);
        assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(0), want), "{dir} {args:?}: {}", text(&out.stderr));
    }
    fn scan(&self, dir: &str) -> String {
        let out = self.run(dir, &["scan"]);
        assert_eq!(out.status.code(), Some(0), "scan of {dir}: {}", text(&out.stderr));
        text(&out.stdout)
    }
    /// `backup` works, prints this number and nothing else.
    fn backs_up(&self, dir: &str, folder: &str, last: u64) {
        let out = self.run(dir, &["backup", folder]);
        let got = (out.status.code(), text(&out.stdout), text(&out.stderr));
        assert_eq!(got, (Some(0), format!("ok {last}\n"), String::new()), "{dir} backup {folder}");
    }
    /// Refused, as the criteria mean it, and nothing anywhere has changed. Gives what is on stderr.
    fn refuses(&self, dir: &str, folder: &str) -> String {
        let before = self.tree();
        let out = self.run(dir, &["backup", folder]);
        let what = format!("{dir} backup {folder}");
        assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(3), ""), "{what}: {}", text(&out.stderr));
        assert!(!text(&out.stderr).trim().is_empty(), "{what}: no message");
        assert_eq!(self.tree(), before, "{what}: something changed");
        text(&out.stderr)
    }
    /// Everything there is, but for an empty file `lock` in a folder with a store.
    fn tree(&self) -> BTreeMap<PathBuf, Thing> {
        let mut all = tree(&self.0);
        let stores: Vec<PathBuf> = all.keys().filter(|p| p.ends_with("wal")).map(|p| p.with_file_name("lock")).collect();
        for lock in stores {
            if all.get(&lock) == Some(&Thing::File(vec![])) {
                all.remove(&lock);
            }
        }
        all
    }
    fn names_in(&self, dir: &str) -> Vec<OsString> {
        names_in(&self.path(dir))
    }
    fn change(&self, file: &str, how: impl FnOnce(&mut Vec<u8>)) {
        let mut bytes = std::fs::read(self.path(file)).unwrap();
        how(&mut bytes);
        std::fs::write(self.path(file), bytes).unwrap();
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Thing {
    Folder,
    File(Vec<u8>),
    Link(PathBuf),
}

fn tree(dir: &Path) -> BTreeMap<PathBuf, Thing> {
    let mut all = BTreeMap::new();
    for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        let kind = path.symlink_metadata().unwrap().file_type();
        let thing = if kind.is_symlink() {
            Thing::Link(std::fs::read_link(&path).unwrap())
        } else if kind.is_dir() {
            all.extend(tree(&path));
            Thing::Folder
        } else {
            Thing::File(std::fs::read(&path).unwrap())
        };
        all.insert(path, thing);
    }
    all
}

fn names_in(dir: &Path) -> Vec<OsString> {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    names.sort();
    names
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn holds(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|w| w == word.as_bytes())
}

/// Changes a byte in the middle of the `n`th frame of a log, counted from 1.
fn damage_frame(n: usize) -> impl Fn(&mut Vec<u8>) {
    move |wal| {
        let mut start = 0;
        for _ in 1..n {
            start += decode_frame(&wal[start..]).unwrap().1;
        }
        let len = decode_frame(&wal[start..]).unwrap().1;
        wal[start + len / 2] ^= 0x55;
    }
}

fn no_more(bytes: &mut Vec<u8>) {
    bytes.pop();
}

/// Lines for `load` that make a store of 20 MB.
fn much() -> &'static str {
    static LINES: OnceLock<String> = OnceLock::new();
    LINES.get_or_init(|| (0..40).map(|i| format!("put big{i:02} {}\n", format!("{i:02}-value-").repeat(57_000))).collect())
}

/// `shop` has 20 MB in 40 writes. Gives what `scan` prints.
fn large_store(p: &Place) -> String {
    let out = p.load("shop", much());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let scan = p.scan("shop");
    assert!(scan.len() > 20_000_000);
    scan
}

/// Whether this folder has a file of a store in it. The file `lock` is none.
fn has_begun(work: &Path) -> bool {
    std::fs::read_dir(work).is_ok_and(|d| d.filter_map(Result::ok).any(|e| e.file_name() != "lock"))
}

fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(30), "waited too long for {what}");
        std::thread::sleep(Duration::from_micros(200));
    }
}

// rule: E7 v1
#[test]
fn e7_c1_the_example_from_the_brief() {
    let p = Place::ten_writes("c1");
    p.backs_up("shop", "usb/monday", 10);
    p.says("usb/monday", &["get", "k3"], "v3\n");
    assert_eq!(p.scan("usb/monday"), p.scan("shop"));
    assert_eq!(p.names_in("usb"), ["monday"]);
}

// rule: S22 v1, E8 v1
#[test]
fn s22_c1_the_two_stores_go_their_own_ways() {
    let p = Place::ten_writes("c1-two");
    p.backs_up("shop", "usb/monday", 10);
    p.says("usb/monday", &["put", "k3", "new"], "ok 11\n");
    p.says("shop", &["get", "k3"], "v3\n");
    p.says("shop", &["put", "k11", "v11"], "ok 11\n");
    assert_eq!(p.code("usb/monday", &["get", "k11"]), Some(1));
    p.says("usb/monday", &["get", "k3"], "new\n");
}

// rule: E7 v1
#[test]
fn e7_c1_a_slash_at_the_end_does_not_count() {
    let p = Place::ten_writes("c1-slash");
    p.backs_up("shop", "usb/tuesday/", 10);
    assert_eq!(p.names_in("usb"), ["tuesday"]);
    p.says("usb/tuesday", &["get", "k3"], "v3\n");
}

// rule: E12 v1
#[test]
fn e12_c1_only_the_user_who_ran_it_may_open_the_copy() {
    let p = Place::ten_writes("c1-private");
    std::fs::set_permissions(p.path("shop"), PermissionsExt::from_mode(0o777)).unwrap();
    for (folder, umask) in [("usb/a", "000"), ("usb/b", "022"), ("usb/c/", "077")] {
        // With 000, whatever a program makes is open to everybody unless it says otherwise.
        let mut sh = Command::new("sh");
        sh.args(["-c", &format!("umask {umask}; exec \"$0\" \"$@\""), env!("CARGO_BIN_EXE_minikv"), "shop", "backup", folder]);
        let out = sh.current_dir(&p.0).output().unwrap();
        assert_eq!(text(&out.stdout), "ok 10\n", "{}", text(&out.stderr));
        let mode = p.path(folder).metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "umask {umask}: the folder has the mode {mode:o}");
    }
}

// rule: E12 v1
#[test]
fn e12_the_copy_is_private_while_it_is_made() {
    let p = Place::new("private");
    large_store(&p);
    let mut sh = Command::new("sh");
    sh.args(["-c", "umask 000; exec \"$0\" \"$@\"", env!("CARGO_BIN_EXE_minikv"), "shop", "backup", "usb/monday"]);
    let mut child = sh.current_dir(&p.0).stdout(Stdio::null()).spawn().unwrap();
    let mut seen = 0;
    while child.try_wait().unwrap().is_none() {
        for name in p.names_in("usb") {
            // It may have got its real name since.
            let Ok(meta) = p.path("usb").join(&name).metadata() else { continue };
            seen += 1;
            assert_eq!(meta.permissions().mode() & 0o077, 0, "{name:?} is open to others");
        }
    }
    assert!(seen > 0, "never saw the copy being made");
    assert!(child.wait().unwrap().success());
}

// rule: S22 v1
#[test]
fn s22_c2_what_is_in_it_and_what_is_not() {
    let p = Place::new("c2");
    for (i, line) in ["put milk 2", "put milk 3", "put eggs 12", "del eggs", "put session anna ttl 1000", "put brief secret ttl 1"]
        .iter()
        .enumerate()
    {
        p.says("shop", &line.split(' ').collect::<Vec<_>>(), &format!("ok {}\n", i + 1));
    }
    std::thread::sleep(Duration::from_secs(2));
    for folder in ["usb/monday", "usb/after-compact"] {
        p.backs_up("shop", folder, 6);
        assert_eq!(p.scan(folder), "milk\t3\nsession\tanna\n");
        p.says(folder, &["put", "milk", "4"], "ok 7\n");
        let files = tree(&p.path(folder));
        assert!(files.len() > 1);
        p.says("shop", &["compact"], "ok 6\n");
    }
    for folder in ["usb/x", "usb/y"] {
        p.backs_up("shop", folder, 6);
        for (path, thing) in tree(&p.path(folder)) {
            let Thing::File(bytes) = thing else { panic!("{path:?} is no file") };
            for word in ["eggs", "brief", "secret"] {
                assert!(!holds(&bytes, word), "{path:?} holds {word}");
            }
        }
    }
}

// rule: S22 v1
#[test]
fn s22_c2_no_file_of_the_copy_holds_what_is_gone() {
    let p = Place::new("c2-words");
    p.load("shop", "put milk old-milk\nput milk 3\nput eggs 12\ndel eggs\nput brief secret ttl 1\nput note a ttl 1\nput note b\n");
    std::thread::sleep(Duration::from_secs(2));
    // Without a `compact` before, so that all of it is still in the files of the store.
    p.backs_up("shop", "usb/monday", 7);
    assert_eq!(p.scan("usb/monday"), "milk\t3\nnote\tb\n");
    for (path, thing) in tree(&p.path("usb/monday")) {
        let Thing::File(bytes) = thing else { panic!("{path:?} is no file") };
        for word in ["old-milk", "eggs", "brief", "secret"] {
            assert!(!holds(&bytes, word), "{path:?} holds {word}");
        }
    }
}

// rule: S22 v1
#[test]
fn s22_a_key_of_the_copy_still_ends() {
    let p = Place::new("still-ends");
    p.says("shop", &["put", "session", "anna", "ttl", "4"], "ok 1\n");
    let put = Instant::now();
    p.backs_up("shop", "usb/monday", 1);
    p.says("usb/monday", &["get", "session"], "anna\n");
    std::thread::sleep(Duration::from_millis(4100).saturating_sub(put.elapsed()));
    assert_eq!(p.code("usb/monday", &["get", "session"]), Some(1));
    assert_eq!(p.scan("usb/monday"), "");
}

// rule: E10 v1
#[test]
fn e10_c3_nothing_is_overwritten() {
    type Make = fn(&Place, &str);
    let ways: [(&str, Make); 7] = [
        ("a file", |p, at| std::fs::write(p.path(at), "mine").unwrap()),
        ("an empty file", |p, at| std::fs::write(p.path(at), "").unwrap()),
        ("an empty folder", |p, at| std::fs::create_dir(p.path(at)).unwrap()),
        ("a folder with a file", |p, at| {
            std::fs::create_dir(p.path(at)).unwrap();
            std::fs::write(p.path(at).join("notes.txt"), "mine").unwrap();
        }),
        ("a store", |p, at| p.says(at, &["put", "other", "1"], "ok 1\n")),
        ("a link that leads nowhere", |p, at| symlink("not-there", p.path(at)).unwrap()),
        ("a link to a folder", |p, at| {
            std::fs::create_dir(p.path("elsewhere")).unwrap();
            symlink(p.path("elsewhere"), p.path(at)).unwrap();
        }),
    ];
    for (what, make) in ways {
        let p = Place::ten_writes("c3");
        make(&p, "usb/monday");
        for folder in ["usb/monday", "usb/monday/"] {
            let said = p.refuses("shop", folder);
            assert!(said.contains("monday"), "{what}: the message doesn't name it: {said}");
        }
    }
}

// rule: E10 v1
#[test]
fn e10_c3_an_unfinished_folder_from_before_is_not_in_the_way() {
    type Make = fn(&Path);
    let ways: [Make; 5] = [
        |at| {
            std::fs::create_dir(at).unwrap();
            std::fs::write(at.join("wal.synced"), "half of something").unwrap();
        },
        |at| std::fs::create_dir(at).unwrap(),
        |at| std::fs::write(at, "a file").unwrap(),
        |at| symlink("not-there", at).unwrap(),
        |at| {
            std::fs::create_dir(at).unwrap();
            std::fs::create_dir(at.join("deeper")).unwrap();
            std::fs::write(at.join("deeper/notes.txt"), "mine").unwrap();
        },
    ];
    for make in ways {
        for taken in [&["usb/monday.unfinished"][..], &["usb/monday.unfinished", "usb/monday.unfinished-2", "usb/monday.unfinished-4"]] {
            let p = Place::ten_writes("c3-unfinished");
            taken.iter().for_each(|name| make(&p.path(name)));
            let before = tree(&p.path("usb"));
            p.backs_up("shop", "usb/monday", 10);
            let mut after = tree(&p.path("usb"));
            after.retain(|path, _| !path.starts_with(p.path("usb/monday")));
            assert_eq!(after, before, "with {taken:?}");
            assert_eq!(p.scan("usb/monday"), p.scan("shop"));
        }
    }
}

// rule: E11 v2
#[test]
fn e11_c4_no_store_to_copy() {
    let p = Place::new("c4-none");
    p.refuses("shop", "usb/monday");
    p.refuses("deep/er", "usb/monday");
    assert!(!p.exists("shop") && !p.exists("deep"));
    std::fs::create_dir(p.path("shop")).unwrap();
    p.refuses("shop", "usb/monday");
    assert_eq!(p.names_in("shop"), [""; 0]);
    // Files that make no store, as with `repair`.
    for name in ["notes.txt", "raft"] {
        std::fs::write(p.path("shop").join(name), name).unwrap();
        p.refuses("shop", "usb/monday");
        assert!(!p.exists("shop/wal"));
    }
    // The other way round: a store without writes is one.
    p.scan("new");
    p.backs_up("new", "usb/empty", 0);
    assert_eq!(p.scan("usb/empty"), "");
    p.says("usb/empty", &["put", "a", "1"], "ok 1\n");
}

// rule: E11 v2
#[test]
fn e11_c4_a_wrong_place() {
    let p = Place::ten_writes("c4");
    p.says("other", &["put", "a", "1"], "ok 1\n");
    std::fs::create_dir_all(p.path("shop/sub/deeper")).unwrap();
    symlink(p.path("shop/sub"), p.path("into-shop")).unwrap();
    symlink(p.path("shop"), p.path("same-shop")).unwrap();
    std::fs::write(p.path("file"), "").unwrap();
    let shop = p.path("shop").to_str().unwrap().to_string();
    for folder in ["nowhere/monday", "nowhere/at/all", "file/monday", "shop/snapshot", "shop/copy", "shop/copy/"] {
        p.refuses("shop", folder);
    }
    for folder in ["other/snapshot", "other/copy", "other/store.tmp"] {
        p.refuses("shop", folder);
    }
    for folder in ["shop/sub/monday", "shop/sub/deeper/monday", "into-shop/monday", "usb/../shop/sub/monday", "./shop/sub/monday"] {
        p.refuses("shop", folder);
        p.refuses("same-shop", folder);
        p.refuses(&shop, folder);
    }
    p.refuses("shop", &format!("{shop}/sub/monday"));
    assert!(!p.exists("nowhere"));
    p.says("shop", &["get", "k3"], "v3\n");
    p.says("other", &["get", "a"], "1\n");
    // An older copy is a store like any other.
    p.backs_up("shop", "usb/monday", 10);
    p.refuses("shop", "usb/monday/tuesday");
    p.refuses("other", "usb/monday/tuesday");
}

// rule: E11 v2
#[test]
fn e11_c4_wrong_usage() {
    let p = Place::ten_writes("c4-usage");
    p.backs_up("shop", "usb/right", 10);
    let before = p.tree();
    for args in [&["backup"][..], &["backup", "usb/monday", "usb/tuesday"]] {
        let out = p.run("shop", args);
        assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(2), ""), "{args:?}");
        assert!(text(&out.stderr).contains("usage"), "{args:?}: {}", text(&out.stderr));
    }
    assert_eq!(p.tree(), before);
    // It is no line for `load` either.
    assert_eq!(p.load("shop", "backup usb/monday\n").status.code(), Some(2));
    assert!(!p.exists("usb/monday"));
}

// rule: E7 v1
#[test]
fn e7_the_folder_is_a_path_like_any_other() {
    let p = Place::ten_writes("paths");
    symlink("usb", p.path("link")).unwrap();
    let absolute = p.path("usb/absolute").to_str().unwrap().to_string();
    // `shop-copy` only looks as if it were inside `shop`, and the first one has no folder in front at all.
    let folders = ["copy", "shop-copy", "./dot", "usb/../up", "link/linked", "usb/with space", "usb/shop.v1.2", &absolute];
    for folder in folders {
        p.backs_up("shop", folder, 10);
        assert_eq!(p.scan(folder), p.scan("shop"), "{folder}");
    }
    assert_eq!(p.names_in("usb"), ["absolute", "linked", "shop.v1.2", "with space"]);
    assert_eq!(p.names_in("."), ["copy", "dot", "link", "shop", "shop-copy", "up", "usb"]);
    // A name in no known letters is a name too.
    let odd = Path::new("usb").join(OsStr::from_bytes(b"mon\xffday"));
    let out = p.command(&["shop".as_ref(), "backup".as_ref(), odd.as_ref()]).output().unwrap();
    assert_eq!(text(&out.stdout), "ok 10\n", "{}", text(&out.stderr));
    assert!(p.path(&odd).join("snapshot").exists());
    assert_eq!(p.names_in("usb").len(), 5);
    // Meant from the folder in which the command runs, and not from `<dir>`.
    assert!(!p.exists("shop/copy"));
}

// rule: E11 v2, E8 v1
#[test]
fn e11_c5_a_damaged_store() {
    let p = Place::ten_writes("c5");
    p.change("shop/wal", damage_frame(7));
    let said = p.refuses("shop", "usb/monday");
    assert!(said.contains("repair"), "{said}");
    p.says("shop", &["repair"], "ok 6\n");
    p.backs_up("shop", "usb/monday", 6);
    let names = p.names_in("usb/monday");
    assert!(!names.iter().any(|n| text(n.as_bytes()).contains(".damaged-")), "{names:?}");
    assert_eq!(p.scan("usb/monday"), p.scan("shop"));
}

// rule: E11 v2, E8 v1
#[test]
fn e11_a_store_that_the_other_commands_take_but_repair_would_not() {
    let lines: String = (1..=10).map(|i| format!("put k{i} v{i}\n")).collect();
    type Damage = (&'static str, fn(&mut Vec<u8>));
    // The start of the note, its end, and bytes behind the log. `get` takes each of them without a word.
    let damages: [Damage; 3] = [("wal.synced", |b| b[5] ^= 0x55), ("wal.synced", no_more), ("wal", |b| b.extend([7; 5]))];
    for (file, damage) in damages {
        let p = Place::new("c5-taken");
        assert_eq!(p.load("shop", &lines).status.code(), Some(0));
        p.change(&format!("shop/{file}"), damage);
        let before = p.tree();
        p.says("shop", &["get", "k1"], "v1\n");
        for (path, thing) in &before {
            if let Thing::File(bytes) = thing {
                std::fs::write(path, bytes).unwrap();
            }
        }
        let said = p.refuses("shop", "usb/monday");
        assert!(said.contains("repair"), "{file}: {said}");
        // As if `backup` had never run (E8).
        let out = p.run("shop", &["repair"]);
        assert_eq!(text(&out.stdout), "ok 10\n");
        assert!(text(&out.stderr).contains("files were set aside with the number 1"), "{file}: {}", text(&out.stderr));
        p.backs_up("shop", "usb/monday", 10);
    }
}

// rule: E8 v1
#[test]
fn e8_the_original_stays() {
    let p = Place::ten_writes("stays");
    let before = tree(&p.path("shop"));
    p.backs_up("shop", "usb/monday", 10);
    p.refuses("shop", "usb/monday");
    p.refuses("shop", "nowhere/monday");
    assert_eq!(tree(&p.path("shop")), before, "the last command before ended normally, so nothing was left to tidy up");
    let out = p.run("shop", &["repair"]);
    assert_eq!((text(&out.stdout), text(&out.stderr)), ("ok 10\n".into(), String::new()));
    p.says("shop", &["put", "k11", "v11"], "ok 11\n");
    assert_eq!(p.scan("usb/monday").lines().count(), 10);
}

// rule: E7 v1
#[test]
fn e7_every_command_works_on_the_copy() {
    let p = Place::ten_writes("commands");
    p.says("shop", &["del", "k5"], "ok 11\n");
    p.backs_up("shop", "usb/monday", 11);
    let copy = "usb/monday";
    let out = p.run(copy, &["repair"]);
    assert_eq!((text(&out.stdout), text(&out.stderr)), ("ok 11\n".into(), String::new()), "the copy is a store that is fine");
    p.says(copy, &["count"], "9\n");
    p.says(copy, &["count", "k1"], "2\n");
    p.says(copy, &["del", "k1"], "ok 12\n");
    p.says(copy, &["put", "s", "x", "ttl", "1000"], "ok 13\n");
    let out = p.load(copy, "put l 1\ncompact\ndel l\n");
    assert_eq!(text(&out.stdout), "ok 14\nok 14\nok 15\n");
    p.says(copy, &["compact"], "ok 15\n");
    // A copy of the copy. That is also the way back.
    p.backs_up(copy, "back", 15);
    assert_eq!(p.scan("back"), p.scan(copy));
    p.says("back", &["put", "z", "1"], "ok 16\n");
    p.says("shop", &["count"], "9\n");
}

// ---------------------------------------------------------------------------------------------
// A node
// ---------------------------------------------------------------------------------------------

/// A node that is alone in its list of addresses, in the folder `node`.
struct Node<'a> {
    place: &'a Place,
    addr: String,
    child: Option<Child>,
}

impl<'a> Node<'a> {
    fn new(place: &'a Place) -> Self {
        let held = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut n = Node { place, addr: held.local_addr().unwrap().to_string(), child: None };
        drop(held);
        n.up();
        n
    }
    fn up(&mut self) {
        let args = ["node", "node", "0", &self.addr].map(OsStr::new);
        let mut c = self.place.command(&args);
        self.child = Some(c.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    }
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
    fn ask(&self, line: &str) -> Option<String> {
        let mut conn = TcpStream::connect(&self.addr).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        writeln!(conn, "{line}").ok()?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).ok()?;
        Some(answer.trim_end().to_string())
    }
    fn answers(&self, line: &str, within: u64, good: impl Fn(&str) -> bool) {
        let start = Instant::now();
        while !self.ask(line).is_some_and(|a| good(&a)) {
            assert!(start.elapsed() < Duration::from_secs(within), "no good answer to {line:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn write(&self, line: &str) {
        self.answers(line, 15, |a| a.starts_with("ok "));
    }
}

impl Drop for Node<'_> {
    fn drop(&mut self) {
        self.kill();
    }
}

// rule: E11 v2
#[test]
fn e11_c6_a_store_that_is_in_use() {
    let p = Place::new("c6-busy");
    let node = Node::new(&p);
    node.write("put milk 2");
    let said = p.refuses("node", "usb/monday");
    assert!(said.contains("in use") || said.contains("using"), "it doesn't say that the store is in use: {said}");
    node.answers("get milk", 5, |a| a == "value 2");
}

// rule: E7 v1, E8 v1
#[test]
fn e7_c6_the_folder_of_a_node() {
    let p = Place::new("c6");
    let mut node = Node::new(&p);
    node.write("put milk 2");
    node.kill();
    let rafts = ["raft", "raft.synced"].map(|f| std::fs::read(p.path("node").join(f)).ok());
    let out = p.run("node", &["backup", "usb/monday"]);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    let number = stdout.strip_prefix("ok ").and_then(|n| n.trim_end().parse::<u64>().ok());
    let last = number.unwrap_or_else(|| panic!("{stdout}{stderr}"));
    assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""));
    p.says("usb/monday", &["get", "milk"], "2\n");
    assert!(!p.exists("usb/monday/raft") && !p.exists("usb/monday/raft.synced"));
    // N5: the copy is a plain store, so no node starts on it.
    let mut c = p.command(&["usb/monday", "node", "0", &node.addr].map(OsStr::new));
    let mut child = c.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    assert_eq!(child.wait().unwrap().code(), Some(3), "a node started on the copy");
    p.says("usb/monday", &["put", "eggs", "12"], &format!("ok {}\n", last + 1));
    assert_eq!(rafts, ["raft", "raft.synced"].map(|f| std::fs::read(p.path("node").join(f)).ok()), "the node's own files");
    node.up();
    node.answers("get milk", 5, |a| a == "value 2");
    assert_eq!(node.ask("get eggs").as_deref(), Some("none"));
}

/// A stopped node with ten writes that it answered with `ok`: `k1 v1` to `k10 v10`.
fn stopped_after_ten(p: &Place) -> Node<'_> {
    let mut node = Node::new(p);
    for i in 1..=9 {
        node.answers(&format!("put k{i} v{i}"), 15, |a| a == format!("ok {i}"));
    }
    node.answers("put k10 v10", 15, |a| a == "ok 10");
    node.kill();
    node
}

const RAFTS: [&str; 2] = ["node/raft", "node/raft.synced"];

/// Whether this number is in the message, and not only as a part of a longer one.
fn has_number(said: &str, number: u64) -> bool {
    said.split(|c: char| !c.is_ascii_digit()).any(|n| n == number.to_string())
}

/// The log of the store loses all writes after the first `keep`. A power cut can do that, because a node
/// doesn't sync its store.
fn cut_store(p: &Place, keep: usize) {
    p.change("node/wal", |wal| {
        let mut end = 0;
        for _ in 0..keep {
            end += decode_frame(&wal[end..]).unwrap().1;
        }
        wal.truncate(end);
    });
}

// rule: E13 v1
#[test]
fn e13_c11_a_node_that_is_behind_its_own_log() {
    let p = Place::new("c11");
    let mut node = stopped_after_ten(&p);
    p.change("node/wal", Vec::clear);
    let said = p.refuses("node", "usb/monday");
    assert!(has_number(&said, 10) && has_number(&said, 0), "the numbers aren't in it: {said}");
    assert!(said.contains("start") && said.contains("scan"), "it doesn't say what to do: {said}");
    assert_eq!(p.names_in("usb"), [""; 0]);

    node.up();
    node.answers("get k10", 5, |a| a == "value v10");
    // Nobody writes, and all that it has in its log is in its store too.
    node.answers("status", 5, |a| a.split(' ').nth(2) == a.split(' ').nth(3));
    node.kill();
    let out = p.run("node", &["backup", "usb/monday"]);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    let number = stdout.strip_prefix("ok ").and_then(|n| n.trim_end().parse::<u64>().ok());
    assert!(out.status.code() == Some(0) && number.is_some_and(|n| n >= 10), "{stdout}{stderr}");
    for i in 1..=10 {
        p.says("usb/monday", &["get", &format!("k{i}")], &format!("v{i}\n"));
    }

    p.change("node/raft", |raft| {
        let middle = raft.len() / 2;
        raft[middle] ^= 0x55;
    });
    the_log_cannot_be_read(&p, "a damaged byte in the middle", "usb/tuesday");
    assert_eq!(p.names_in("usb"), ["monday"]);
}

fn the_log_cannot_be_read(p: &Place, what: &str, folder: &str) {
    let said = p.refuses("node", folder);
    assert!(said.contains("log") && said.contains("read"), "{what}: it doesn't say that the log can't be read: {said}");
    assert!(said.contains("scan"), "{what}: it doesn't name `scan`: {said}");
}

// rule: E13 v1
#[test]
fn e13_one_write_is_enough() {
    let p = Place::new("one-behind");
    let _node = stopped_after_ten(&p);
    // As it is, nothing is missing, and the other commands change nothing about that.
    p.says("node", &["count"], "10\n");
    p.backs_up("node", "usb/monday", 10);
    p.says("node", &["compact"], "ok 10\n");
    p.backs_up("node", "usb/after-compact", 10);
    assert_eq!(p.scan("usb/after-compact"), p.scan("usb/monday"));

    let p = Place::new("one-behind-2");
    let _node = stopped_after_ten(&p);
    cut_store(&p, 9);
    let said = p.refuses("node", "usb/monday");
    assert!(has_number(&said, 10) && has_number(&said, 9), "{said}");
    // It is still so after another command tidied up.
    assert_eq!(p.scan("node").lines().count(), 9);
    p.refuses("node", "usb/monday");
}

// rule: E13 v1, E11 v2
#[test]
fn e13_repair_comes_first() {
    let p = Place::new("repair-first");
    let _node = stopped_after_ten(&p);
    p.change("node/wal", damage_frame(7));
    let said = p.refuses("node", "usb/monday");
    assert!(said.contains("repair"), "{said}");
    p.says("node", &["repair"], "ok 6\n");
    let said = p.refuses("node", "usb/monday");
    assert!(has_number(&said, 10) && has_number(&said, 6), "{said}");
}

// rule: E13 v1
#[test]
fn e13_a_log_of_which_one_file_is_missing() {
    for (gone, behind) in [(0, false), (0, true), (1, false), (1, true)] {
        let p = Place::new("half-a-log");
        let _node = stopped_after_ten(&p);
        if behind {
            cut_store(&p, 4);
        }
        std::fs::remove_file(p.path(RAFTS[gone])).unwrap();
        the_log_cannot_be_read(&p, &format!("without {}", RAFTS[gone]), "usb/monday");
    }
}

/// One of the two files damaged in one place, in each way in turn. No damage may hide that the store is behind.
// rule: E13 v1
#[test]
fn e13_no_damage_hides_a_missing_write() {
    for behind in [false, true] {
        let p = Place::new("damaged-log");
        let _node = stopped_after_ten(&p);
        if behind {
            cut_store(&p, 9);
        }
        for file in RAFTS {
            let whole = std::fs::read(p.path(file)).unwrap();
            assert!(!whole.is_empty());
            // Every byte of the log, and every length of it. For the small file only those at its two ends and every
            // seventh, because it has nothing but the same kind of note again and again.
            let tried = (0..whole.len()).filter(|i| file == RAFTS[0] || i % 7 == 0 || *i < 16 || i + 17 > whole.len());
            for (i, cut) in tried.flat_map(|i| [(i, false), (i, true)]) {
                let mut bytes = whole.clone();
                if cut { bytes.truncate(i) } else { bytes[i] ^= 1 + (i % 255) as u8 }
                std::fs::write(p.path(file), &bytes).unwrap();
                let what = format!("behind {behind}, {file}, {} {i}", if cut { "cut to" } else { "byte" });
                let out = p.run("node", &["backup", "usb/monday"]);
                assert!(std::fs::read(p.path(file)).unwrap() == bytes, "{what}: backup changed the file");
                match out.status.code() {
                    Some(3) => {
                        assert!(out.stdout.is_empty() && p.names_in("usb").is_empty(), "{what}");
                        let said = text(&out.stderr);
                        assert!(file != RAFTS[0] || said.contains("read") && said.contains("scan"), "{what}: {said}");
                    }
                    // The log itself is damaged then. Whether a broken note next to a whole log counts is left open.
                    Some(0) if file == RAFTS[1] && !behind => {
                        assert_eq!(text(&out.stdout), "ok 10\n", "{what}");
                        assert_eq!(p.scan("usb/monday").lines().count(), 10, "{what}");
                        std::fs::remove_dir_all(p.path("usb/monday")).unwrap();
                    }
                    code => panic!("{what}: {code:?} {}{}", text(&out.stdout), text(&out.stderr)),
                }
            }
            std::fs::write(p.path(file), &whole).unwrap();
        }
    }
}

// rule: E11 v2
#[test]
fn e11_c12_a_copy_with_the_name_of_a_file() {
    let p = Place::ten_writes("c12");
    let names = ["snapshot", "wal", "wal.synced"];
    for name in names {
        p.backs_up("shop", &format!("usb/{name}"), 10);
        let next = format!("usb/after-{name}");
        p.backs_up("shop", &next, 10);
        assert_eq!(p.scan(&next), p.scan("shop"));
    }
    for name in names {
        assert_eq!(p.scan(&format!("usb/{name}")), p.scan("shop"));
        p.refuses("shop", &format!("usb/{name}/x"));
    }
    // So `usb` holds no store that could be copied either.
    let said = p.refuses("usb", "elsewhere");
    assert!(said.contains("store") && !said.contains("repair"), "{said}");
    // But one of the files is enough.
    std::fs::create_dir(p.path("one")).unwrap();
    for name in names {
        std::fs::write(p.path("one").join(name), "").unwrap();
        p.refuses("shop", "one/x");
        std::fs::remove_file(p.path("one").join(name)).unwrap();
    }
    p.backs_up("shop", "one/x", 10);
}

// rule: E11 v2, E8 v1
#[test]
fn e11_c5_a_nodes_store_that_the_other_commands_would_cut() {
    let p = Place::new("c5-node");
    let mut node = Node::new(&p);
    for i in 1..=10 {
        node.write(&format!("put k{i} v{i}"));
    }
    node.kill();
    p.change("node/wal", |wal| {
        let at = wal.windows(4).position(|w| w == b"k7v7").or_else(|| wal.windows(2).position(|w| w == b"v7"));
        wal[at.expect("write 7 is in the log")] ^= 0x55;
    });
    let said = p.refuses("node", "usb/monday");
    assert!(said.contains("repair"), "{said}");
    let out = p.run("node", &["repair"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stderr).contains("files were set aside with the number 1"), "{}", text(&out.stderr));
}

// ---------------------------------------------------------------------------------------------
// Errors, stops and others at the wrong moment
// ---------------------------------------------------------------------------------------------

/// Runs `backup` so that no file can grow beyond about 100 KB. The write that would do it fails.
fn on_a_full_disk(p: &Place, folder: &str) -> Output {
    let mut sh = Command::new("sh");
    sh.args(["-c", "trap '' XFSZ; ulimit -f 200; exec \"$0\" \"$@\"", env!("CARGO_BIN_EXE_minikv"), "shop", "backup", folder]);
    sh.current_dir(&p.0).output().unwrap()
}

// rule: E9 v1, E8 v1
#[test]
fn e9_c7_a_full_disk() {
    let p = Place::new("c7");
    let lines: String = (1..=1000).map(|i| format!("put key{i:04} {}\n", format!("{i:04}").repeat(250))).collect();
    assert_eq!(p.load("shop", &lines).status.code(), Some(0));
    let (scan, files) = (p.scan("shop"), tree(&p.path("shop")));
    let out = on_a_full_disk(&p, "usb/monday");
    assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(3), ""), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).trim().is_empty(), "no message");
    assert_eq!(p.names_in("usb"), [""; 0], "it left something behind");
    assert_eq!(tree(&p.path("shop")), files);
    assert_eq!(p.scan("shop"), scan);
    // What an earlier try left isn't its own, so it stays.
    std::fs::create_dir(p.path("usb/monday.unfinished")).unwrap();
    std::fs::write(p.path("usb/monday.unfinished/wal.synced"), "older").unwrap();
    let before = tree(&p.path("usb"));
    assert_eq!(on_a_full_disk(&p, "usb/monday").status.code(), Some(3));
    assert_eq!(tree(&p.path("usb")), before);

    p.backs_up("shop", "usb/monday", 1000);
    assert_eq!(p.scan("usb/monday"), scan);
    p.says("shop", &["put", "one", "more"], "ok 1001\n");
}

// rule: E9 v1, E10 v1
#[test]
fn e9_c8_killed_at_any_moment() {
    let p = Place::new("c8");
    let scan = large_store(&p);
    let start = Instant::now();
    p.backs_up("shop", "usb/whole", 40);
    let whole = start.elapsed();
    let (mut stopped, mut begun) = (0, 0);
    for n in 0..14u32 {
        let folder = format!("usb/day{n}");
        let backup = ["shop", "backup", &folder].map(OsStr::new);
        let mut child = p.command(&backup).spawn().unwrap();
        // Four at any time, and the others from the moment on at which the copy has its first file.
        if n < 4 {
            std::thread::sleep(whole * n / 4);
        } else {
            let work = p.path(format!("{folder}.unfinished"));
            wait_until("the copy to begin", || has_begun(&work) || p.exists(&folder) || child.try_wait().unwrap().is_some());
            std::thread::sleep(whole * (n - 4) / 20);
        }
        let _ = child.kill();
        child.wait().unwrap();
        if p.exists(&folder) {
            assert!(p.scan(&folder) == scan, "kill {n}: {folder} isn't the whole copy");
            p.says(&folder, &["put", "a", "1"], "ok 41\n");
        } else {
            stopped += 1;
            let prefix = format!("day{n}.unfinished");
            let left: Vec<_> = p.names_in("usb").into_iter().filter(|f| text(f.as_bytes()).starts_with(&prefix)).collect();
            let before = left.iter().map(|f| tree(&p.path("usb").join(f))).collect::<Vec<_>>();
            p.backs_up("shop", &folder, 40);
            assert!(p.scan(&folder) == scan, "kill {n}: the next backup isn't the whole copy");
            assert_eq!(before.len(), left.len());
            for (name, before) in left.iter().zip(&before) {
                assert!(tree(&p.path("usb").join(name)) == *before, "kill {n}: the next backup changed {name:?}");
            }
            for name in left {
                begun += u32::from(has_begun(&p.path("usb").join(&name)));
                half_copy_is_refused(&p, name.to_str().unwrap(), &scan);
                std::fs::remove_dir_all(p.path("usb").join(&name)).unwrap();
            }
        }
        std::fs::remove_dir_all(p.path(&folder)).unwrap();
    }
    assert!(stopped > 0 && begun > 0, "no kill came in time: {stopped} stopped, {begun} with files");
    assert!(p.scan("shop") == scan);
    p.says("shop", &["put", "a", "1"], "ok 41\n");
}

/// The folder that a stopped `backup` left is refused, or it has everything. Only one without a file of the copy
/// is a folder without a store.
fn half_copy_is_refused(p: &Place, name: &str, scan: &str) {
    let folder = format!("usb/{name}");
    let begun = has_begun(&p.path(&folder));
    let out = p.run(&folder, &["scan"]);
    match out.status.code() {
        Some(3) => assert!(out.stdout.is_empty()),
        Some(0) if begun => assert!(text(&out.stdout) == scan, "{name} is a half copy, and `scan` takes it"),
        code => assert_eq!((code, out.stdout.len()), (Some(0), 0)),
    }
}

// rule: E9 v1
#[test]
fn e9_c10_nobody_else_gets_in() {
    let p = Place::new("c10");
    let scan = large_store(&p);
    // The first two names are taken, so it works under the third. Only the end is added to the name.
    std::fs::create_dir(p.path("usb/mon.day.unfinished")).unwrap();
    std::fs::write(p.path("usb/mon.day.unfinished-2"), "").unwrap();
    let work = "usb/mon.day.unfinished-3";
    let commands: [&[&str]; 5] = [&["put", "a", "1"], &["scan"], &["repair"], &["compact"], &["count"]];
    let mut met = 0;
    for _ in 0..6 {
        let backup = ["shop", "backup", "usb/mon.day"].map(OsStr::new);
        let mut child = p.command(&backup).spawn().unwrap();
        wait_until("the copy to begin", || has_begun(&p.path(work)) || p.exists("usb/mon.day") || child.try_wait().unwrap().is_some());
        // `put` most of the time, because it would do the most harm.
        for command in commands.iter().flat_map(|c| [commands[0], *c]).cycle() {
            if p.exists("usb/mon.day") || child.try_wait().unwrap().is_some() {
                break;
            }
            let out = p.run(work, command);
            // Later than that, the folder has its real name, and the command may have made a new one.
            if !p.exists("usb/mon.day") && child.try_wait().unwrap().is_none() {
                met += 1;
                assert_eq!(out.status.code(), Some(3), "{command:?} got in: {}", text(&out.stdout));
            }
        }
        let out = child.wait_with_output().unwrap();
        assert_eq!(text(&out.stdout), "ok 40\n", "{}", text(&out.stderr));
        assert!(p.scan("usb/mon.day") == scan, "the copy isn't what the store has");
        std::fs::remove_dir_all(p.path("usb/mon.day")).unwrap();
        let _ = std::fs::remove_dir_all(p.path(work));
    }
    assert!(met > 0, "no command came in time");
}

// rule: E10 v1, E9 v1
#[test]
fn e10_somebody_takes_the_name_while_it_runs() {
    let p = Place::new("taken-late");
    large_store(&p);
    type Take = fn(&Place) -> io::Result<()>;
    // Each gets the name in one step, and only if nothing has it.
    let ways: [Take; 3] = [
        |p| std::fs::hard_link(p.path("file"), p.path("usb/monday")),
        |p| symlink("not-there", p.path("usb/monday")),
        |p| std::fs::rename(p.path("folder"), p.path("usb/monday")),
    ];
    std::fs::write(p.path("file"), "mine").unwrap();
    for take in ways {
        let mut met = false;
        for _ in 0..10 {
            let _ = std::fs::create_dir(p.path("folder"));
            std::fs::write(p.path("folder/notes.txt"), "mine").unwrap();
            let backup = ["shop", "backup", "usb/monday"].map(OsStr::new);
            let mut child = p.command(&backup).spawn().unwrap();
            wait_until("the copy to begin", || !p.names_in("usb").is_empty() || child.try_wait().unwrap().is_some());
            met = take(&p).is_ok();
            let before = met.then(|| tree(&p.path("usb")).into_iter().filter(|(f, _)| f.starts_with(p.path("usb/monday"))).collect());
            let out = child.wait_with_output().unwrap();
            if let Some(before) = before {
                assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(3), ""), "{}", text(&out.stderr));
                assert!(!text(&out.stderr).trim().is_empty(), "no message");
                assert_eq!(tree(&p.path("usb")), before, "what took the name has to stay, and nothing else");
            }
            let monday = p.path("usb/monday");
            let _ = std::fs::remove_file(&monday).or_else(|_| std::fs::remove_dir_all(&monday));
            if met {
                break;
            }
        }
        assert!(met, "the name was never free while it ran");
    }
}

// ---------------------------------------------------------------------------------------------
// A disk that loses power, and one that lies
// ---------------------------------------------------------------------------------------------

#[derive(Clone)]
enum Change {
    Append(Vec<u8>),
    Truncate(usize),
}

#[derive(Clone, Default)]
struct Content {
    durable: Vec<u8>,
    pending: Vec<Change>,
    /// A sync failed. Later ones say Ok, and what was pending is still not durable.
    lying: bool,
}

fn apply(bytes: &mut Vec<u8>, change: &Change) {
    match change {
        Change::Append(more) => bytes.extend(more),
        Change::Truncate(len) => bytes.truncate(*len),
    }
}

impl Content {
    fn now(&self) -> Vec<u8> {
        let mut bytes = self.durable.clone();
        self.pending.iter().for_each(|c| apply(&mut bytes, c));
        bytes
    }
}

type Names = BTreeMap<String, usize>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    /// This call and all later ones fail, until the power is back.
    Power,
    /// Only this call fails.
    Once,
}

/// A disk that says that everything went well, and then gives back something else.
#[derive(Clone)]
enum Lie {
    Unreadable,
    Gone,
    Other(Vec<u8>),
}

#[derive(Clone, Default)]
struct Inner {
    contents: Vec<Content>,
    names: Names,
    /// The names as they were after each change that isn't durable yet. The first is the durable state.
    history: Vec<Names>,
    calls: usize,
    fault: Option<(usize, Fault)>,
    off: bool,
    /// What a read gives back in place of a file with just these bytes.
    lies: Vec<(Vec<u8>, Lie)>,
}

impl Inner {
    fn call(&mut self) -> io::Result<()> {
        let this = self.calls;
        self.calls += 1;
        match self.fault {
            _ if self.off => Err(io::Error::other("no power")),
            Some((at, fault)) if at == this => {
                self.off = fault == Fault::Power;
                Err(io::Error::other("this call fails"))
            }
            _ => Ok(()),
        }
    }
    fn id(&self, name: &str) -> io::Result<usize> {
        self.names.get(name).copied().ok_or_else(|| io::ErrorKind::NotFound.into())
    }
    fn renamed(&mut self, change: impl FnOnce(&mut Names)) {
        change(&mut self.names);
        self.history.push(self.names.clone());
    }
}

/// A handle: clones share the disk. `fork` makes another one.
#[derive(Clone)]
struct Sim(Rc<RefCell<Inner>>);

impl Sim {
    fn new() -> Self {
        Self::with(&Files::new())
    }
    /// A disk on which these files are durable.
    fn with(files: &Files) -> Self {
        let names: Names = files.keys().enumerate().map(|(id, name)| (name.clone(), id)).collect();
        let contents = files.values().map(|b| Content { durable: b.clone(), ..Content::default() }).collect();
        Sim(Rc::new(RefCell::new(Inner { contents, history: vec![names.clone()], names, ..Inner::default() })))
    }
    fn inner(&self) -> RefMut<'_, Inner> {
        self.0.borrow_mut()
    }
    fn fork(&self) -> Self {
        Sim(Rc::new(RefCell::new(self.inner().clone())))
    }
    fn files(&self) -> Files {
        let d = self.inner();
        d.names.iter().map(|(name, id)| (name.clone(), d.contents[*id].now())).collect()
    }
    fn calls(&self) -> usize {
        self.inner().calls
    }
    /// The call after `n` more fails.
    fn fail_after(&self, n: usize, fault: Fault) {
        let mut d = self.inner();
        d.fault = Some((d.calls + n, fault));
    }
    /// Only the process ended. The files are as it left them, durable or not.
    fn restart(self) -> Self {
        {
            let mut d = self.inner();
            d.fault = None;
            d.off = false;
        }
        self
    }
    /// The power goes and comes back. With no chance given, everything that wasn't synced is gone.
    /// Otherwise a part of it stays, and the last append may be torn.
    fn power_cut(self, mut chance: Option<Chance>) -> Self {
        {
            let mut d = self.inner();
            for content in &mut d.contents {
                let pending = std::mem::take(&mut content.pending);
                content.lying = false;
                let Some(chance) = &mut chance else { continue };
                let kept = chance.below(pending.len() + 1);
                pending[..kept].iter().for_each(|c| apply(&mut content.durable, c));
                if let Some(Change::Append(bytes)) = pending.get(kept) {
                    let cut = chance.below(bytes.len() + 1);
                    content.durable.extend(&bytes[..cut]);
                    if chance.below(2) == 0 {
                        content.durable.resize(content.durable.len() + bytes.len() - cut, 0);
                    }
                }
            }
            let kept = chance.map_or(0, |mut c| c.below(d.history.len()));
            let names = d.history[kept].clone();
            d.history = vec![names.clone()];
            d.names = names;
        }
        self.restart()
    }
}

impl Disk for Sim {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut d = self.inner();
        d.call()?;
        let Some(bytes) = d.names.get(name).map(|id| d.contents[*id].now()) else { return Ok(None) };
        match d.lies.iter().find(|(real, _)| *real == bytes) {
            Some((_, Lie::Unreadable)) => Err(io::Error::other("a bad sector")),
            Some((_, Lie::Gone)) => Ok(None),
            Some((_, Lie::Other(other))) => Ok(Some(other.clone())),
            None => Ok(Some(bytes)),
        }
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut d = self.inner();
        let result = d.call();
        // A failed append may have written a part, or made only the file.
        let written = if result.is_ok() { data } else { &data[..data.len() / 2] };
        let id = match d.names.get(name) {
            Some(id) => *id,
            None => {
                d.contents.push(Content::default());
                let id = d.contents.len() - 1;
                d.renamed(|names| {
                    names.insert(name.into(), id);
                });
                id
            }
        };
        d.contents[id].pending.push(Change::Append(written.to_vec()));
        result
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        let mut d = self.inner();
        let id = d.id(name)?;
        d.call()?;
        if len as usize > d.contents[id].now().len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        d.contents[id].pending.push(Change::Truncate(len as usize));
        Ok(())
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.inner();
        let id = d.id(name)?;
        if let Err(e) = d.call() {
            d.contents[id].lying = true;
            return Err(e);
        }
        if !d.contents[id].lying {
            d.contents[id].durable = d.contents[id].now();
            d.contents[id].pending.clear();
        }
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let mut d = self.inner();
        let id = d.id(from)?;
        d.call()?;
        d.renamed(|names| {
            names.remove(from);
            names.insert(to.into(), id);
        });
        Ok(())
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.inner();
        d.call()?;
        d.renamed(|names| {
            names.remove(name);
        });
        Ok(())
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        let mut d = self.inner();
        d.call()?;
        d.history = vec![d.names.clone()];
        Ok(())
    }
}

/// Numbers that look random and are the same in each run.
#[derive(Clone, Copy)]
struct Chance(u64);

impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

// ---------------------------------------------------------------------------------------------
// Stores on that disk
// ---------------------------------------------------------------------------------------------

/// A pair, with the moment at which it ends.
type Pair = (Vec<u8>, Vec<u8>, Option<u64>);

const NOON: u64 = 1_800_000_000_000;

/// A clock that a test moves.
#[derive(Clone)]
struct Clock(Arc<AtomicU64>);

impl Clock {
    fn at(now: u64) -> Self {
        Clock(Arc::new(AtomicU64::new(now)))
    }
    fn set(&self, now: u64) {
        self.0.store(now, Ordering::Relaxed);
    }
    fn open(&self, disk: &Sim) -> Result<Store<Sim>, Error> {
        let clock = self.clone();
        Store::open_with_clock(disk.clone(), Box::new(move || clock.0.load(Ordering::Relaxed)))
    }
}

/// What the store on this disk has: every pair with its end, and the number of the last write. The end is found by
/// asking at noon and at the moments around the ends that the tests use.
fn content(disk: &Sim) -> Result<(Vec<Pair>, u64), Error> {
    let clock = Clock::at(NOON);
    let s = clock.open(&disk.fork())?;
    let all = s.scan(b"", None);
    let pairs = all.into_iter().map(|(key, value)| {
        let ends = ENDS.into_iter().find(|ends| {
            clock.set(ends - 1);
            let before = s.get(&key).is_some();
            clock.set(*ends);
            before && s.get(&key).is_none()
        });
        clock.set(NOON);
        (key, value, ends)
    });
    let pairs: Vec<Pair> = pairs.collect();
    Ok((pairs, s.last_seq()))
}

/// The moments at which keys end here. All are after noon.
const ENDS: [u64; 3] = [NOON + 1, NOON + 1_800_000, NOON + 900_000_000_000];

fn put(key: &[u8], value: &[u8]) -> Op {
    Op::Put { key: key.to_vec(), value: value.to_vec() }
}
fn until(key: &[u8], value: &[u8], ends: u64) -> Op {
    Op::PutUntil { key: key.to_vec(), value: value.to_vec(), ends }
}
fn delete(key: &[u8]) -> Op {
    Op::Delete { key: key.to_vec() }
}

/// A store to copy: its writes, the number after which it was compacted, and whether each write was synced.
struct Shop {
    what: &'static str,
    writes: Vec<Vec<Op>>,
    compacted: usize,
    sync: bool,
}

impl Shop {
    fn open(&self) -> (Sim, Store<Sim>) {
        let disk = Sim::new();
        let mut s = Clock::at(NOON).open(&disk).unwrap();
        for (n, ops) in self.writes.iter().enumerate() {
            assert_eq!(s.write(ops.clone()).unwrap(), n as u64 + 1);
            if self.sync {
                s.sync().unwrap();
            }
            if n + 1 == self.compacted {
                s.compact().unwrap();
            }
        }
        (disk, s)
    }
    /// What the copy has to have, from the words of the contract.
    fn content(&self) -> (Vec<Pair>, u64) {
        let mut map: BTreeMap<Vec<u8>, (Vec<u8>, Option<u64>)> = BTreeMap::new();
        for op in self.writes.iter().flatten().cloned() {
            match op {
                Op::Put { key, value } => drop(map.insert(key, (value, None))),
                Op::PutUntil { key, value, ends } => drop(map.insert(key, (value, Some(ends)))),
                Op::Delete { key } => drop(map.remove(&key)),
            }
        }
        map.retain(|_, (_, ends)| ends.is_none_or(|e| NOON < e));
        (map.into_iter().map(|(key, (value, ends))| (key, value, ends)).collect(), self.writes.len() as u64)
    }
}

fn ten() -> Vec<Vec<Op>> {
    (1..=10).map(|i| vec![put(format!("k{i}").as_bytes(), format!("v{i}").as_bytes())]).collect()
}

fn shops() -> Vec<Shop> {
    let mixed = vec![
        vec![put(b"a", b"one"), put(b"b", b"two"), put(b"c", b"")],
        vec![until(b"a", b"three", ENDS[1])],
        vec![delete(b"b")],
        vec![until(b"gone", b"ended-long-ago", NOON - 5)],
        vec![until(b"exactly", b"ends-right-now", NOON)],
        vec![until(b"soon", b"x", ENDS[0]), until(b"late", b"y", ENDS[2])],
        vec![put(b"d", b"old")],
        vec![until(b"d", b"newer", NOON - 1)],
        vec![until(b"e", b"had-an-end", ENDS[0])],
        vec![put(b"e", b"no end")],
    ];
    let nothing_left = vec![vec![put(b"a", b"1")], vec![until(b"b", b"2", NOON - 1)], vec![delete(b"a")]];
    let shop = |what, writes, compacted, sync| Shop { what, writes, compacted, sync };
    vec![
        shop("ten writes", ten(), 0, true),
        shop("ten writes, not synced", ten(), 0, false),
        shop("ten writes, compacted after five", ten(), 5, true),
        shop("ten writes, all compacted", ten(), 10, true),
        shop("mixed", mixed.clone(), 0, true),
        shop("mixed, compacted after six, not synced", mixed, 6, false),
        shop("all keys are gone", nothing_left.clone(), 0, true),
        shop("all keys are gone, compacted", nothing_left, 3, true),
        shop("no writes", vec![], 0, true),
    ]
}

/// The copy of this store on a disk that works.
fn copy_of(s: &Store<Sim>) -> (Sim, u64) {
    let mut other = Sim::new();
    let last = s.backup(&mut other).unwrap();
    (other, last)
}

// rule: S22 v1
#[test]
fn s22_the_copy_is_the_same_store() {
    for shop in shops() {
        let what = shop.what;
        let (disk, mut s) = shop.open();
        let before = disk.files();
        let (other, last) = copy_of(&s);
        assert_eq!(last, shop.writes.len() as u64, "{what}");
        assert_eq!(content(&other).unwrap(), shop.content(), "{what}");
        assert_eq!(disk.files(), before, "{what}: the first store has changed");

        // Each goes on from there, and neither sees what the other one does.
        let mut copy = Clock::at(NOON).open(&other).unwrap();
        assert_eq!(copy.put(b"only", b"in the copy").unwrap(), last + 1, "{what}");
        assert_eq!(s.get(b"only"), None, "{what}");
        assert_eq!(s.put(b"other", b"in the first").unwrap(), last + 1, "{what}");
        assert_eq!(copy.get(b"other"), None, "{what}");
        copy.compact().unwrap();
        s.compact().unwrap();
        // And a second copy has what is new.
        let (second, last) = copy_of(&s);
        assert_eq!(last, shop.writes.len() as u64 + 1, "{what}");
        assert_eq!(content(&second).unwrap(), content(&disk).unwrap(), "{what}");
    }
}

// rule: S22 v1
#[test]
fn s22_the_files_of_the_copy() {
    for shop in shops() {
        let (other, _) = copy_of(&shop.open().1);
        let files = other.files();
        assert_eq!(files.keys().collect::<Vec<_>>(), ["snapshot", "wal", "wal.synced"], "{}", shop.what);
        assert!(files["wal"].is_empty(), "{}", shop.what);
        for word in ["one", "two", "ended-long-ago", "ends-right-now", "gone", "exactly", "old", "newer", "had-an-end"] {
            for (name, bytes) in &files {
                assert!(!holds(bytes, word), "{}: {name} holds {word}", shop.what);
            }
        }
        assert!(Store::is_fine(&other).unwrap(), "{}", shop.what);
    }
}

// rule: S22 v1
#[test]
fn s22_any_bytes_and_large_ones() {
    let mut s = Clock::at(NOON).open(&Sim::new()).unwrap();
    let every: Vec<u8> = (0..=255).collect();
    let large: Vec<u8> = (0..1_000_000u32).map(|i| (i * 7 / 3) as u8).collect();
    s.write(vec![put(&every, &every), put(&vec![0; MAX_KEY], b"\n\t\0"), put(b"\xff", b"")]).unwrap();
    s.write(vec![until(b"large", &large, ENDS[1])]).unwrap();
    s.write(vec![put(b"large too", &large)]).unwrap();
    // A batch of many, in one write.
    s.write((0..5000u32).map(|i| put(&i.to_be_bytes(), &i.to_le_bytes())).collect()).unwrap();
    let (other, last) = copy_of(&s);
    let copy = Clock::at(NOON).open(&other).unwrap();
    assert_eq!((last, copy.last_seq()), (4, 4));
    assert!(copy.scan(b"", None) == s.scan(b"", None));
    assert_eq!(Clock::at(ENDS[1]).open(&other).unwrap().get(b"large"), None);
}

// rule: S22 v1
#[test]
fn s22_c2_a_key_ends_at_the_same_moment() {
    let clock = Clock::at(NOON);
    let mut s = clock.open(&Sim::new()).unwrap();
    s.put_ttl(b"session", b"anna", 1800).unwrap();
    clock.set(NOON + 10 * 60_000);
    let (other, _) = copy_of(&s);
    let copy = clock.open(&other).unwrap();
    for (now, there) in [(NOON + 29 * 60_000, true), (NOON + 30 * 60_000 - 1, true), (NOON + 30 * 60_000, false)] {
        clock.set(now);
        assert_eq!(copy.get(b"session").is_some(), there, "at {now}");
        assert_eq!(clock.open(&other).unwrap().get(b"session").is_some(), there, "opened at {now}");
    }
}

// rule: S22 v1, S26 v1
#[test]
fn s22_a_key_may_end_while_the_copy_is_made() {
    for reads in 0..40 {
        // The clock shows a moment before the end for so many reads, and then the end itself.
        let (count, limit) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(u64::MAX)));
        let clock = {
            let (count, limit) = (count.clone(), limit.clone());
            move || if count.fetch_add(1, Ordering::Relaxed) < limit.load(Ordering::Relaxed) { NOON } else { ENDS[0] }
        };
        let mut s = Store::open_with_clock(Sim::new(), Box::new(clock)).unwrap();
        for i in 0..8 {
            s.write(vec![until(&[b'a' + i], b"x", ENDS[0]), put(&[b'A' + i], b"y")]).unwrap();
        }
        count.store(0, Ordering::Relaxed);
        limit.store(reads, Ordering::Relaxed);
        let mut other = Sim::new();
        assert_eq!(s.backup(&mut other).unwrap(), 8, "the keys end after {reads} looks at the clock");
        // At the moment of the call either all of them had ended or none.
        let (pairs, last) = content(&other).unwrap();
        assert!(last == 8 && (pairs.len() == 8 || pairs.len() == 16), "after {reads} looks: {} pairs", pairs.len());
        assert!(reads > 0 || pairs.len() == 8);
    }
}

// rule: S24 v1
#[test]
fn s24_c3_only_where_no_store_is() {
    let (_, s) = shops()[0].open();
    let (there, _) = shops()[4].open();
    let copy = copy_of(&s).0;
    let mut disks = vec![there, copy];
    for name in ["wal", "wal.synced", "snapshot", "store.tmp"] {
        for bytes in [&b"something"[..], b""] {
            disks.push(Sim::with(&Files::from([(name.into(), bytes.to_vec())])));
        }
    }
    for mut disk in disks {
        let before = disk.files();
        let result = s.backup(&mut disk);
        assert!(matches!(result, Err(Error::Invalid(_))), "{:?}: {result:?}", before.keys());
        assert_eq!(disk.files(), before);
    }
    // Other files are no store, and stay.
    let mut disk = Sim::with(&Files::from([("lock".into(), vec![]), ("notes.txt".into(), b"mine".to_vec())]));
    assert_eq!(s.backup(&mut disk).unwrap(), 10);
    assert_eq!((disk.files()["lock"].len(), disk.files()["notes.txt"].as_slice()), (0, &b"mine"[..]));
}

/// S23: refused, or the whole copy. Only a disk without any file opens as an empty store.
fn no_half_copy(disk: &Sim, want: &(Vec<Pair>, u64), what: &str) {
    let files = disk.files();
    match content(disk) {
        Err(Error::Corrupt(_)) => {}
        Err(e) => panic!("S23: {what}: {e}"),
        Ok(got) if got == *want => {}
        Ok(got) => assert!(got == (vec![], 0) && files.is_empty(), "S23: {what}: {got:?} from the files {:?}", files.keys()),
    }
}

/// Stops `backup` at each call that it makes to the other disk, and hands over what is left.
fn each_stop(shop: &Shop, mut check: impl FnMut(&mut Store<Sim>, Sim, Result<u64, Error>, &str)) {
    let calls = copy_of(&shop.open().1).0.calls();
    assert!(calls > 0);
    for fault in [Fault::Power, Fault::Once] {
        for at in 0..calls {
            let (_, mut s) = shop.open();
            let mut other = Sim::new();
            other.fail_after(at, fault);
            let result = s.backup(&mut other);
            check(&mut s, other, result, &format!("{}, {fault:?} at call {at} of {calls}", shop.what));
        }
    }
}

// rule: S23 v1
#[test]
fn s23_c8_stopped_at_any_moment() {
    for shop in shops() {
        let want = shop.content();
        each_stop(&shop, |_, other, result, what| {
            if let Ok(last) = result {
                // It may get over a failure, but then it is all there and safe.
                assert_eq!(last, want.1, "{what}");
                assert_eq!(content(&other.fork().power_cut(None)).unwrap(), want, "{what}");
            }
            no_half_copy(&other.fork().restart(), &want, &format!("{what}, only the program stopped"));
            no_half_copy(&other.fork().power_cut(None), &want, &format!("{what}, all lost"));
            for chance in 0..25 {
                no_half_copy(&other.fork().power_cut(Some(Chance(chance))), &want, &format!("{what}, chance {chance}"));
            }
        });
    }
}

// rule: S7 v2
#[test]
fn s7_c8_the_other_disk_fails_and_the_store_goes_on() {
    for shop in shops() {
        let last = shop.writes.len() as u64;
        each_stop(&shop, |s, other, result, what| {
            assert!(result.is_err() || !other.inner().off, "{what}: a number without power");
            assert_eq!(s.put(b"next", b"1").unwrap(), last + 1, "{what}");
            s.sync().unwrap();
            assert_eq!(s.delete(b"next").unwrap(), last + 2, "{what}");
            s.compact().unwrap();
            assert_eq!(copy_of(s).1, last + 2, "{what}");
        });
    }
}

// rule: S23 v1
#[test]
fn s23_c8_the_power_goes_right_after_it_returned() {
    for shop in shops() {
        let (other, _) = copy_of(&shop.open().1);
        assert_eq!(content(&other.clone().power_cut(None)).unwrap(), shop.content(), "{}", shop.what);
        for chance in 0..50 {
            let (other, _) = copy_of(&shop.open().1);
            let disk = other.power_cut(Some(Chance(chance)));
            assert_eq!(content(&disk).unwrap(), shop.content(), "{}, chance {chance}", shop.what);
        }
    }
}

// rule: S7 v2
#[test]
fn s7_a_store_whose_own_disk_failed_makes_no_copy() {
    let (disk, mut s) = shops()[0].open();
    disk.fail_after(0, Fault::Once);
    assert!(matches!(s.put(b"a", b"1"), Err(Error::Io(_))));
    let mut other = Sim::new();
    assert!(matches!(s.backup(&mut other), Err(Error::Poisoned)));
    assert_eq!(other.files(), Files::new());
    drop(s);
    // Opened again, it can be copied.
    let s = Clock::at(NOON).open(&disk).unwrap();
    assert_eq!(copy_of(&s).1, s.last_seq());
}

/// `backup` onto a disk that keeps this file well and gives back something else.
fn onto_a_liar(s: &Store<Sim>, lies: Vec<(Vec<u8>, Lie)>) -> (Sim, Result<u64, Error>) {
    let mut other = Sim::new();
    other.inner().lies = lies;
    let result = s.backup(&mut other);
    (other, result)
}

// rule: S26 v1
#[test]
fn s26_c9_a_file_that_comes_back_damaged_or_not_at_all() {
    for shop in shops() {
        let (_, mut s) = shop.open();
        let good = copy_of(&s).0.files();
        let mut tried = 0;
        for (name, bytes) in good.into_iter().filter(|(_, bytes)| !bytes.is_empty()) {
            let mut lies = vec![("gone".to_string(), Lie::Gone), ("empty".into(), Lie::Other(vec![]))];
            lies.push(("the last byte missing".into(), Lie::Other(bytes[..bytes.len() - 1].to_vec())));
            for i in 0..bytes.len() {
                let mut other = bytes.clone();
                other[i] ^= 1 + (i % 255) as u8;
                lies.push((format!("byte {i} changed"), Lie::Other(other)));
            }
            for (how, lie) in lies {
                tried += 1;
                let (other, result) = onto_a_liar(&s, vec![(bytes.clone(), lie)]);
                assert!(matches!(result, Err(Error::Corrupt(_))), "{}: {name}, {how}: {result:?}", shop.what);
                assert!(!other.files().is_empty(), "the files stay");
            }
            let (_, result) = onto_a_liar(&s, vec![(bytes, Lie::Unreadable)]);
            assert!(matches!(result, Err(Error::Io(_))), "{}: {name} can't be read: {result:?}", shop.what);
        }
        assert!(tried > 0);
        assert_eq!(s.put(b"next", b"1").unwrap(), shop.writes.len() as u64 + 1, "S7: a liar is not the store's own disk");
    }
}

// rule: S26 v1
#[test]
fn s26_c9_a_whole_store_with_something_else_in_it() {
    let writes = |change: &dyn Fn(&mut Vec<Op>)| {
        let mut all = vec![put(b"a", b"1"), put(b"b", b"2"), until(b"c", b"3", ENDS[1]), put(b"d", b"4")];
        change(&mut all);
        all.into_iter().map(|op| vec![op]).collect::<Vec<_>>()
    };
    let store = |writes: Vec<Vec<Op>>| Shop { what: "", writes, compacted: 0, sync: true }.open().1;
    let s = store(writes(&|_| {}));
    let good = copy_of(&s).0.files();
    type Change = fn(&mut Vec<Op>);
    let others: [(&str, Change); 10] = [
        ("one other value", |w| w[1] = put(b"b", b"3")),
        ("a longer value", |w| w[1] = put(b"b", b"22")),
        ("another key", |w| w[1] = put(b"bb", b"2")),
        ("the first key missing", |w| w[0] = delete(b"a")),
        ("the last key missing", |w| w[3] = delete(b"a")),
        ("one key too many", |w| w.push(put(b"e", b"5"))),
        ("a write more, with the same pairs", |w| w.push(put(b"d", b"4"))),
        ("a key that ends at another moment", |w| w[2] = until(b"c", b"3", ENDS[1] + 1)),
        ("a key that doesn't end", |w| w[2] = put(b"c", b"3")),
        ("a key that ends too", |w| w[0] = until(b"a", b"1", ENDS[2])),
    ];
    for (what, change) in others {
        let other = copy_of(&store(writes(&change))).0.files();
        assert!(content(&Sim::with(&other)).is_ok());
        let lies = good.iter().filter(|(_, b)| !b.is_empty()).map(|(n, b)| (b.clone(), Lie::Other(other[n].clone()))).collect();
        let (_, result) = onto_a_liar(&s, lies);
        assert!(matches!(result, Err(Error::Corrupt(_))), "{what}: {result:?}");
    }
}

/// Added after the review: the person decided that this is damage.
// rule: S26 v1
#[test]
fn s26_stray_bytes_behind_the_empty_log() {
    for shop in shops() {
        let (_, s) = shop.open();
        assert!(copy_of(&s).0.files()["wal"].is_empty());
        // The log of another store holds a whole write, so those bytes have a right checksum.
        let whole = shops()[0].open().0.files()["wal"].clone();
        for stray in [vec![0], vec![7; 5], b"stray bytes".repeat(20), whole] {
            let (_, result) = onto_a_liar(&s, vec![(vec![], Lie::Other(stray.clone()))]);
            assert!(matches!(result, Err(Error::Corrupt(_))), "{}, {} bytes: {result:?}", shop.what, stray.len());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Fine or not
// ---------------------------------------------------------------------------------------------

/// The disk of a store in a state that can come up, with a name for it.
fn states() -> Vec<(String, Files)> {
    let mut all = vec![];
    for shop in shops() {
        let (disk, _) = shop.open();
        all.push((shop.what.to_string(), disk.files()));
        // Stopped at each moment of a compaction.
        let calls = {
            let (disk, mut s) = shop.open();
            let start = disk.calls();
            s.compact().unwrap();
            disk.calls() - start
        };
        for at in 0..calls {
            let (disk, mut s) = shop.open();
            disk.fail_after(at, Fault::Power);
            assert!(s.compact().is_err());
            all.push((format!("{}, compaction cut at {at}", shop.what), disk.fork().power_cut(None).files()));
            all.push((format!("{}, compaction stopped at {at}", shop.what), disk.restart().files()));
        }
    }
    // Without any of its files there is no store. That has a test of its own.
    all.retain(|(_, files)| ["wal", "wal.synced", "snapshot"].iter().any(|n| files.contains_key(*n)));
    all
}

/// Whether `is_fine` says what `repair` would do, and leaves the files alone.
fn agrees_with_repair(what: &str, files: &Files, fine: &Cell<u32>) {
    let disk = Sim::with(files);
    let said = Store::is_fine(&disk).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(disk.files(), *files, "{what}: is_fine changed a file");
    let (_, set_aside) = Store::repair(disk).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(said, set_aside.is_none(), "{what}: repair gives {set_aside:?}");
    fine.set(fine.get() + u32::from(said));
}

// rule: S25 v2
#[test]
fn s25_fine_is_what_repair_would_leave_alone() {
    let fine = Cell::new(0);
    for (what, files) in states() {
        agrees_with_repair(&what, &files, &fine);
        for name in ["wal", "wal.synced", "snapshot"] {
            let Some(bytes) = files.get(name) else { continue };
            let with = |how: String, new: Vec<u8>| {
                let mut files = files.clone();
                files.insert(name.into(), new);
                agrees_with_repair(&format!("{what}; {how} of {name}"), &files, &fine);
            };
            for i in 0..bytes.len() {
                let mut new = bytes.clone();
                new[i] ^= 1 + (i % 255) as u8;
                with(format!("byte {i} changed"), new);
                with(format!("only the first {i} bytes"), bytes[..i].to_vec());
            }
            with("5 more bytes at the end".into(), [&bytes[..], &[7; 5]].concat());
        }
    }
    assert!(fine.get() > 0);
}

// rule: S25 v2
#[test]
fn s25_the_example_and_a_file_that_cannot_be_read() {
    let (disk, _) = shops()[0].open();
    assert!(Store::is_fine(&disk).unwrap());
    let mut files = disk.files();
    damage_frame(7)(files.get_mut("wal").unwrap());
    let damaged = Sim::with(&files);
    assert!(!Store::is_fine(&damaged).unwrap());
    drop(Store::repair(damaged.clone()).unwrap());
    assert!(Store::is_fine(&damaged).unwrap());

    for (name, bytes) in disk.files().into_iter().filter(|(_, b)| !b.is_empty()) {
        let sick = disk.fork();
        sick.inner().lies = vec![(bytes, Lie::Unreadable)];
        let said = Store::is_fine(&sick);
        assert!(matches!(said, Err(Error::Io(_))), "{name}: {said:?}");
    }
}

/// Added after the review: the person decided that nothing is fine where there is no store.
// rule: S25 v2, E11 v2
#[test]
fn s25_without_a_store_nothing_is_fine() {
    // S21 says which files make a store.
    for name in ["", "lock", "notes.txt", "raft", "store.tmp", "wal.damaged-1"] {
        let files: Files = if name.is_empty() { Files::new() } else { Files::from([(name.into(), b"x".to_vec())]) };
        let disk = Sim::with(&files);
        assert!(!Store::is_fine(&disk).unwrap(), "with only {name:?}");
        assert_eq!(disk.files(), files);
    }
    // And `backup` says what is wrong, and sends nobody to `repair`.
    let p = Place::new("no-store");
    std::fs::create_dir(p.path("empty")).unwrap();
    for dir in ["missing", "empty"] {
        let said = p.refuses(dir, "usb/monday");
        assert!(said.contains("store") && !said.contains("repair"), "{dir}: {said}");
    }
}
