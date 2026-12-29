//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person writes these tests or checks them. No person wrote or approved them.
//!
//! Hidden tests for change 42, `repair` gives up less. A separate agent wrote them from the accepted
//! contract and its criteria, without reading the code of the store. The agent that wrote the code never
//! saw this file while it worked. That ended with the change: the file is part of the ordinary tests now,
//! open to everyone. It needs nothing but the standard library and `minikv`. Its simulated disk is its own, by
//! the rules in `human/contracts/disk.md`, and the same as in the hidden tests of change 22.
//!
//! A `cN` in a test's name is the number of its criterion. The others are cases that the contract implies.

use minikv::codec::{decode_frame, decode_record};
use minikv::disk::Disk;
use minikv::store::{Error, SetAside, Store};
use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::rc::Rc;

type Files = BTreeMap<String, Vec<u8>>;
type Pairs = Vec<(Vec<u8>, Vec<u8>)>;
/// What is done to a store, how, and what `repair` prints then.
type ChangeAgain = (&'static str, fn(&Dir, &Files), &'static str);
/// What is done to a folder, and how.
type ChangeSet = (&'static str, fn(&Dir));

const STORE_FILES: [&str; 4] = ["wal", "wal.synced", "snapshot", "store.tmp"];

// ---------------------------------------------------------------------------------------------
// The real program
// ---------------------------------------------------------------------------------------------

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-hidden-keeps-more-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Dir(dir)
    }
    /// The same ten writes with one `load`, so that the note has an entry for each.
    fn ten_writes_with_load(name: &str) -> Self {
        let d = Dir::new(name);
        let mut child = Command::new(env!("CARGO_BIN_EXE_minikv"))
            .arg(&d.0)
            .arg("load")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let lines: String = (1..=10).map(|i| format!("put k{i} v{i}\n")).collect();
        child.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
        d
    }
    /// The store of criterion 1, with these bytes behind the snapshot.
    fn with_more_in_snapshot(name: &str, more: impl FnOnce(&[u8]) -> Vec<u8>) -> Self {
        let d = Dir::compacted_after_five(name);
        d.change("snapshot", |s| s.extend(more(s)));
        assert_eq!(d.code(&["get", "k1"]), Some(3));
        d
    }
    /// What `get k1` says, asked on a copy of the folder, because a command may write the note anew.
    fn copy_gives_k1(&self) -> bool {
        let other = Dir(self.0.with_extension("copy"));
        let _ = std::fs::remove_dir_all(&other.0);
        std::fs::create_dir_all(&other.0).unwrap();
        self.files().iter().for_each(|(name, bytes)| std::fs::write(other.0.join(name), bytes).unwrap());
        text(&other.run(&["get", "k1"]).stdout) == "v1\n"
    }
    /// Another `repair` prints the same, says nothing on stderr and changes no file.
    fn is_fine_now(&self, last: u64) {
        let before = self.files();
        assert_eq!(self.repair(), (format!("ok {last}\n"), String::new()));
        assert_eq!(self.files(), before);
    }
    /// `k1` to `k5`, `compact`, `k6` to `k10`.
    fn compacted_after_five(name: &str) -> Self {
        let d = Dir::new(name);
        d.puts(1..=5);
        assert_eq!(d.ok(&["compact"]), "ok 5\n");
        d.puts(6..=10);
        d
    }
    fn puts(&self, writes: std::ops::RangeInclusive<u64>) {
        for i in writes {
            assert_eq!(self.ok(&["put", &format!("k{i}"), &format!("v{i}")]), format!("ok {i}\n"));
        }
    }
    fn run(&self, args: &[&str]) -> Output {
        minikv(&self.0, args)
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out.stderr));
        text(&out.stdout)
    }
    fn code(&self, args: &[&str]) -> Option<i32> {
        self.run(args).status.code()
    }
    /// Stdout and stderr of a `repair` that worked.
    fn repair(&self) -> (String, String) {
        let out = self.run(&["repair"]);
        assert_eq!(out.status.code(), Some(0), "repair: {}", text(&out.stderr));
        (text(&out.stdout), text(&out.stderr))
    }
    fn change(&self, name: &str, how: impl FnOnce(&mut Vec<u8>)) {
        change_file(&self.0.join(name), how);
    }
    fn files(&self) -> Files {
        files_in(&self.0)
    }
    /// `k1` to `k<last>` are there with their values, and nothing else is.
    fn holds_exactly(&self, last: u64) {
        let mut want: Vec<String> = (1..=last).map(|i| format!("k{i}\tv{i}\n")).collect();
        want.sort();
        assert_eq!(self.ok(&["scan"]), want.concat());
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn minikv(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_minikv")).arg(dir).args(args).stdin(Stdio::null()).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn change_file(path: &Path, how: impl FnOnce(&mut Vec<u8>)) {
    let mut bytes = std::fs::read(path).unwrap();
    how(&mut bytes);
    std::fs::write(path, bytes).unwrap();
}

/// Everything in a folder but `lock`.
fn files_in(dir: &Path) -> Files {
    let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    let named = entries.map(|p| (p.file_name().unwrap().to_str().unwrap().to_string(), std::fs::read(&p).unwrap()));
    named.filter(|(name, _)| name != "lock").collect()
}

fn store_files(files: &Files) -> Files {
    files.iter().filter(|(name, _)| STORE_FILES.contains(&name.as_str())).map(|(n, b)| (n.clone(), b.clone())).collect()
}

/// The files with `.damaged-<n>` at the end of their name.
fn aside(files: &Files) -> Files {
    files.iter().filter(|(name, _)| is_copy(name)).map(|(n, b)| (n.clone(), b.clone())).collect()
}

/// What has to be set aside: each file of the store, whole, with this number.
fn copies(before: &Files, number: u64) -> Files {
    store_files(before).into_iter().map(|(name, bytes)| (format!("{name}.damaged-{number}"), bytes)).collect()
}

/// Where each frame of a log starts, and where the last one ends.
fn frame_starts(wal: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    while let Ok((_, used)) = decode_frame(&wal[starts[starts.len() - 1]..]) {
        starts.push(starts[starts.len() - 1] + used);
    }
    starts
}

/// Changes a byte in the middle of write `seq` in a log, wherever it stands.
fn damage_write(seq: u64) -> impl Fn(&mut Vec<u8>) {
    move |wal| {
        let starts = frame_starts(wal);
        let is_it = |w: &&[usize]| {
            decode_frame(&wal[w[0]..]).is_ok_and(|(p, _)| decode_record(p).is_ok_and(|r| r.seq == seq))
        };
        let at = starts.windows(2).find(is_it).map(|w| (w[0] + w[1]) / 2);
        wal[at.unwrap_or_else(|| panic!("the log has no write {seq}"))] ^= 0x55;
    }
}

fn is_copy(name: &str) -> bool {
    name.rsplit_once(".damaged-").is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[allow(clippy::ptr_arg)]
fn damage_middle(bytes: &mut Vec<u8>) {
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
}

fn given_up(number: u64, writes: u64) -> String {
    let writes = if writes == 1 { "1 write was".to_string() } else { format!("{writes} writes were") };
    format!("minikv: files were set aside with the number {number}, and at least {writes} given up\n")
}

fn cant_tell(number: u64) -> String {
    format!("minikv: files were set aside with the number {number}, and minikv can't tell whether writes are missing\n")
}

// rule: S16 v2, S17 v3
#[test]
fn s16_c1_bytes_behind_the_snapshot_cost_no_write() {
    let mut chance = Chance(42);
    let random: Vec<u8> = (0..1000).map(|_| chance.below(256) as u8).collect();
    let ways: [(&str, Vec<u8>); 3] = [("one", vec![7]), ("random", random), ("again", vec![])];
    for (how, more) in ways {
        let more = |whole: &[u8]| if more.is_empty() { whole.to_vec() } else { more };
        let d = Dir::with_more_in_snapshot(&format!("c1-{how}"), more);
        let before = d.files();
        assert_eq!(d.repair(), ("ok 10\n".into(), cant_tell(1)), "{how}");
        assert_eq!(aside(&d.files()), copies(&before, 1), "S17: {how}");
        d.holds_exactly(10);
        d.is_fine_now(10);
        assert_eq!(d.ok(&["put", "a", "1"]), "ok 11\n");
        assert_eq!(d.ok(&["get", "a"]), "1\n");
        assert_eq!(d.ok(&["compact"]), "ok 11\n");
        assert_eq!(d.ok(&["get", "k1"]), "v1\n");
        assert_eq!(aside(&d.files()), copies(&before, 1), "S17: {how}: later");
    }
}

// rule: S16 v2, S20 v3
#[test]
fn s16_c2_and_damage_in_the_log_too() {
    let d = Dir::with_more_in_snapshot("c2", |_| vec![7]);
    d.change("wal", damage_write(8));
    let before = d.files();
    assert_eq!(d.repair(), ("ok 7\n".into(), given_up(1, 3)));
    d.holds_exactly(7);
    assert_eq!(aside(&d.files()), copies(&before, 1));
    assert_eq!(d.ok(&["put", "k8", "v8"]), "ok 8\n");
    d.holds_exactly(8);
}

// rule: S16 v2
#[test]
fn s16_c3_damage_in_the_snapshot_itself() {
    let ways: [fn(&mut Vec<u8>); 4] = [
        damage_middle,
        |s| s.truncate(s.len() - 1),
        // Nor does it help that a whole one or something else stands behind the damaged one.
        |s| {
            let whole = s.clone();
            damage_middle(s);
            s.extend(whole);
        },
        |s| {
            s.pop();
            s.extend([7; 9]);
        },
    ];
    for (n, how) in ways.into_iter().enumerate() {
        let d = Dir::compacted_after_five(&format!("c3-{n}"));
        d.change("snapshot", how);
        let before = d.files();
        assert_eq!(d.repair().0, "ok 0\n", "way {n}");
        assert_eq!(d.ok(&["scan"]), "", "way {n}");
        assert_eq!(aside(&d.files()), copies(&before, 1), "way {n}");
    }
}

/// One line: that files were set aside with this number, and that it may only have been a power cut.
/// The contract leaves the rest of the words open.
fn says_power_cut(stderr: &str, number: u64) {
    let start = format!("minikv: files were set aside with the number {number}");
    let rest = stderr.strip_prefix(&start).unwrap_or_else(|| panic!("S20: stderr is {stderr:?}"));
    assert!(!rest.starts_with(|c: char| c.is_ascii_digit()), "S20: {stderr:?}");
    assert!(stderr.ends_with('\n') && stderr.lines().count() == 1, "S20: {stderr:?}");
    assert!(rest.to_lowercase().contains("power cut"), "S20: no word of a power cut: {stderr:?}");
    assert!(rest.contains("can't tell whether writes are missing"), "S20: {stderr:?}");
}

/// The three ways in which criterion 4 breaks the note, and one in the middle of it.
fn broken_notes(name: &str) -> Vec<Dir> {
    let ways: [fn(&mut Vec<u8>); 4] =
        [|n| n[0] ^= 0x55, |n| n[9] ^= 0x55, |n| n.truncate(n.len() - 1), damage_middle];
    let broken = ways.into_iter().enumerate().map(|(n, how)| {
        let d = Dir::ten_writes_with_load(&format!("{name}-{n}"));
        d.change("wal.synced", how);
        assert!(d.copy_gives_k1(), "way {n}: the other commands refuse this store");
        d
    });
    broken.collect()
}

// rule: S17 v3, S18 v3
#[test]
fn s17_c4_a_damaged_note_is_set_aside() {
    for d in broken_notes("c4") {
        let before = d.files();
        assert_eq!(d.repair().0, "ok 10\n");
        assert_eq!(d.files().get("wal.synced.damaged-1"), before.get("wal.synced"));
        assert_eq!(aside(&d.files()), copies(&before, 1));
        d.is_fine_now(10);
        d.holds_exactly(10);
    }
}

// rule: S20 v3
#[test]
fn s20_c4_it_says_that_it_may_have_been_a_power_cut() {
    for d in broken_notes("c4-said") {
        says_power_cut(&d.repair().1, 1);
    }
}

/// The store of criterion 2, repaired, and its files from before that.
fn repaired_once(name: &str) -> (Dir, Files) {
    let d = Dir::with_more_in_snapshot(name, |_| vec![7]);
    d.change("wal", damage_write(8));
    let before = d.files();
    assert_eq!(d.repair().0, "ok 7\n");
    (d, before)
}

fn put_back(d: &Dir, files: &Files) {
    STORE_FILES.iter().for_each(|name| drop(std::fs::remove_file(d.0.join(name))));
    store_files(files).iter().for_each(|(name, bytes)| std::fs::write(d.0.join(name), bytes).unwrap());
}

// rule: S17 v3
#[test]
fn s17_c6_other_bytes_get_a_set_of_their_own() {
    let ways: [ChangeAgain; 3] = [
        ("write 6 damaged", |d, _| d.change("wal", damage_write(6)), "ok 5\n"),
        ("the damaged log put back", |d, old| std::fs::write(d.0.join("wal"), &old["wal"]).unwrap(), "ok 7\n"),
        (
            "the damaged log put back, no snapshot",
            |d, old| {
                std::fs::write(d.0.join("wal"), &old["wal"]).unwrap();
                std::fs::remove_file(d.0.join("snapshot")).unwrap();
            },
            "ok 0\n",
        ),
    ];
    for (n, (what, how, says)) in ways.into_iter().enumerate() {
        let (d, first) = repaired_once(&format!("c6-{n}"));
        how(&d, &first);
        let second = d.files();
        let (stdout, stderr) = d.repair();
        assert_eq!(stdout, says, "{what}");
        assert!(stderr.starts_with("minikv: files were set aside with the number 2, "), "{what}: {stderr}");
        let mut want = copies(&first, 1);
        want.extend(copies(&second, 2));
        assert_eq!(aside(&d.files()), want, "{what}");
    }
}

// rule: S17 v3, S20 v3
#[test]
fn s17_the_same_store_again_uses_the_set_that_is_there() {
    let (d, first) = repaired_once("same");
    put_back(&d, &first);
    assert_eq!(d.repair(), ("ok 7\n".into(), given_up(1, 3)));
    assert_eq!(aside(&d.files()), copies(&first, 1));

    // A second set for another damage. Then the first store comes back, and any earlier set counts.
    d.change("wal", damage_write(6));
    let second = d.files();
    assert_eq!(d.repair(), ("ok 5\n".into(), given_up(2, 2)));
    let mut want = copies(&first, 1);
    want.extend(copies(&second, 2));
    for (files, says) in [(&first, ("ok 7\n", given_up(1, 3))), (&second, ("ok 5\n", given_up(2, 2)))] {
        put_back(&d, files);
        assert_eq!(d.repair(), (says.0.into(), says.1));
        assert_eq!(aside(&d.files()), want);
    }
    // Somebody deletes the first set. The second one still counts.
    copies(&first, 1).keys().for_each(|name| std::fs::remove_file(d.0.join(name)).unwrap());
    put_back(&d, &second);
    assert_eq!(d.repair(), ("ok 5\n".into(), given_up(2, 2)));
    assert_eq!(aside(&d.files()), copies(&second, 2));
}

// rule: S17 v3
#[test]
fn s17_a_set_that_is_not_exactly_the_same_doesnt_count() {
    let ways: [ChangeSet; 5] = [
        ("one file more", |d| std::fs::write(d.0.join("store.tmp.damaged-1"), "x").unwrap()),
        ("one file less", |d| std::fs::remove_file(d.0.join("wal.synced.damaged-1")).unwrap()),
        ("without the damaged file", |d| std::fs::remove_file(d.0.join("wal.damaged-1")).unwrap()),
        ("another byte", |d| d.change("wal.synced.damaged-1", |b| *b.last_mut().unwrap() ^= 1)),
        ("cut short", |d| d.change("snapshot.damaged-1", |b| b.truncate(b.len() - 1))),
    ];
    for (n, (what, how)) in ways.into_iter().enumerate() {
        let (d, first) = repaired_once(&format!("not-same-{n}"));
        put_back(&d, &first);
        how(&d);
        let mut want = aside(&d.files());
        want.extend(copies(&first, 2));
        assert_eq!(d.repair(), ("ok 7\n".into(), given_up(2, 3)), "{what}");
        assert_eq!(aside(&d.files()), want, "{what}");
    }
    // The store has a file more than the set.
    let (d, first) = repaired_once("not-same-store");
    put_back(&d, &first);
    std::fs::write(d.0.join("store.tmp"), "left over").unwrap();
    let second = d.files();
    assert_eq!(d.repair(), ("ok 7\n".into(), given_up(2, 3)));
    let mut want = copies(&first, 1);
    want.extend(copies(&second, 2));
    assert_eq!(aside(&d.files()), want);
}

// ---------------------------------------------------------------------------------------------
// A disk that loses power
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

#[derive(Clone, Default)]
struct Inner {
    contents: Vec<Content>,
    names: Names,
    /// The names as they were after each change that isn't durable yet. The first is the durable state.
    history: Vec<Names>,
    calls: usize,
    fault: Option<(usize, Fault)>,
    off: bool,
    /// How many bytes all files together may have, and the most they ever had.
    room: Option<usize>,
    peak: usize,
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
    fn used(&self) -> usize {
        self.names.values().map(|id| self.contents[*id].now().len()).sum()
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
    /// The names that a power cut can't take away any more.
    fn durable_names(&self) -> Vec<String> {
        self.inner().history[0].keys().cloned().collect()
    }
    /// Whether a power cut now would leave every name as it is, for the same file.
    fn names_survive(&self) -> bool {
        let d = self.inner();
        d.history[0] == d.names
    }
    /// Only the process ended. The files are as it left them, durable or not.
    fn restart(self) -> Self {
        {
            let mut d = self.inner();
            d.fault = None;
            d.room = None;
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
        Ok(d.names.get(name).map(|id| d.contents[*id].now()))
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut d = self.inner();
        let mut result = d.call();
        // A failed append may have written a part, or made only the file.
        let mut written = if result.is_ok() { data } else { &data[..data.len() / 2] };
        let used = d.used();
        if let Some(free) = d.room.map(|room| room.saturating_sub(used)).filter(|free| *free < written.len()) {
            written = &written[..free];
            result = Err(io::Error::other("no space left"));
        }
        d.peak = d.peak.max(used + written.len());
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

const WRITES: u64 = 10;

/// Write number `n`: a key, and its value or a delete. Later writes change what earlier ones did.
fn nth(n: u64) -> (&'static [u8], Option<&'static [u8]>) {
    match n {
        1 => (b"a", Some(b"one")),
        2 => (b"b", Some(b"two")),
        3 => (b"a", Some(b"three, longer than before")),
        4 => (b"b", None),
        5 => (b"c", Some(b"")),
        6 => (b"b", Some(b"six")),
        7 => (b"a", None),
        8 => (b"d", Some(b"eight")),
        9 => (b"c", Some(b"nine")),
        10 => (b"nobody", None),
        _ => (b"later", Some(b"x")),
    }
}

/// The pairs after the first `p` writes.
fn pairs(p: u64) -> Pairs {
    let mut map = BTreeMap::new();
    for (key, value) in (1..=p).map(nth) {
        match value {
            Some(value) => drop(map.insert(key.to_vec(), value.to_vec())),
            None => drop(map.remove(key)),
        }
    }
    map.into_iter().collect()
}

fn write_nth(s: &mut Store<Sim>, n: u64) {
    let (key, value) = nth(n);
    let seq = match value {
        Some(value) => s.put(key, value),
        None => s.delete(key),
    };
    assert_eq!(seq.unwrap(), n);
}

fn is_exactly(s: &Store<Sim>, p: u64) -> bool {
    s.last_seq() == p && s.scan(b"", None) == pairs(p)
}

/// A store on a disk, and what is known about it.
#[derive(Clone)]
struct Case {
    what: String,
    files: Files,
    /// The number of the last write that a `sync` or a `compact` made safe.
    synced: u64,
    /// The `snapshot` files that are whole, with the last write in each.
    snapshots: Vec<(Vec<u8>, u64)>,
}

/// Ten writes: a compaction after write `compacted` if it isn't 0, and a sync after each write or none.
fn case(compacted: u64, sync: bool) -> Case {
    let disk = Sim::new();
    let mut s = Store::open(disk.clone()).unwrap();
    let (mut synced, mut snapshots) = (0, vec![]);
    for n in 1..=WRITES {
        write_nth(&mut s, n);
        if sync {
            s.sync().unwrap();
            synced = n;
        }
        if n == compacted {
            s.compact().unwrap();
            synced = n;
            snapshots.push((disk.files()["snapshot"].clone(), n));
        }
    }
    Case { what: format!("compacted after {compacted}, synced {sync}"), files: disk.files(), synced, snapshots }
}

/// Stores that a power cut in the middle of `compact` left behind, one for each moment.
fn cut_compactions(before: Case) -> Vec<Case> {
    let whole = Sim::with(&before.files);
    let mut s = Store::open(whole.clone()).unwrap();
    let start = whole.calls();
    s.compact().unwrap();
    let calls = whole.calls() - start;
    let mut snapshots = before.snapshots.clone();
    snapshots.push((whole.files()["snapshot"].clone(), WRITES));
    let mut cases = vec![];
    for at in 0..calls {
        let disk = Sim::with(&before.files);
        let mut s = Store::open(disk.clone()).unwrap();
        disk.fail_after(at, Fault::Power);
        assert!(s.compact().is_err());
        for (cut, chance) in [("all", None), ("some", Some(Chance(at as u64)))] {
            let files = disk.fork().power_cut(chance).files();
            let what = format!("{}, power cut at call {at} of a compaction, {cut} lost", before.what);
            cases.push(Case { what, files, synced: before.synced, snapshots: snapshots.clone() });
        }
    }
    cases
}

fn all_cases() -> Vec<Case> {
    let mut cases = vec![case(0, true), case(5, true), case(WRITES, true), case(0, false), case(5, false)];
    cases.extend(cut_compactions(case(0, true)));
    cases.extend(cut_compactions(case(5, true)));
    cases
}

impl Case {
    fn with(&self, how: &str, change: impl FnOnce(&mut Files)) -> Case {
        let mut case = self.clone();
        change(&mut case.files);
        case.what = format!("{}; {how}", self.what);
        case
    }
    /// S16, from the words of the contract: how many writes from the first one on can be read.
    fn readable(&self) -> u64 {
        let whole = |bytes: &Vec<u8>| self.snapshots.iter().find(|(good, _)| bytes.starts_with(good));
        let mut p = self.files.get("snapshot").and_then(whole).map_or(0, |(_, last)| *last);
        let wal = self.files.get("wal").map_or(&[][..], Vec::as_slice);
        for start in frame_starts(wal) {
            let Ok((payload, _)) = decode_frame(&wal[start..]) else { break };
            match decode_record(payload) {
                Ok(rec) if rec.seq <= p => {}
                Ok(rec) if rec.seq == p + 1 => p += 1,
                _ => break,
            }
        }
        p
    }
    /// Whether an entry of the note is damaged or only half there. Each entry is a frame.
    fn note_is_broken(&self) -> bool {
        self.files.get("wal.synced").is_some_and(|note| frame_starts(note).last() != Some(&note.len()))
    }
    /// S18: `open` takes it, nothing would be cut off, and the note is whole.
    fn is_fine(&self) -> bool {
        Store::open(Sim::with(&self.files)).is_ok() && !self.has_bad_end() && !self.note_is_broken()
    }
    /// Whether the log ends in something that is no whole write, so that a repair would cut it off.
    fn has_bad_end(&self) -> bool {
        self.files.get("wal").is_some_and(|wal| frame_starts(wal).last() != Some(&wal.len()))
    }
}

/// One of the store's files damaged in each way in turn: every byte, every length, gone, more at the end.
fn each_damage(case: &Case, mut check: impl FnMut(&Case, &str)) {
    for name in ["wal", "wal.synced", "snapshot"] {
        let Some(bytes) = case.files.get(name) else { continue };
        let changed = |how: String, new: Vec<u8>| case.with(&how, |f| drop(f.insert(name.into(), new)));
        for i in 0..bytes.len() {
            let mut new = bytes.clone();
            new[i] ^= 1 + (i % 255) as u8;
            check(&changed(format!("byte {i} of {name} damaged"), new), name);
            check(&changed(format!("{name} cut to {i} bytes"), bytes[..i].to_vec()), name);
        }
        let more = [&bytes[..], &[7; 5]].concat();
        check(&changed(format!("5 more bytes in {name}"), more), name);
        check(&changed(format!("{name} twice"), [&bytes[..], &bytes[..]].concat()), name);
        check(&case.with(&format!("{name} gone"), |f| drop(f.remove(name))), name);
    }
}

fn repaired(case: &Case) -> (Sim, Store<Sim>, Option<SetAside>) {
    let disk = Sim::with(&case.files);
    match Store::repair(disk.clone()) {
        Ok((store, set_aside)) => (disk, store, set_aside),
        Err(e) => panic!("{}: {e}", case.what),
    }
}

fn nothing_there(files: &Files) -> bool {
    !["wal", "wal.synced", "snapshot"].iter().any(|name| files.contains_key(*name))
}

/// Bytes that can stand behind a snapshot.
fn extras(case: &Case) -> Vec<(String, Vec<u8>)> {
    let whole = case.files["snapshot"].clone();
    let mut all: Vec<_> = (1..=whole.len()).map(|n| (format!("its first {n} bytes again"), whole[..n].to_vec())).collect();
    all.extend((1..whole.len()).map(|n| (format!("its bytes from {n} on"), whole[n..].to_vec())));
    all.extend((1..40).map(|n| (format!("{n} zeros"), vec![0; n])));
    let mut chance = Chance(7);
    all.extend((1..40).map(|n| (format!("{n} random bytes"), (0..n).map(|_| chance.below(256) as u8).collect())));
    // A newer compaction, and a log.
    for newer in [case_after_ten(), case_after_five()] {
        all.push(("another snapshot".into(), newer.files["snapshot"].clone()));
        all.push(("a log".into(), newer.files["wal"].clone()));
    }
    all
}

fn case_after_ten() -> Case {
    case(WRITES, true)
}

fn case_after_five() -> Case {
    case(5, true)
}

// rule: S16 v2, S2 v1, S4 v1
#[test]
fn s16_whatever_stands_behind_the_snapshot() {
    let log_and_snapshot = cut_compactions(case(0, true))
        .into_iter()
        .find(|c| c.files.contains_key("snapshot") && c.files.get("wal").is_some_and(|wal| !wal.is_empty()))
        .expect("a moment with both files");
    let damaged_log = case_after_five().with("write 8 damaged", |f| damage_write(8)(f.get_mut("wal").unwrap()));
    let empty = {
        let disk = Sim::new();
        let mut s = Store::open(disk.clone()).unwrap();
        write_nth(&mut s, 1);
        s.delete(b"a").unwrap();
        s.compact().unwrap();
        let files = disk.files();
        let snapshots = vec![(files["snapshot"].clone(), 2)];
        Case { what: "a snapshot without a pair".into(), files, synced: 2, snapshots }
    };
    for (base, p) in [(case_after_five(), 10), (case_after_ten(), 10), (damaged_log, 7), (log_and_snapshot, 10), (empty, 2)] {
        for (how, more) in extras(&base) {
            let case = base.with(&how, |f| f.get_mut("snapshot").unwrap().extend(more));
            let (disk, mut s, answer) = repaired(&case);
            assert_eq!(s.last_seq(), p, "S16: {}", case.what);
            assert!(p == 2 || is_exactly(&s, p), "S16: {}", case.what);
            assert_eq!(aside(&disk.files()), if answer.is_some() { copies(&case.files, 1) } else { Files::new() });
            assert_eq!(s.put(b"next", b"x").unwrap(), p + 1);
            s.sync().unwrap();
            drop(s);
            let s = Store::open(disk.clone().power_cut(None)).unwrap_or_else(|e| panic!("S16: {}: {e}", case.what));
            assert_eq!((s.last_seq(), s.get(b"next")), (p + 1, Some(&b"x"[..])), "S16: {}", case.what);
            drop(s);
            assert!(matches!(Store::repair(disk), Ok((_, None))), "S16: {}: still not fine", case.what);
        }
    }
}

// rule: S16 v2, S2 v1, S4 v1
#[test]
fn s16_any_damage_keeps_every_write_up_to_it() {
    for start in all_cases() {
        each_damage(&start, |case, _| {
            if nothing_there(&case.files) {
                return;
            }
            let p = case.readable();
            let (disk, mut s, _) = repaired(case);
            assert!(is_exactly(&s, p), "S16: {}: {p} writes can be read, the store has {}", case.what, s.last_seq());
            write_nth(&mut s, p + 1);
            s.sync().unwrap();
            drop(s);
            let s = Store::open(disk.power_cut(None)).unwrap_or_else(|e| panic!("{}: {e}", case.what));
            assert!(is_exactly(&s, p + 1), "S16: {}: a write after the repair is gone", case.what);
        });
    }
}

// rule: S17 v3, S18 v3
#[test]
fn s17_copies_are_made_exactly_when_the_store_is_not_fine() {
    for start in all_cases() {
        let check = |case: &Case, _: &str| {
            if nothing_there(&case.files) {
                return;
            }
            let (disk, _, set_aside) = repaired(case);
            if case.is_fine() {
                let opened = Sim::with(&case.files);
                drop(Store::open(opened.clone()));
                assert!(set_aside.is_none(), "S18: {}: it is fine, and files were set aside", case.what);
                assert_eq!(disk.files(), opened.files(), "S18: {}: not what `open` does", case.what);
                return;
            }
            assert_eq!(set_aside.map(|a| a.number), Some(1), "S17: {}", case.what);
            assert_eq!(aside(&disk.files()), copies(&case.files, 1), "S17: {}", case.what);
            // The next one finds a store that is fine.
            let after = disk.files();
            let (_, again) = Store::repair(disk.clone()).unwrap();
            assert!(again.is_none() && disk.files() == after, "S18: {}: the second time", case.what);
        };
        check(&start, "");
        each_damage(&start, check);
    }
}

// rule: S20 v3
#[test]
fn s20_the_answer_goes_by_the_note_as_it_was() {
    for start in all_cases() {
        each_damage(&start, |case, damaged| {
            if nothing_there(&case.files) {
                return;
            }
            let Some(answer) = repaired(case).2 else { return };
            let missing = case.synced.saturating_sub(case.readable());
            if damaged != "wal.synced" && !case.note_is_broken() {
                assert_eq!(answer.given_up, Some(missing).filter(|n| *n > 0), "S20: {}", case.what);
            } else {
                // How much of a broken note can still be read is the author's choice. It may not claim too much.
                assert!(answer.given_up.is_none_or(|n| 0 < n && n <= missing), "S20: {}: {answer:?}", case.what);
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Stopped halfway
// ---------------------------------------------------------------------------------------------

/// Damaged stores of the kinds that this change is about.
fn damaged_cases() -> Vec<Case> {
    let more = |f: &mut Files| f.get_mut("snapshot").unwrap().push(7);
    let note = |f: &mut Files| f.get_mut("wal.synced").unwrap()[4] ^= 0x55;
    vec![
        case(5, true).with("a byte behind the snapshot", more),
        case(5, true).with("a byte behind the snapshot, write 8 damaged", |f| {
            more(f);
            damage_write(8)(f.get_mut("wal").unwrap());
        }),
        case(5, true).with("the snapshot twice", |f| {
            let whole = f["snapshot"].clone();
            f.get_mut("snapshot").unwrap().extend(whole);
        }),
        case(0, true).with("note damaged", note),
        case(0, true).with("note cut", |f| {
            let note = f.get_mut("wal.synced").unwrap();
            note.truncate(note.len() - 1);
        }),
        case(5, true).with("note damaged, a byte behind the snapshot", |f| {
            more(f);
            note(f);
        }),
    ]
}

/// The name of the file that a copy was made from.
fn origin(copy: &str) -> &str {
    copy.split(".damaged-").next().unwrap()
}

/// Whether this is the name of `name`, `.damaged-` and a number.
fn is_copy_of(copy: &str, name: &str) -> bool {
    let number = copy.strip_prefix(name).and_then(|rest| rest.strip_prefix(".damaged-"));
    number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Every file of the store from before is there as a whole, under its old name or set aside.
fn nothing_lost(before: &Files, now: &Files, what: &str) {
    for (name, bytes) in store_files(before) {
        let kept = now.get(&name) == Some(&bytes)
            || now.iter().any(|(n, b)| *b == bytes && is_copy_of(n, &name));
        assert!(kept, "S19: {what}: {name} is lost");
    }
}

/// Every copy that wasn't there before has all the bytes of a file it can have been made from.
fn copies_are_whole(sources: &[&Files], now: &Files, what: &str) {
    for (copy, bytes) in aside(now) {
        let whole = sources.iter().any(|f| f.get(&copy) == Some(&bytes) || f.get(origin(&copy)) == Some(&bytes));
        assert!(whole, "S19: {what}: {copy} is not whole");
    }
}

fn after_a_stop(case: &Case, p: u64, disk: &Sim, what: &str) {
    let stopped = disk.files();
    nothing_lost(&case.files, &stopped, what);
    copies_are_whole(&[&case.files], &stopped, what);
    match Store::open(disk.fork()) {
        Ok(s) => assert!(is_exactly(&s, p), "S19: {what}: `open` gives {} writes, not {p}", s.last_seq()),
        Err(Error::Corrupt(_)) => {}
        Err(e) => panic!("S19: {what}: `open` says {e}"),
    }
    let (s, set_aside) = Store::repair(disk.clone()).unwrap_or_else(|e| panic!("S19: {what}: the next `repair` says {e}"));
    assert!(is_exactly(&s, p), "S19: {what}: the next `repair` gives {} writes, not {p}", s.last_seq());
    drop(s);
    for (copy, bytes) in aside(&stopped) {
        assert_eq!(disk.files().get(&copy), Some(&bytes), "S17: {what}: the next `repair` changed {copy}");
    }
    if set_aside.is_some() {
        finished(case, &stopped, p, disk, what);
        return;
    }
    // The first `repair` had done everything but was told that the disk failed. The next one found a
    // store that is fine (S18). It reports that, and makes sure that the names survive.
    assert!(disk.names_survive(), "S18: {what}: the next `repair` says ok, and a power cut can still take names back");
    let disk = disk.fork().power_cut(None);
    nothing_lost(&case.files, &disk.files(), what);
    copies_are_whole(&[&case.files, &stopped], &disk.files(), what);
    match Store::repair(disk) {
        Ok((s, _)) => assert!(is_exactly(&s, p), "S19: {what}: after one more power cut: {}", s.last_seq()),
        Err(e) => panic!("S19: {what}: after one more power cut `repair` says {e}"),
    }
}

/// `repair` returned. Also a power cut takes nothing back now.
fn finished(case: &Case, stopped: &Files, p: u64, disk: &Sim, what: &str) {
    for cut in [None, Some(Chance(3))] {
        let disk = disk.fork().power_cut(cut);
        nothing_lost(&case.files, &disk.files(), what);
        copies_are_whole(&[&case.files, stopped], &disk.files(), what);
        let s = Store::open(disk).unwrap_or_else(|e| panic!("S19: {what}: after `repair` and a power cut: {e}"));
        assert!(is_exactly(&s, p), "S19: {what}: a power cut after `repair` leaves {} writes", s.last_seq());
    }
}

/// The disk after a stop: only the process ended, or the power went and took more or less with it.
fn endings(disk: &Sim, fault: Fault, cuts: u64) -> Vec<(String, Sim)> {
    let mut all = vec![("everything unsynced lost".to_string(), disk.fork().power_cut(None))];
    all.extend((0..cuts).map(|n| (format!("power cut {n}"), disk.fork().power_cut(Some(Chance(n))))));
    if fault == Fault::Once {
        all.push(("only the process ended".into(), disk.fork().restart()));
    }
    all
}

/// How many disk calls a `repair` of this disk takes when nothing fails.
fn calls_of_repair(disk: &Sim) -> usize {
    let disk = disk.fork();
    let before = disk.calls();
    drop(Store::repair(disk.clone()).unwrap());
    disk.calls() - before
}

// rule: S19 v1
#[test]
fn s19_c5_a_stop_at_every_disk_call() {
    for case in damaged_cases() {
        let p = case.readable();
        let start = Sim::with(&case.files);
        for at in 0..calls_of_repair(&start) {
            for fault in [Fault::Power, Fault::Once] {
                let disk = start.fork();
                disk.fail_after(at, fault);
                let what = format!("{}: {fault:?} at call {at}", case.what);
                match Store::repair(disk.clone()) {
                    Ok((s, _)) => {
                        // It went on without that call. Then everything has to be right all the same.
                        assert!(is_exactly(&s, p), "S19: {what}");
                        drop(s);
                        finished(&case, &case.files, p, &disk, &what);
                    }
                    Err(Error::Io(_)) => {}
                    Err(e) => panic!("S19: {what}: `repair` says {e}"),
                }
                for (ending, disk) in endings(&disk, fault, 8) {
                    after_a_stop(&case, p, &disk, &format!("{what}, {ending}"));
                }
            }
        }
    }
}

// rule: S19 v1
#[test]
fn s19_a_second_stop_in_the_next_repair() {
    // The cases don't touch each other and run side by side.
    std::thread::scope(|all| {
        for case in damaged_cases() {
            all.spawn(move || stopped_twice(&case));
        }
    });
}

fn stopped_twice(case: &Case) {
    let p = case.readable();
    let start = Sim::with(&case.files);
    for (first, fault) in (0..calls_of_repair(&start)).flat_map(|at| [(at, Fault::Power), (at, Fault::Once)]) {
        let disk = start.fork();
        disk.fail_after(first, fault);
        drop(Store::repair(disk.clone()));
        let disk = if fault == Fault::Once { disk.restart() } else { disk.power_cut(None) };
        let middle = disk.files();
        for second in 0..calls_of_repair(&disk) {
            let disk = disk.fork();
            disk.fail_after(second, Fault::Power);
            drop(Store::repair(disk.clone()));
            let disk = disk.power_cut(Some(Chance(second as u64)));
            let what = format!("{}: {fault:?} at call {first}, then the power at call {second}", case.what);
            nothing_lost(&case.files, &disk.files(), &what);
            copies_are_whole(&[&case.files, &middle], &disk.files(), &what);
            match Store::open(disk.fork()) {
                Ok(s) => assert!(is_exactly(&s, p), "S19: {what}: `open` gives {}", s.last_seq()),
                Err(Error::Corrupt(_)) => {}
                Err(e) => panic!("S19: {what}: `open` says {e}"),
            }
            let (s, _) = Store::repair(disk).unwrap_or_else(|e| panic!("S19: {what}: the third says {e}"));
            assert!(is_exactly(&s, p), "S19: {what}: the third gives {}", s.last_seq());
        }
    }
}

/// Only files that `repair` may leave behind when it fails: the store's own, whole copies, unfinished ones.
fn only_known_names(before: &Files, now: &Files, what: &str) {
    for name in now.keys().filter(|name| !before.contains_key(*name)) {
        assert!(is_copy(name) || name.ends_with(".unfinished"), "S17: {what}: a new file {name}");
    }
}

/// The second try after a failed one, and what criterion 5 says about it.
fn second_try(case: &Case, disk: &Sim, what: &str) {
    let p = case.readable();
    let stopped = disk.files();
    only_known_names(&case.files, &stopped, what);
    nothing_lost(&case.files, &stopped, what);
    let untouched = store_files(&stopped) == store_files(&case.files);
    let all_there = copies(&case.files, 1).iter().all(|(name, bytes)| stopped.get(name) == Some(bytes));
    let (s, answer) = Store::repair(disk.clone()).unwrap_or_else(|e| panic!("S19: {what}: the second `repair`: {e}"));
    assert!(is_exactly(&s, p), "S19: {what}: {} writes", s.last_seq());
    drop(s);
    let now = disk.files();
    nothing_lost(&case.files, &now, what);
    if untouched && all_there {
        assert_eq!(answer.map(|a| a.number), Some(1), "S17: {what}: the number");
        assert_eq!(aside(&now), copies(&case.files, 1), "S17: {what}: the copies");
    }
}

// rule: S17 v3, S19 v1
#[test]
fn s17_c5_a_second_try_uses_the_copies_of_the_first() {
    let mut used = 0;
    for case in damaged_cases() {
        let start = Sim::with(&case.files);
        for at in 0..calls_of_repair(&start) {
            for fault in [Fault::Once, Fault::Power] {
                let disk = start.fork();
                disk.fail_after(at, fault);
                let what = format!("{}: {fault:?} at call {at}", case.what);
                if Store::repair(disk.clone()).is_ok() {
                    continue;
                }
                for (ending, disk) in endings(&disk, Fault::Once, 4) {
                    used += usize::from(aside(&disk.files()) == copies(&case.files, 1));
                    second_try(&case, &disk, &format!("{what}, {ending}"));
                }
            }
        }
    }
    assert!(used > 0, "no first try left a whole set, so this test shows nothing");
}

// rule: S17 v3
#[test]
fn s17_c5_after_a_full_disk_the_next_try_needs_no_more_room() {
    for case in damaged_cases() {
        let start = Sim::with(&case.files);
        let whole = start.fork();
        drop(Store::repair(whole.clone()).unwrap());
        let (least, enough) = (start.inner().used(), whole.inner().peak);
        let mut failed = 0;
        for room in least..enough {
            let disk = start.fork();
            let what = format!("{}: room for {room} bytes, then for {enough}", case.what);
            // It may fail more than once before somebody makes room.
            disk.inner().room = Some(room);
            if Store::repair(disk.clone()).is_ok() || Store::repair(disk.clone()).is_ok() {
                continue;
            }
            failed += 1;
            disk.inner().room = Some(enough);
            second_try(&case, &disk, &what);
        }
        assert!(failed > 0, "{}: the disk was never full, so this test shows nothing", case.what);
    }
}

// rule: S20 v3
#[test]
fn s20_an_error_after_files_were_set_aside_says_so() {
    for case in damaged_cases() {
        let start = Sim::with(&case.files);
        let copies = copies(&case.files, 1);
        let mut said = 0;
        for at in 0..calls_of_repair(&start) {
            let disk = start.fork();
            disk.fail_after(at, Fault::Once);
            let Err(e) = Store::repair(disk.clone()) else { continue };
            let message = e.to_string();
            let what = format!("{}: call {at}: the message is {message:?}", case.what);
            let safe = disk.durable_names();
            if copies.keys().all(|name| safe.contains(name)) {
                assert!(message.contains("files were set aside with the number 1"), "S20: {what}");
                assert!(message.ends_with("; run repair again") && !message.contains('\n'), "S20: {what}");
                said += 1;
            } else if !copies.keys().all(|name| disk.files().contains_key(name)) {
                assert!(!message.contains("were set aside"), "S20: {what}, and not all copies are there");
            }
        }
        assert!(said > 0, "{}: no error came after the copies, so this test shows nothing", case.what);
    }
}
