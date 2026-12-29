//! End to end: `minikv <dir> backup FOLDER` with the real program and real files. Rules E7 to E13.
use minikv::codec::decode_frame;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A folder with the empty folder `usb` in it. The stores are in there too, and commands run there.
struct Place(PathBuf);

/// The exit code, stdout and stderr.
type Said = (Option<i32>, String, String);

fn said(out: Output) -> Said {
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// Every file, folder and link under a folder, with what is in it.
type Tree = Vec<(PathBuf, String, Vec<u8>)>;

fn tree(path: &Path) -> Tree {
    let mut found = Vec::new();
    for entry in fs::read_dir(path).into_iter().flatten() {
        let path = entry.unwrap().path();
        let kind = fs::symlink_metadata(&path).unwrap();
        let bytes = if kind.is_file() { fs::read(&path).unwrap() } else { vec![] };
        found.push((path.clone(), format!("{:?} {:o}", kind.file_type(), kind.permissions().mode()), bytes));
        if kind.is_dir() {
            found.extend(tree(&path));
        }
    }
    found.sort();
    found
}

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("usb")).unwrap();
        Place(dir)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_minikv"));
        command.current_dir(&self.0).args(args);
        command
    }
    fn run(&self, args: &[&str]) -> Said {
        said(self.command(args).output().unwrap())
    }
    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.run(args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        out
    }
    fn load(&self, dir: &str, lines: &str) -> String {
        let mut child = self.command(&[dir, "load"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let last = std::thread::scope(|s| {
            s.spawn(move || stdin.write_all(lines.as_bytes()).unwrap());
            BufReader::new(out).lines().map(|l| l.unwrap()).last().unwrap_or_default()
        });
        child.wait().unwrap();
        last
    }
    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }
    /// Without the empty `lock` that every command leaves in a store.
    fn everything(&self) -> Tree {
        tree(&self.0).into_iter().filter(|f| !(f.0.ends_with("lock") && f.2.is_empty())).collect()
    }
    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.at(folder)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
    /// `backup` says why on stderr, with these words in it, and changes nothing.
    fn refused(&self, args: &[&str], words: &[&str]) {
        let before = self.everything();
        let (code, out, err) = self.run(args);
        assert_eq!((code, out.as_str()), (Some(3), ""), "{args:?}: {err}");
        assert!(err.starts_with("minikv: ") && err.lines().count() == 1, "{args:?}: {err}");
        words.iter().for_each(|w| assert!(err.contains(w), "{args:?}: no {w:?} in {err}"));
        assert_eq!(self.everything(), before, "{args:?}: something changed");
    }
    fn is_copy(&self, copy: &str, of: &str) {
        assert_eq!(self.ok(&[copy, "scan"]), self.ok(&[of, "scan"]), "E7: {copy} isn't {of}");
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ten_writes(name: &str) -> Place {
    let p = Place::new(name);
    for i in 1..=10 {
        assert_eq!(p.ok(&["shop", "put", &format!("k{i}"), &format!("v{i}")]), format!("ok {i}\n"));
    }
    p
}

/// A store with 20 MB, so that a backup of it takes a while.
fn large(name: &str) -> Place {
    let p = Place::new(name);
    let value = "x".repeat(1_000_000);
    let lines: String = (0..20).map(|i| format!("put k{i} {value}\n")).collect();
    assert_eq!(p.load("shop", &lines), "ok 20");
    p
}

const BACKUP: [&str; 3] = ["shop", "backup", "usb/monday"];

// rule: E7 v1, E8 v1, E9 v1
#[test]
fn e7_the_example_from_the_brief() {
    let p = ten_writes("brief");
    let shop = p.at("shop");
    let before = tree(&shop);
    assert_eq!(p.ok(&BACKUP), "ok 10\n");
    assert_eq!((tree(&shop), p.names("usb")), (before, vec!["monday".to_string()]));
    assert_eq!(p.names("usb/monday"), ["lock", "snapshot", "wal", "wal.synced"]);
    assert_eq!(p.ok(&["usb/monday", "get", "k3"]), "v3\n");
    p.is_copy("usb/monday", "shop");

    assert_eq!(p.ok(&["usb/monday", "put", "k3", "new"]), "ok 11\n");
    assert_eq!(p.ok(&["shop", "get", "k3"]), "v3\n");
    assert_eq!(p.ok(&["shop", "put", "k11", "v11"]), "ok 11\n");
    assert_eq!(p.run(&["usb/monday", "get", "k11"]).0, Some(1));
    for (args, answer) in [(vec!["del", "k1"], "ok 12\n"), (vec!["count"], "9\n"), (vec!["compact"], "ok 12\n"), (vec!["repair"], "ok 12\n")] {
        assert_eq!(p.ok(&[&["usb/monday"], &args[..]].concat()), answer);
    }
    assert_eq!(p.ok(&["usb/monday", "backup", "usb/of a copy"]), "ok 12\n");
    p.is_copy("usb/of a copy", "usb/monday");
}

// rule: E7 v1
#[test]
fn e7_other_ways_to_write_the_folder() {
    let p = ten_writes("paths");
    let absolute = p.at("usb/absolute");
    for folder in ["usb/tuesday/", "usb/wednesday//", "./usb/../usb/thursday", "friday", absolute.to_str().unwrap()] {
        assert_eq!(p.ok(&["shop", "backup", folder]), "ok 10\n", "{folder}");
        p.is_copy(folder, "shop");
    }
    assert_eq!(p.names("usb"), ["absolute", "thursday", "tuesday", "wednesday"]);
    assert!(p.at("friday").is_dir(), "it is not meant from the store's folder");
}

// rule: E7 v1
#[test]
fn e7_only_what_is_in_the_store_now() {
    for compact in [false, true] {
        let p = Place::new(&format!("inside-{compact}"));
        assert_eq!(p.load("shop", "put milk 2\nput milk 3\nput eggs 12\ndel eggs\nput session anna ttl 1000\nput brief secret ttl 1\n"), "ok 6");
        std::thread::sleep(Duration::from_millis(1100));
        if compact {
            p.ok(&["shop", "compact"]);
        }
        assert_eq!(p.ok(&BACKUP), "ok 6\n");
        assert_eq!(p.ok(&["usb/monday", "scan"]), "milk\t3\nsession\tanna\n");
        for (path, _, bytes) in tree(&p.at("usb")) {
            for gone in ["eggs", "brief", "secret"] {
                assert!(!bytes.windows(gone.len()).any(|w| w == gone.as_bytes()), "{gone} is in {path:?}");
            }
        }
    }
    let p = Place::new("no-writes");
    assert_eq!(p.ok(&["shop", "scan"]), "");
    assert_eq!(p.ok(&BACKUP), "ok 0\n");
    assert_eq!(p.ok(&["usb/monday", "put", "a", "1"]), "ok 1\n");
}

// rule: E12 v1
#[test]
fn e12_only_its_owner_may_open_the_copy() {
    let p = ten_writes("private");
    fs::set_permissions(p.at("shop"), fs::Permissions::from_mode(0o777)).unwrap();
    // Without a mask, a new folder is open to everybody.
    let out = Command::new("sh").current_dir(&p.0).args(["-c", "umask 0; exec \"$0\" shop backup usb/monday", env!("CARGO_BIN_EXE_minikv")]).output().unwrap();
    assert_eq!(said(out).1, "ok 10\n");
    assert_eq!(fs::metadata(p.at("usb/monday")).unwrap().permissions().mode() & 0o777, 0o700);
}

// rule: E10 v1
#[test]
fn e10_whatever_is_there_stays() {
    let p = ten_writes("taken");
    let monday = p.at("usb/monday");
    let make: [(&str, &dyn Fn()); 5] = [
        ("a file", &|| fs::write(&monday, "mine").unwrap()),
        ("a link that leads nowhere", &|| symlink("nowhere", &monday).unwrap()),
        ("an empty folder", &|| fs::create_dir(&monday).unwrap()),
        ("a folder with a file", &|| {
            fs::create_dir(&monday).unwrap();
            fs::write(monday.join("mine"), "mine").unwrap();
        }),
        ("another store", &|| drop(p.ok(&["usb/monday", "put", "other", "1"]))),
    ];
    for (what, make) in make {
        make();
        println!("{what}");
        p.refused(&BACKUP, &["usb/monday"]);
        p.refused(&["shop", "backup", "usb/monday/"], &["usb/monday"]);
        if fs::symlink_metadata(&monday).unwrap().is_dir() { fs::remove_dir_all(&monday).unwrap() } else { fs::remove_file(&monday).unwrap() }
    }
    for folder in ["", ".", "..", "/", "usb/..", "usb/monday/.."] {
        p.refused(&["shop", "backup", folder], &[]);
    }
}

// rule: E10 v1
#[test]
fn e10_an_unfinished_folder_is_not_in_the_way() {
    let p = ten_writes("leftover");
    fs::create_dir(p.at("usb/monday.unfinished")).unwrap();
    fs::write(p.at("usb/monday.unfinished/snapshot"), "half").unwrap();
    symlink("nowhere", p.at("usb/monday.unfinished-2")).unwrap();
    let before = tree(&p.at("usb"));
    assert_eq!(p.ok(&BACKUP), "ok 10\n");
    p.is_copy("usb/monday", "shop");
    let monday = p.at("usb/monday");
    let left: Tree = tree(&p.at("usb")).into_iter().filter(|f| !f.0.starts_with(&monday)).collect();
    assert_eq!(left, before);
    // The one that is copied can have such a name too.
    assert_eq!(p.ok(&["shop", "backup", "a.unfinished"]), "ok 10\n");
    assert_eq!(p.ok(&["a.unfinished", "backup", "a"]), "ok 10\n");
    p.is_copy("a", "a.unfinished");
}

// rule: E11 v2
#[test]
fn e11_no_store_or_a_wrong_place() {
    let p = ten_writes("places");
    p.refused(&["shpo", "backup", "usb/monday"], &["shpo"]);
    assert!(!p.at("shpo").exists());
    fs::create_dir(p.at("empty")).unwrap();
    p.refused(&["empty", "backup", "usb/monday"], &["empty"]);
    assert_eq!(p.names("empty"), Vec::<String>::new());

    p.refused(&["shop", "backup", "nowhere/monday"], &["nowhere"]);
    p.refused(&["shop", "backup", "nowhere/deeper/monday"], &["nowhere"]);
    p.ok(&["other", "put", "a", "1"]);
    fs::create_dir(p.at("shop/sub")).unwrap();
    symlink("shop/sub", p.at("way in")).unwrap();
    for folder in ["shop/snapshot", "shop/copy", "shop/sub/monday", "way in/monday", "usb/../shop/sub/monday"] {
        p.refused(&["shop", "backup", folder], &["shop"]);
    }
    p.refused(&["shop", "backup", "other/snapshot"], &["other"]);
    p.refused(&["shop", "backup", "other/copy"], &["other"]);
    assert_eq!(p.ok(&["shop", "get", "k3"]), "v3\n");
    fs::write(p.at("file"), "").unwrap();
    p.refused(&["shop", "backup", "file/monday"], &[]);

    for args in [&["shop", "backup"][..], &["shop", "backup", "usb/a", "usb/b"]] {
        let (code, out, err) = p.run(args);
        assert_eq!((code, out.as_str(), err.contains("backup FOLDER")), (Some(2), "", true), "{err}");
    }
    assert_eq!(p.names("usb"), Vec::<String>::new());
}

// rule: E8 v1, E11 v2
#[test]
fn e11_a_damaged_store_is_not_copied() {
    let p = ten_writes("damaged");
    let damage = |at: usize| {
        let mut wal = fs::read(p.at("shop/wal")).unwrap();
        wal[at] ^= 1;
        fs::write(p.at("shop/wal"), wal).unwrap();
    };
    damage(6 * 31 + 20);
    p.refused(&BACKUP, &["repair", "damaged"]);
    assert_eq!(p.run(&["shop", "repair"]).1, "ok 6\n");
    assert_eq!(p.ok(&BACKUP), "ok 6\n");
    p.is_copy("usb/monday", "shop");
    assert_eq!(p.names("usb/monday").iter().filter(|n| n.contains("damaged")).count(), 0);

    // Only the end of the note is broken. The other commands take the store.
    let note = fs::read(p.at("shop/wal.synced")).unwrap();
    fs::write(p.at("shop/wal.synced"), [&note[..], b"half"].concat()).unwrap();
    p.refused(&["shop", "backup", "usb/tuesday"], &["repair"]);
    assert!(p.run(&["shop", "repair"]).2.contains("set aside"));
}

/// The store has no fault then, so an error of the disk doesn't send anybody to `repair`.
// rule: E11 v2
#[test]
fn e11_a_file_that_cant_be_read_and_a_store_in_use() {
    let p = ten_writes("unreadable");
    let lock = File::create(p.at("shop/lock")).unwrap();
    lock.try_lock().unwrap();
    p.refused(&BACKUP, &["in use", "shop"]);
    drop(lock);
    fs::create_dir(p.at("shop/snapshot")).unwrap();
    p.refused(&BACKUP, &["snapshot"]);
    assert!(!p.run(&BACKUP).2.contains("repair"));
}

struct Node(Child, String);

impl Node {
    fn start(p: &Place, port: Option<String>) -> Self {
        let addr = port.unwrap_or_else(|| TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string());
        let child = p.command(&["node0", "node", "0", &addr]).stdin(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        Node(child, addr)
    }
    fn ask(&self, line: &str) -> Option<String> {
        let mut conn = TcpStream::connect(&self.1).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        writeln!(conn, "{line}").ok()?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).ok()?;
        Some(answer.trim_end().to_string())
    }
    fn until(&self, line: &str, answer: &str) {
        let start = Instant::now();
        while !self.ask(line).is_some_and(|a| a.starts_with(answer)) {
            assert!(start.elapsed() < Duration::from_secs(5), "no {answer:?} to {line:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// rule: E7 v1, E8 v1, E11 v2
#[test]
fn e11_the_folder_of_a_node() {
    let p = Place::new("node");
    let node = Node::start(&p, None);
    (1..=10).for_each(|i| node.until(&format!("put k{i} v{i}"), "ok "));
    p.refused(&["node0", "backup", "usb/monday"], &["in use"]);
    let addr = node.1.clone();
    drop(node);
    assert!(p.ok(&["node0", "backup", "usb/monday"]).starts_with("ok "));
    assert!(!p.at("usb/monday/raft").exists());
    p.is_copy("usb/monday", "node0");
    assert_eq!(p.ok(&["usb/monday", "count"]), "10\n");
    assert!(p.ok(&["usb/monday", "put", "eggs", "12"]).starts_with("ok "));
    assert_eq!(p.run(&["usb/monday", "node", "0", &addr]).0, Some(3), "N5: a node started on a copy");

    let node = Node::start(&p, Some(addr));
    node.until("get k10", "value v10");
}

/// A node that is alone, took ten writes and was killed.
fn stopped_node(name: &str) -> (Place, String) {
    let p = Place::new(name);
    let node = Node::start(&p, None);
    (1..10).for_each(|i| node.until(&format!("put k{i} v{i}"), "ok "));
    node.until("put k10 v10", "ok 10");
    let addr = node.1.clone();
    (p, addr)
}

/// A power cut can take writes from the store that the node has answered with `ok`. They are in its log.
// rule: E8 v1, E13 v1
#[test]
fn e13_a_node_behind_its_own_log() {
    let (p, addr) = stopped_node("behind");
    let wal = fs::read(p.at("node0/wal")).unwrap();
    let mut ends = vec![0];
    while let Ok((_, used)) = decode_frame(&wal[*ends.last().unwrap()..]) {
        ends.push(ends.last().unwrap() + used);
    }
    for kept in [9, 4, 0] {
        fs::write(p.at("node0/wal"), &wal[..ends[kept]]).unwrap();
        let last = format!(" {kept}");
        p.refused(&["node0", "backup", "usb/monday"], &[" 10", &last, "start the node", "together with the others", "nobody writes", "`minikv node0 scan`"]);
        assert_eq!(p.ok(&["node0", "count"]), format!("{kept}\n"));
    }
    let node = Node::start(&p, Some(addr));
    node.until("get k10", "value v10");
    drop(node);
    let said = p.ok(&["node0", "backup", "usb/monday"]);
    assert!(said.trim_end().strip_prefix("ok ").unwrap().parse::<u64>().unwrap() >= 10, "{said}");
    p.is_copy("usb/monday", "node0");
    assert_eq!(p.ok(&["usb/monday", "count"]), "10\n");
}

// rule: E13 v1
#[test]
fn e13_a_log_that_cant_be_read() {
    let (p, _) = stopped_node("log");
    type Spoil = fn(&mut Vec<u8>);
    let spoil: [(&str, Spoil); 4] = [
        ("raft", |b| {
            let middle = b.len() / 2;
            b[middle] ^= 1;
        }),
        ("raft", |b| *b.last_mut().unwrap() ^= 1),
        ("raft", |b| b.clear()),
        ("raft.synced", |b| b[2] ^= 1),
    ];
    let words = ["the node's log can't be read", "`minikv node0 scan`"];
    let args = ["node0", "backup", "usb/monday"];
    for (name, spoil) in spoil {
        let whole = fs::read(p.at("node0").join(name)).unwrap();
        let mut bytes = whole.clone();
        spoil(&mut bytes);
        fs::write(p.at("node0").join(name), &bytes).unwrap();
        p.refused(&args, &words);
        fs::write(p.at("node0").join(name), whole).unwrap();
    }
    for name in ["raft", "raft.synced"] {
        fs::rename(p.at("node0").join(name), p.at("away")).unwrap();
        p.refused(&args, &words);
        fs::rename(p.at("away"), p.at("node0").join(name)).unwrap();
    }
    // What a power cut leaves of an entry that was never promised, as the node itself takes it.
    let raft = fs::read(p.at("node0/raft")).unwrap();
    fs::write(p.at("node0/raft"), [&raft[..], b"half"].concat()).unwrap();
    let before = tree(&p.at("node0"));
    assert_eq!(p.ok(&args), "ok 10\n");
    assert_eq!(tree(&p.at("node0")), before);
}

/// Only files make a store, so an earlier copy with such a name is none.
// rule: E11 v2
#[test]
fn e11_a_copy_with_the_name_of_a_file_of_a_store() {
    let p = ten_writes("named-snapshot");
    for name in ["snapshot", "wal", "wal.synced"] {
        let folder = format!("usb/{name}");
        assert_eq!(p.ok(&["shop", "backup", &folder]), "ok 10\n");
        assert_eq!(p.ok(&["shop", "backup", &format!("usb/after {name}")]), "ok 10\n");
        p.is_copy(&folder, "shop");
        p.is_copy(&format!("usb/after {name}"), "shop");
        p.refused(&["shop", "backup", &format!("{folder}/x")], &[name]);
    }
    p.refused(&["usb", "backup", "elsewhere"], &["no store in usb"]);
}

/// A node doesn't sync its store, so every other command cuts this damage off without a word. Its log goes on
/// after the store too, but `repair` comes first.
// rule: E8 v1, E11 v2, E13 v1
#[test]
fn e11_damage_that_no_other_command_reports() {
    let p = Place::new("node-damaged");
    let node = Node::start(&p, None);
    (1..=10).for_each(|i| node.until(&format!("put key{i} v{i}"), "ok "));
    drop(node);
    let mut wal = fs::read(p.at("node0/wal")).unwrap();
    let at = wal.windows(4).position(|w| w == b"key7").unwrap();
    wal[at] ^= 1;
    fs::write(p.at("node0/wal"), wal).unwrap();
    p.refused(&["node0", "backup", "usb/monday"], &["repair"]);
    let (code, _, err) = p.run(&["node0", "repair"]);
    assert!(code == Some(0) && err.contains("set aside"), "E8: {err}");
}

/// Files can't grow beyond 100 KB, as on a full disk.
// rule: E8 v1, E9 v1
#[test]
fn e9_a_full_disk_leaves_nothing_behind() {
    let p = Place::new("full");
    let lines: String = (0..1000).map(|i| format!("put k{i} {}\n", "x".repeat(1000))).collect();
    assert_eq!(p.load("shop", &lines), "ok 1000");
    let before = p.everything();
    let limited = "trap '' XFSZ; ulimit -f 200; exec \"$0\" shop backup usb/monday";
    let out = Command::new("sh").current_dir(&p.0).args(["-c", limited, env!("CARGO_BIN_EXE_minikv")]).output().unwrap();
    let (code, out, err) = said(out);
    assert_eq!((code, out.as_str(), err.lines().count()), (Some(3), "", 1), "{err}");
    assert_eq!(p.everything(), before);
    assert_eq!(p.names("usb"), Vec::<String>::new());
    assert_eq!(p.ok(&["shop", "count"]), "1000\n");
    assert_eq!(p.ok(&BACKUP), "ok 1000\n");
}

/// The copy is whole and has its name, but nobody hears `ok`.
// rule: E9 v1
#[test]
fn e9_an_ok_that_cant_be_printed_leaves_the_whole_copy() {
    let p = ten_writes("no-ok");
    // Only Linux has this file, on which every write fails.
    let Ok(full) = File::options().write(true).open("/dev/full") else { return };
    let (code, _, err) = said(p.command(&BACKUP).stdout(full).output().unwrap());
    assert_eq!(code, Some(3));
    assert!(err.contains("whole copy") && err.contains("usb/monday") && err.contains("power cut"), "{err}");
    p.is_copy("usb/monday", "shop");
}

fn signal(child: &Child, which: &str) {
    assert!(Command::new("kill").args([which, &child.id().to_string()]).status().unwrap().success());
}

/// Starts a backup and lets it stand still while it writes the copy. Another try if it was too fast.
fn halfway(p: &Place) -> Child {
    let unfinished = p.at("usb/monday.unfinished");
    for _ in 0..50 {
        let mut child = p.command(&BACKUP).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        while !unfinished.join("wal.synced").exists() && child.try_wait().unwrap().is_none() {
            std::thread::yield_now();
        }
        signal(&child, "-STOP");
        std::thread::sleep(Duration::from_millis(20));
        if unfinished.exists() {
            return child;
        }
        signal(&child, "-CONT");
        child.wait().unwrap();
        fs::remove_dir_all(p.at("usb/monday")).unwrap();
    }
    panic!("never stopped in time");
}

fn go_on(child: Child) -> Said {
    signal(&child, "-CONT");
    said(child.wait_with_output().unwrap())
}

// rule: E9 v1, E12 v1
#[test]
fn e9_nobody_else_gets_into_the_working_folder() {
    let p = large("busy");
    let child = halfway(&p);
    let work = "usb/monday.unfinished";
    assert_eq!(fs::metadata(p.at(work)).unwrap().permissions().mode() & 0o777, 0o700);
    assert!(!p.at("usb/monday").exists());
    for args in [&["put", "a", "1"][..], &["scan"], &["repair"], &["node", "0", "127.0.0.1:0"]] {
        assert_eq!(p.run(&[&[work], args].concat()).0, Some(3), "E9: {args:?}");
    }
    assert_eq!(p.run(&["shop", "scan"]).0, Some(3), "the store is in use");
    // A second one takes another name, and is as good.
    p.ok(&["other", "put", "a", "1"]);
    assert_eq!(p.ok(&["other", "backup", "usb/monday.unfinished-2"]), "ok 1\n");
    assert_eq!(go_on(child), (Some(0), "ok 20\n".into(), String::new()));
    p.is_copy("usb/monday", "shop");
    assert_eq!(p.names("usb"), ["monday", "monday.unfinished-2"]);
}

// rule: E10 v1
#[test]
fn e10_what_gets_the_name_meanwhile_stays() {
    let p = large("meanwhile");
    let monday = p.at("usb/monday");
    let make: [&dyn Fn(); 3] = [&|| fs::write(&monday, "mine").unwrap(), &|| symlink("nowhere", &monday).unwrap(), &|| {
        fs::create_dir(&monday).unwrap();
        fs::write(monday.join("mine"), "mine").unwrap();
    }];
    for make in make {
        let child = halfway(&p);
        make();
        let before: Tree = tree(&p.at("usb")).into_iter().filter(|f| f.0.starts_with(&monday)).collect();
        let (code, out, err) = go_on(child);
        assert_eq!((code, out.as_str()), (Some(3), ""), "{err}");
        assert!(err.contains("usb/monday"), "{err}");
        assert_eq!(tree(&p.at("usb")), before, "E10");
        if fs::symlink_metadata(&monday).unwrap().is_dir() { fs::remove_dir_all(&monday).unwrap() } else { fs::remove_file(&monday).unwrap() }
    }
    // The one exception: nothing is lost with an empty folder.
    let child = halfway(&p);
    fs::create_dir(&monday).unwrap();
    assert_eq!(go_on(child).1, "ok 20\n");
    p.is_copy("usb/monday", "shop");
}

/// A file that `backup` didn't make is in its folder. So the folder can't go, and the message names it.
// rule: E9 v1, E10 v1
#[test]
fn e9_what_cant_be_removed_is_named() {
    let p = large("stays");
    let child = halfway(&p);
    fs::write(p.at("usb/monday.unfinished/mine"), "mine").unwrap();
    fs::write(p.at("usb/monday"), "mine").unwrap();
    let (code, _, err) = go_on(child);
    assert_eq!(code, Some(3));
    assert!(err.contains("usb/monday.unfinished"), "{err}");
    assert_eq!(fs::read(p.at("usb/monday.unfinished/mine")).unwrap(), b"mine");
}

/// Without the note, a `wal` that stays behind alone would open as an empty store.
// rule: E9 v1
#[test]
fn e9_a_file_that_cant_be_removed_never_leaves_an_empty_store() {
    let p = large("half-removed");
    let child = halfway(&p);
    let wal = p.at("usb/monday.unfinished/wal");
    // A folder can't be removed as a file, by no user. Nothing can be written into it either.
    let _ = fs::remove_file(&wal);
    fs::create_dir(&wal).unwrap();
    let (code, out, err) = go_on(child);
    assert_eq!((code, out.as_str(), p.names("usb")), (Some(3), "", vec!["monday.unfinished".to_string()]), "{err}");
    assert!(err.contains("usb/monday.unfinished"), "{err}");
    assert!(p.at("usb/monday.unfinished/wal.synced").exists(), "nothing says any more that this copy is not whole");
    assert_eq!(p.run(&["usb/monday.unfinished", "scan"]).0, Some(3));
}

/// The bytes change between writing and reading back.
// rule: E9 v1
#[test]
fn e9_a_copy_that_reads_back_wrong_is_removed() {
    let p = large("read-back");
    let child = halfway(&p);
    // It has written this file, and not looked at it again.
    fs::write(p.at("usb/monday.unfinished/wal.synced"), "something else").unwrap();
    let (code, out, err) = go_on(child);
    assert_eq!((code, out.as_str()), (Some(3), ""), "{err}");
    assert_eq!(p.names("usb"), Vec::<String>::new(), "{err}");
}

// rule: E8 v1, E9 v1, E10 v1
#[test]
fn e9_killed_at_different_moments() {
    let p = large("killed");
    let start = Instant::now();
    p.ok(&["shop", "backup", "whole"]);
    let whole = start.elapsed();
    for round in 0..10 {
        // The first one for certain while it writes the copy, the others at moments spread over its whole time.
        let mut child = if round == 0 { halfway(&p) } else { p.command(&BACKUP).stdout(Stdio::null()).spawn().unwrap() };
        if round > 0 {
            std::thread::sleep(whole * round / 9);
        }
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(round > 0 || p.at("usb/monday.unfinished/wal.synced").exists());
        for name in p.names("usb").iter().filter(|n| n.contains("unfinished")) {
            let folder = format!("usb/{name}");
            // Not before the first file is there: then it is a folder without a store, for everybody.
            if p.at(&folder).join("wal.synced").exists() {
                let (code, out, _) = p.run(&[&folder, "scan"]);
                assert!(code == Some(3) && out.is_empty() || out == p.ok(&["shop", "scan"]), "E9: a half copy opens");
            }
        }
        if !p.at("usb/monday").exists() {
            let before = tree(&p.at("usb"));
            assert_eq!(p.ok(&BACKUP), "ok 20\n", "E10: round {round}");
            let monday = p.at("usb/monday");
            assert_eq!(tree(&p.at("usb")).into_iter().filter(|f| !f.0.starts_with(&monday)).collect::<Tree>(), before, "E10");
        }
        p.is_copy("usb/monday", "shop");
        fs::remove_dir_all(p.at("usb")).unwrap();
        fs::create_dir(p.at("usb")).unwrap();
    }
}
