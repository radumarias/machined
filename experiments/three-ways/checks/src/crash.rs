//! Every state that a crash can leave behind.
//!
//! One run of the program is recorded change by change. From that, the folder is put
//! together again as it was after each change: once with everything that was written (the
//! process was killed), and with only what had been synced (the power was cut). In the last
//! case a file system may or may not have kept a new name before its folder was synced, and
//! new content before its file was.

use crate::harness::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

pub struct Crash {
    pub files: Files,
    /// What the user had read by then.
    pub out: Vec<u8>,
    pub when: String,
}

impl Crash {
    pub fn acks(&self) -> usize {
        self.out.split_inclusive(|b| *b == b'\n').filter(|l| l.starts_with(b"ok ") && l.ends_with(b"\n")).count()
    }
}

struct Event {
    kind: u8,
    a: i64,
    b: i64,
    p: Vec<u8>,
    q: Vec<u8>,
}

fn parse(mut data: &[u8]) -> Vec<Event> {
    fn take<'a>(d: &mut &'a [u8], n: usize) -> &'a [u8] {
        let (head, tail) = d.split_at(n);
        *d = tail;
        head
    }
    let mut events = vec![];
    while !data.is_empty() {
        let d = &mut data;
        let kind = take(d, 1)[0];
        let a = i64::from_le_bytes(take(d, 8).try_into().unwrap());
        let b = i64::from_le_bytes(take(d, 8).try_into().unwrap());
        let n = u32::from_le_bytes(take(d, 4).try_into().unwrap()) as usize;
        let p = take(d, n).to_vec();
        let n = u32::from_le_bytes(take(d, 4).try_into().unwrap()) as usize;
        let q = take(d, n).to_vec();
        events.push(Event { kind, a, b, p, q });
    }
    events
}

/// Whether the shim made something fail in this recorded run.
pub fn failed(trace: &Path) -> bool {
    parse(&std::fs::read(trace).unwrap_or_default()).iter().any(|e| e.kind == b'x')
}

/// What there is under one name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Node {
    Folder,
    File(Vec<u8>),
    Link(String),
}

/// A folder with everything in it, folders and links too. Only an empty file `lock` is left out.
pub type Tree = BTreeMap<String, Node>;

pub fn read_tree(dir: &Path) -> Tree {
    fn walk(dir: &Path, prefix: &str, tree: &mut Tree) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries {
            let entry = entry.unwrap();
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type().unwrap();
            let node = if kind.is_dir() {
                walk(&entry.path(), &format!("{name}/"), tree);
                Node::Folder
            } else if kind.is_symlink() {
                Node::Link(std::fs::read_link(entry.path()).unwrap().to_string_lossy().into())
            } else {
                Node::File(std::fs::read(entry.path()).unwrap_or_default())
            };
            add_node(tree, name, node);
        }
    }
    let mut tree = Tree::new();
    walk(dir, "", &mut tree);
    tree
}

fn add_node(tree: &mut Tree, name: String, node: Node) {
    if name.rsplit('/').next() != Some("lock") || node != Node::File(vec![]) {
        tree.insert(name, node);
    }
}

pub fn write_tree(dir: &Path, tree: &Tree) {
    std::fs::create_dir_all(dir).unwrap();
    for (name, node) in tree {
        let path = dir.join(name);
        match node {
            Node::Folder => std::fs::create_dir_all(path).unwrap(),
            Node::File(data) => std::fs::write(path, data).unwrap(),
            Node::Link(to) => std::os::unix::fs::symlink(to, path).unwrap(),
        }
    }
}

/// What is in one folder of a tree.
pub fn part(tree: &Tree, folder: &str) -> Tree {
    let prefix = format!("{folder}/");
    tree.iter().filter_map(|(n, node)| Some((n.strip_prefix(&prefix)?.to_string(), node.clone()))).collect()
}

type Names = BTreeMap<String, usize>;

enum Thing {
    File { now: Vec<u8>, synced: Vec<u8> },
    Folder { now: Names, synced: Names },
    Link(String),
}

/// The disk during a recorded run: what is in it, and what of that would survive a power cut.
/// Thing 0 is the folder that was watched.
struct Disk {
    things: Vec<Thing>,
    open: HashMap<i64, usize>,
}

const O_CREAT: i64 = 0o100;
const O_TRUNC: i64 = 0o1000;

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

