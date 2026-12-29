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

#[derive(Default)]
struct Disk {
    /// (written, synced)
    files: Vec<(Vec<u8>, Vec<u8>)>,
    names: BTreeMap<String, usize>,
    synced_names: BTreeMap<String, usize>,
    open: HashMap<i64, Open>,
}

#[derive(Clone)]
enum Open {
    File(usize),
    Folder(String),
}

const O_CREAT: i64 = 0o100;
const O_TRUNC: i64 = 0o1000;

impl Disk {
    fn new(files: &Files) -> Self {
        let mut d = Disk::default();
        for (name, data) in files {
            d.names.insert(name.clone(), d.files.len());
            d.files.push((data.clone(), data.clone()));
        }
        d.synced_names = d.names.clone();
        d
    }
    /// `true` if the folder may look different now.
    fn apply(&mut self, e: &Event) -> bool {
        let p = String::from_utf8_lossy(&e.p).into_owned();
        let q = String::from_utf8_lossy(&e.q).into_owned();
        match e.kind {
            b'o' => {
                let known = self.names.get(&p).copied();
                let file = match known {
                    None if e.b & O_CREAT == 0 => {
                        self.open.insert(e.a, Open::Folder(p));
                        return false;
                    }
                    None => {
                        self.files.push(Default::default());
                        self.names.insert(p, self.files.len() - 1);
                        self.files.len() - 1
                    }
                    Some(file) => file,
                };
                let cut = e.b & O_TRUNC != 0 && !self.files[file].0.is_empty();
                if cut {
                    self.files[file].0.clear();
                }
                self.open.insert(e.a, Open::File(file));
                known.is_none() || cut
            }
            b'd' => {
                if let Some(o) = self.open.get(&e.a).cloned() {
                    self.open.insert(e.b, o);
                }
                false
            }
            b'c' => {
                self.open.remove(&e.a);
                false
            }
            b'w' => {
                let Some(Open::File(file)) = self.open.get(&e.a) else { return false };
                let data = &mut self.files[*file].0;
                let at = e.b as usize;
                if data.len() < at + e.p.len() {
                    data.resize(at + e.p.len(), 0);
                }
                data[at..at + e.p.len()].copy_from_slice(&e.p);
                true
            }
            b't' => {
                let Some(Open::File(file)) = self.open.get(&e.a) else { return false };
                self.files[*file].0.resize(e.b as usize, 0);
                true
            }
            b's' => {
                match self.open.get(&e.a) {
                    Some(Open::File(file)) => {
                        let f = &mut self.files[*file];
                        f.1 = f.0.clone();
                    }
                    Some(Open::Folder(folder)) => {
                        let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
                        let here = |n: &String| n.strip_prefix(&prefix).is_some_and(|rest| !rest.contains('/'));
                        self.synced_names.retain(|n, _| !here(n));
                        self.synced_names.extend(self.names.iter().filter(|(n, _)| here(n)).map(|(n, f)| (n.clone(), *f)));
                    }
                    None => return false,
                }
                true
            }
            b'r' => {
                let file = if e.a == 1 { self.names.remove(&p) } else { None };
                match file {
                    Some(file) if e.b == 1 => drop(self.names.insert(q, file)),
                    _ => {}
                }
                true
            }
            b'l' => {
                if let Some(file) = self.names.get(&p).copied() {
                    self.names.insert(q, file);
                }
                true
            }
            b'u' => self.names.remove(&p).is_some(),
            _ => false,
        }
    }
    fn view(&self, synced_names: bool, synced_content: bool) -> Files {
        let names = if synced_names { &self.synced_names } else { &self.names };
        names
            .iter()
            .filter(|(n, _)| *n != "lock")
            .map(|(n, f)| (n.clone(), if synced_content { self.files[*f].1.clone() } else { self.files[*f].0.clone() }))
            .collect()
    }
}

/// Runs the new program on a folder with these files, and gives every state in which a
/// crash could have left it. The first one is the start, the last one the end.
pub fn crash_states(t: &T, start: &Files, args: &[&str], stdin: &[u8], clock: Option<&Clock>) -> Result<Vec<Crash>, String> {
    let dir = t.store_of(start);
    let trace = t.path("trace");
    let mut cmd = t.new_bin(&dir).stdin(stdin).trace(&trace);
    if let Some(c) = clock {
        cmd = cmd.clock(c);
    }
    let out = cmd.run(args);
    out.no_crash(&format!("`{}`", args.join(" ")))?;
    let events = parse(&std::fs::read(&trace).unwrap_or_default());
    let mut disk = Disk::new(start);
    let mut states = vec![];
    let mut seen = BTreeSet::new();
    let mut said = vec![];
    let mut add = |files: Files, out: &[u8], when: String| {
        if seen.insert((files.clone(), out.to_vec())) {
            states.push(Crash { files, out: out.to_vec(), when });
        }
    };
    add(start.clone(), b"", "before the first change".into());
    for (i, e) in events.iter().enumerate() {
        if e.kind == b'a' {
            said.extend(&e.p);
        }
        // A write can stop in the middle.
        if e.kind == b'w' {
            for n in [1, e.p.len() / 2, e.p.len().saturating_sub(1)] {
                if n > 0 && n < e.p.len() {
                    let mut part = disk.view(false, false);
                    let Some(Open::File(f)) = disk.open.get(&e.a) else { continue };
                    let mut data = disk.files[*f].0.clone();
                    let end = (e.b as usize + n).max(data.len());
                    data.resize(end, 0);
                    data[e.b as usize..e.b as usize + n].copy_from_slice(&e.p[..n]);
                    for (name, _) in disk.names.iter().filter(|(name, file)| *file == f && *name != "lock") {
                        part.insert(name.clone(), data.clone());
                    }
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
    if disk.view(false, false) != read_files(&dir) {
        // It changes files in a way that the shim doesn't see. Then only kill it for real.
        eprintln!("note: {:?}: the recording is not complete, so crashes are only tried with kill -9", t.dir.file_name().unwrap());
        return killed_states(t, start, args, stdin, clock);
    }
    t.drop_dir(&dir);
    Ok(states)
}

fn killed_states(t: &T, start: &Files, args: &[&str], stdin: &[u8], clock: Option<&Clock>) -> Result<Vec<Crash>, String> {
    let mut states = vec![];
    for n in 1.. {
        let dir = t.store_of(start);
        let mut cmd = t.new_bin(&dir).stdin(stdin).fail(format!("{n}:kill"));
        if let Some(c) = clock {
            cmd = cmd.clock(c);
        }
        let out = cmd.run(args);
        let done = out.signal != Some(9);
        states.push(Crash { files: read_files(&dir), out: out.out, when: format!("killed before change {n}") });
        t.drop_dir(&dir);
        if done || n > 2000 {
            break;
        }
    }
    Ok(states)
}