impl Disk {
    fn new(tree: &Tree) -> Self {
        let mut d = Disk { things: vec![Thing::Folder { now: Names::new(), synced: Names::new() }], open: HashMap::new() };
        for (name, node) in tree {
            d.add(name, match node {
                Node::Folder => Thing::Folder { now: Names::new(), synced: Names::new() },
                Node::File(data) => Thing::File { now: data.clone(), synced: data.clone() },
                Node::Link(to) => Thing::Link(to.clone()),
            });
        }
        d.sync_all();
        d
    }
    fn sync_all(&mut self) {
        (0..self.things.len()).for_each(|i| self.sync(i));
    }
    fn sync(&mut self, thing: usize) {
        match &mut self.things[thing] {
            Thing::File { now, synced } => synced.clone_from(now),
            Thing::Folder { now, synced } => synced.clone_from(now),
            Thing::Link(_) => {}
        }
    }
    fn find(&self, path: &str) -> Option<usize> {
        path.split('/').filter(|p| !p.is_empty()).try_fold(0, |at, name| match &self.things[at] {
            Thing::Folder { now, .. } => now.get(name).copied(),
            _ => None,
        })
    }
    fn names(&mut self, folder: &str) -> Option<&mut Names> {
        let at = self.find(folder)?;
        match &mut self.things[at] {
            Thing::Folder { now, .. } => Some(now),
            _ => None,
        }
    }
    fn put(&mut self, path: &str, thing: usize) {
        let (folder, name) = split(path);
        if let Some(names) = self.names(folder) {
            names.insert(name.into(), thing);
        }
    }
    fn take(&mut self, path: &str) -> Option<usize> {
        let (folder, name) = split(path);
        self.names(folder)?.remove(name)
    }
    fn add(&mut self, path: &str, thing: Thing) -> usize {
        self.things.push(thing);
        let new = self.things.len() - 1;
        self.put(path, new);
        new
    }
    fn data(&mut self, fd: i64) -> Option<&mut Vec<u8>> {
        match &mut self.things[*self.open.get(&fd)?] {
            Thing::File { now, .. } => Some(now),
            _ => None,
        }
    }
    /// `true` if the folder may look different now, or after a power cut.
    fn apply(&mut self, e: &Event) -> bool {
        let p = String::from_utf8_lossy(&e.p).into_owned();
        let q = String::from_utf8_lossy(&e.q).into_owned();
        match e.kind {
            b'o' => {
                let known = self.find(&p);
                let thing = match known {
                    Some(thing) => thing,
                    None if e.b & O_CREAT == 0 => return false,
                    None => self.add(&p, Thing::File { now: vec![], synced: vec![] }),
                };
                self.open.insert(e.a, thing);
                let mut cut = false;
                if e.b & O_TRUNC != 0 {
                    if let Some(data) = self.data(e.a) {
                        cut = !data.is_empty();
                        data.clear();
                    }
                }
                known.is_none() || cut
            }
            b'd' => {
                if let Some(o) = self.open.get(&e.a).copied() {
                    self.open.insert(e.b, o);
                }
                false
            }
            b'c' => {
                self.open.remove(&e.a);
                false
            }
            b'w' => {
                if let Some(data) = self.data(e.a) {
                    write_at(data, e.b as usize, &e.p);
                }
                true
            }
            b't' => {
                if let Some(data) = self.data(e.a) {
                    data.resize(e.b as usize, 0);
                }
                true
            }
            b's' => {
                if let Some(o) = self.open.get(&e.a).copied() {
                    self.sync(o);
                }
                true
            }
            b'S' => {
                self.sync_all();
                true
            }
            b'r' => {
                let thing = if e.a == 1 { self.take(&p) } else { None };
                if let (Some(thing), 1) = (thing, e.b) {
                    self.put(&q, thing);
                }
                true
            }
            b'l' => {
                if let Some(thing) = self.find(&p) {
                    self.put(&q, thing);
                }
                true
            }
            b'm' => {
                self.add(&p, Thing::Folder { now: Names::new(), synced: Names::new() });
                true
            }
            b'y' => {
                self.add(&p, Thing::Link(q));
                true
            }
            b'u' => self.take(&p).is_some(),
            _ => false,
        }
    }
    fn view(&self, synced_names: bool, synced_content: bool) -> Tree {
        fn walk(d: &Disk, at: usize, prefix: &str, how: (bool, bool), tree: &mut Tree) {
            let Thing::Folder { now, synced } = &d.things[at] else { return };
            for (name, thing) in if how.0 { synced } else { now } {
                let name = format!("{prefix}{name}");
                let node = match &d.things[*thing] {
                    Thing::File { now, synced } => Node::File(if how.1 { synced.clone() } else { now.clone() }),
                    Thing::Link(to) => Node::Link(to.clone()),
                    Thing::Folder { .. } => {
                        walk(d, *thing, &format!("{name}/"), how, tree);
                        Node::Folder
                    }
                };
                add_node(tree, name, node);
            }
        }
        let mut tree = Tree::new();
        walk(self, 0, "", (synced_names, synced_content), &mut tree);
        tree
    }
}

fn write_at(data: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    if data.len() < at + bytes.len() {
        data.resize(at + bytes.len(), 0);
    }
    data[at..at + bytes.len()].copy_from_slice(bytes);
}

/// A state that a crash can leave.
pub struct State {
    pub tree: Tree,
    /// What the user had read by then.
    pub out: Vec<u8>,
    pub when: String,
}

/// Where a write can stop: near its ends, in the middle, and between two of the writes of the store, where the
/// part that is there looks whole.
fn cuts(data: &[u8]) -> BTreeSet<usize> {
    let mut cuts = BTreeSet::from([1, data.len() / 2, data.len().saturating_sub(1)]);
    let mut at = 0;
    while cuts.len() < 40 && at + 8 <= data.len() {
        at += 8 + u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        cuts.insert(at);
    }
    cuts
}

/// The new names that a recorded run made, also those that are gone in the end.
pub fn names_made(trace: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for e in parse(&std::fs::read(trace).unwrap_or_default()) {
        match e.kind {
            b'o' if e.b & O_CREAT != 0 => names.insert(e.p),
            b'm' | b'y' => names.insert(e.p),
            b'r' | b'l' if e.b == 1 => names.insert(e.q),
            _ => false,
        };
    }
    names.into_iter().map(|n| String::from_utf8_lossy(&n).into_owned()).collect()
}

/// Every state that a crash can leave, from the recording of one run that began with `start`. The first is the
/// start, the last one the end. `None` if the folder changed in a way that the shim didn't see.
pub fn states(start: &Tree, trace: &Path, end: &Tree) -> Option<Vec<State>> {
    let events = parse(&std::fs::read(trace).unwrap_or_default());
    let mut disk = Disk::new(start);
    let mut states = vec![];
    let mut seen = BTreeSet::new();
    let mut said = vec![];
    let mut add = |tree: Tree, out: &[u8], when: String| {
        if seen.insert((tree.clone(), out.to_vec())) {
            states.push(State { tree, out: out.to_vec(), when });
        }
    };
    add(disk.view(false, false), b"", "before the first change".into());
    for (i, e) in events.iter().enumerate() {
        if e.kind == b'a' {
            said.extend(&e.p);
        }
        // A write can stop in the middle.
        if e.kind == b'w' {
            for n in cuts(&e.p) {
                if n > 0 && n < e.p.len() {
                    let Some(data) = disk.data(e.a) else { continue };
                    let before = data.clone();
                    write_at(data, e.b as usize, &e.p[..n]);
                    let part = disk.view(false, false);
                    *disk.data(e.a).unwrap() = before;
                    add(part, &said, format!("killed in the middle of change {i}"));
                }
            }
        }
        if disk.apply(e) || e.kind == b'a' {
            add(disk.view(false, false), &said, format!("killed after change {i}"));
            add(disk.view(true, true), &said, format!("power cut after change {i}, only what was synced is there"));
            add(disk.view(false, true), &said, format!("power cut after change {i}, new names are there but not what was unsynced in the files"));
            add(disk.view(true, false), &said, format!("power cut after change {i}, unsynced content is there but no unsynced names"));
        }
    }
    (disk.view(false, false) == *end).then_some(states)
}

/// What a power cut right after a recorded run leaves for sure.
pub fn surely_there(start: &Tree, trace: &Path) -> Tree {
    let mut disk = Disk::new(start);
    for e in parse(&std::fs::read(trace).unwrap_or_default()) {
        disk.apply(&e);
    }
    disk.view(true, true)
}

fn only_files(tree: Tree) -> Files {
    tree.into_iter().filter_map(|(n, node)| if let Node::File(data) = node { Some((n, data)) } else { None }).collect()
}

/// Runs the new program on a folder with these files, and gives every state in which a
/// crash could have left it. The first one is the start, the last one the end.
pub fn crash_states(t: &T, start: &Files, args: &[&str], stdin: &[u8]) -> Result<Vec<Crash>, String> {
    let dir = t.store_of(start);
    let begin = read_tree(&dir);
    let trace = t.path("trace");
    let out = t.new_bin(&dir).stdin(stdin).trace(&trace).run(args);
    out.no_crash(&format!("`{}`", args.join(" ")))?;
    let Some(states) = states(&begin, &trace, &read_tree(&dir)) else {
        // It changes files in a way that the shim doesn't see. Then only kill it for real.
        eprintln!("note: {:?}: the recording is not complete, so crashes are only tried with kill -9", t.dir.file_name().unwrap());
        return killed_states(t, start, args, stdin);
    };
    t.drop_dir(&dir);
    Ok(states.into_iter().map(|s| Crash { files: only_files(s.tree), out: s.out, when: s.when }).collect())
}

fn killed_states(t: &T, start: &Files, args: &[&str], stdin: &[u8]) -> Result<Vec<Crash>, String> {
    let mut states = vec![];
    for n in 1.. {
        let dir = t.store_of(start);
        let out = t.new_bin(&dir).stdin(stdin).fail(format!("{n}:kill")).run(args);
        let done = out.signal != Some(9);
        states.push(Crash { files: read_files(&dir), out: out.out, when: format!("killed before change {n}") });
        t.drop_dir(&dir);
        if done || n > 2000 {
            break;
        }
    }
    Ok(states)
}
