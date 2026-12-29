//! Example tests for `Store::backup` and `Store::is_fine`. Rules S22 to S26, and S7 for two disks.
use minikv::codec::{encode_frame, encode_record, Op, Record};
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use std::io;
use testkit::{Rng, SimClock, SimDisk};

const FILES: [&str; 4] = ["wal", "wal.synced", "snapshot", "store.tmp"];
const NOON: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;
type Pairs = Vec<(Vec<u8>, Vec<u8>)>;

fn open(disk: &SimDisk) -> Store<SimDisk> {
    Store::open(disk.clone()).unwrap()
}

/// `k1 v1` to `k10 v10`, with a compaction after the fifth, and the last one never synced.
fn ten_writes() -> (SimDisk, Store<SimDisk>) {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    for i in 1..=10 {
        s.put(format!("k{i}").as_bytes(), format!("v{i}").as_bytes()).unwrap();
        match i {
            5 => s.compact().unwrap(),
            9 => s.sync().unwrap(),
            _ => {}
        }
    }
    (disk, s)
}

fn first(writes: u64) -> Pairs {
    let mut pairs: Pairs = (1..=writes).map(|i| (format!("k{i}").into(), format!("v{i}").into())).collect();
    pairs.sort();
    pairs
}

fn files(disk: &SimDisk) -> Vec<(String, Vec<u8>)> {
    disk.file_names().into_iter().map(|name| (name.clone(), disk.file(&name).unwrap())).collect()
}

fn change(disk: &SimDisk, name: &str, change: impl FnOnce(&mut Vec<u8>)) {
    let mut bytes = disk.file(name).unwrap();
    change(&mut bytes);
    disk.set_file(name, bytes);
}

// rule: S22 v1, S23 v1
#[test]
fn s22_the_copy_has_the_same_writes_and_goes_on_by_itself() {
    let (disk, mut s) = ten_writes();
    let (before, other) = (files(&disk), SimDisk::new());
    assert_eq!(s.backup(&mut other.clone()).unwrap(), 10);
    assert_eq!(files(&disk), before, "S22: the first store changed");
    other.crash_losing_all();
    assert!(Store::is_fine(&other).unwrap());
    let mut copy = Store::open(other.clone()).expect("S23: the copy is gone after a power cut");
    assert_eq!((copy.last_seq(), copy.scan(b"", None)), (10, first(10)));

    assert_eq!(copy.put(b"only here", b"1").unwrap(), 11);
    assert_eq!(s.put(b"only there", b"1").unwrap(), 11);
    assert_eq!((s.get(b"only here"), copy.get(b"only there")), (None, None));
    copy.sync().unwrap();
    drop(copy);
    other.crash_losing_all();
    assert_eq!(open(&other).last_seq(), 11);
}

/// Like every file name that isn't a store's: a `lock` on the other disk is in nobody's way.
// rule: S22 v1, S24 v1
#[test]
fn s22_a_store_without_writes_and_one_without_pairs() {
    let other = SimDisk::with_file("lock", vec![]);
    assert_eq!(open(&SimDisk::new()).backup(&mut other.clone()).unwrap(), 0);
    let mut copy = open(&other);
    assert_eq!((copy.last_seq(), copy.scan(b"", None)), (0, vec![]));
    assert_eq!(copy.put(b"a", b"1").unwrap(), 1);

    let mut s = open(&SimDisk::new());
    s.put(b"a", b"1").unwrap();
    s.delete(b"a").unwrap();
    let other = SimDisk::new();
    assert_eq!(s.backup(&mut other.clone()).unwrap(), 2);
    assert_eq!(open(&other).last_seq(), 2);
}

/// The second criterion of change 47, with what else must not be in the files.
// rule: S22 v1
#[test]
fn s22_a_key_ends_in_the_copy_at_the_same_moment() {
    let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
    let mut s = Store::open_with_clock(disk, clock.for_store()).unwrap();
    s.put_ttl(b"session", b"anna", 1800).unwrap();
    s.put_ttl(b"brief", b"secret", 600).unwrap();
    s.put(b"milk", b"replaced").unwrap();
    s.put(b"milk", b"3").unwrap();
    s.put(b"eggs", b"12").unwrap();
    s.delete(b"eggs").unwrap();
    clock.wait(10 * MINUTE);
    let other = SimDisk::new();
    assert_eq!(s.backup(&mut other.clone()).unwrap(), 6);
    for (name, bytes) in files(&other) {
        for gone in ["brief", "secret", "replaced", "eggs"] {
            assert!(!bytes.windows(gone.len()).any(|w| w == gone.as_bytes()), "S22: {gone} is in {name}");
        }
    }
    let copy = Store::open_with_clock(other, clock.for_store()).unwrap();
    clock.set(NOON + 30 * MINUTE - 1);
    assert_eq!((copy.get(b"session"), copy.get(b"milk")), (Some(&b"anna"[..]), Some(&b"3"[..])));
    clock.wait(1);
    assert_eq!(copy.get(b"session"), None);
}

/// What `open` may find where a backup was stopped.
fn check_stopped(other: &SimDisk, why: &str) {
    let empty = FILES.iter().all(|name| other.file(name).is_none());
    match Store::open(other.fork()) {
        Err(Error::Corrupt(_)) => {}
        Ok(s) if s.last_seq() == 10 => assert_eq!(s.scan(b"", None), first(10), "S23: {why}"),
        Ok(s) => assert!(empty && s.last_seq() == 0, "S23: {why}: a half copy opens with {} writes", s.last_seq()),
        Err(e) => panic!("S23: {why}: {e:?}"),
    }
}

// rule: S7 v2, S22 v1, S23 v1
#[test]
fn s23_stopped_at_each_disk_call() {
    let mut stopped = 0;
    for call in 0.. {
        let (disk, mut s) = ten_writes();
        let before = files(&disk);
        let failing = SimDisk::new();
        failing.error_after(call);
        let result = s.backup(&mut failing.clone());
        failing.clear_fault();
        check_stopped(&failing, &format!("call {call} failed"));
        for seed in 0..30 {
            let (failed, cut) = (failing.fork(), SimDisk::new());
            failed.crash(&mut Rng::new(seed));
            check_stopped(&failed, &format!("call {call} failed, then a power cut, seed {seed}"));
            cut.power_off_after(call);
            assert_eq!(s.backup(&mut cut.clone()).is_ok(), result.is_ok());
            cut.crash(&mut Rng::new(seed));
            check_stopped(&cut, &format!("the power went at call {call}, seed {seed}"));
        }
        assert_eq!(files(&disk), before, "S22: call {call}");
        assert_eq!(s.put(b"next", b"1").expect("S7: the other disk stopped this store"), 11);
        s.sync().unwrap();
        match result {
            Ok(_) => break,
            Err(e) => assert!(matches!(e, Error::Io(_)), "call {call}: {e:?}"),
        }
        stopped += 1;
    }
    assert!(stopped >= 6, "only {stopped} calls");
}

// rule: S7 v2
#[test]
fn s7_a_store_whose_own_disk_failed_makes_no_copy() {
    let (disk, mut s) = ten_writes();
    disk.error_after(0);
    assert!(s.sync().is_err());
    let other = SimDisk::new();
    assert!(matches!(s.backup(&mut other.clone()), Err(Error::Poisoned)));
    assert_eq!(other.file_names(), Vec::<String>::new());
}

// rule: S24 v1
#[test]
fn s24_a_disk_with_a_file_of_a_store_stays_as_it_is() {
    let (disk, s) = ten_writes();
    for name in FILES {
        // Empty ones count too.
        let other = SimDisk::with_file(name, vec![]);
        let changes = other.changes_done();
        assert!(matches!(s.backup(&mut other.clone()), Err(Error::Invalid(_))), "S24: {name}");
        assert_eq!((other.changes_done(), other.file_names()), (changes, vec![name.to_string()]));
    }
    let before = files(&disk);
    assert!(matches!(s.backup(&mut disk.clone()), Err(Error::Invalid(_))));
    assert_eq!(files(&disk), before);
}

// rule: S25 v2
#[test]
fn s25_fine_is_what_repair_leaves_alone() {
    let (disk, s) = ten_writes();
    drop(s);
    let spoiled = |name: &str, how: fn(&mut Vec<u8>)| {
        let spoiled = disk.fork();
        change(&spoiled, name, how);
        spoiled
    };
    let cases = [
        ("a synced write", false, spoiled("wal", |b| b[20] ^= 1)),
        ("the end, which was never synced", false, spoiled("wal", |b| *b.last_mut().unwrap() ^= 1)),
        ("half a write at the end", false, spoiled("wal", |b| b.extend([9; 5]))),
        ("the snapshot", false, spoiled("snapshot", |b| b[20] ^= 1)),
        ("behind the snapshot", false, spoiled("snapshot", |b| b.push(0))),
        ("the end of the note", false, spoiled("wal.synced", |b| b.truncate(b.len() - 1))),
        ("nothing, but a write isn't synced", true, disk.fork()),
        ("nothing, and a stopped program left a file", true, {
            let left = disk.fork();
            left.set_file("store.tmp", vec![1, 2, 3]);
            left
        }),
        ("no store at all", false, SimDisk::new()),
        ("no store, but files that aren't its own", false, {
            let disk = SimDisk::with_file("lock", vec![]);
            disk.set_file("store.tmp", vec![1, 2, 3]);
            disk
        }),
    ];
    for (what, fine, disk) in cases {
        let before = (files(&disk), disk.changes_done());
        assert_eq!(Store::is_fine(&disk).unwrap(), fine, "S25: {what}");
        assert_eq!((files(&disk), disk.changes_done()), before, "S25: {what}: something changed");
        if disk.file("wal").is_some() {
            assert_eq!(Store::repair(disk.clone()).unwrap().1.is_none(), fine, "S25: {what}: repair says something else");
            assert!(Store::is_fine(&disk).unwrap(), "S25: {what}: after repair");
        }
    }
}

type Lie = Box<dyn Fn(&str, Option<Vec<u8>>) -> io::Result<Option<Vec<u8>>>>;

/// Takes everything, but gives back what `lie` makes of it once a file is there.
struct Liar(SimDisk, Lie);

impl Liar {
    fn new(lie: impl Fn(&str, Option<Vec<u8>>) -> io::Result<Option<Vec<u8>>> + 'static) -> Self {
        Liar(SimDisk::new(), Box::new(lie))
    }
    fn honest() -> Self {
        Self::new(|_, bytes| Ok(bytes))
    }
}

impl Disk for Liar {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        match self.0.read(name)? {
            None => Ok(None),
            there => (self.1)(name, there),
        }
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        self.0.append(name, data)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.0.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.0.sync(name)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.0.rename(from, to)
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.0.remove(name)
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        self.0.sync_dir()
    }
}

/// Changes what is read of this one file.
fn lie_about(file: &'static str, lie: impl Fn(Vec<u8>) -> Option<Vec<u8>> + 'static) -> Liar {
    Liar::new(move |name, bytes| Ok(if name == file { bytes.and_then(&lie) } else { bytes }))
}

// rule: S26 v1
#[test]
fn s26_a_copy_that_reads_back_wrong_is_an_error() {
    for writes in [0, 3] {
        let mut s = Store::open(Liar::honest()).unwrap();
        for i in 0..writes {
            s.put(&[b'a' + i], b"value").unwrap();
        }
        assert_eq!(s.backup(&mut Liar::honest()).unwrap(), u64::from(writes));
        let refused = |what: &str, mut other: Liar| {
            let result = s.backup(&mut other);
            assert!(matches!(result, Err(Error::Corrupt(_))), "S26: {writes} writes, {what}: {result:?}");
        };
        let mut lengths = Vec::new();
        for file in ["wal", "wal.synced", "snapshot"] {
            refused(&format!("{file} is missing"), lie_about(file, |_| None));
            refused(&format!("{file} has one byte more"), lie_about(file, |b| Some([b, vec![7]].concat())));
            let copy = SimDisk::new();
            s.backup(&mut Liar(copy.clone(), Box::new(|_, bytes| Ok(bytes)))).unwrap();
            lengths.push((file, copy.file(file).unwrap().len()));
        }
        for (file, len) in lengths {
            for at in 0..len {
                refused(&format!("byte {at} of {file} is changed"), lie_about(file, move |mut b| {
                    b[at] ^= 1;
                    Some(b)
                }));
                refused(&format!("{file} has only {at} bytes"), lie_about(file, move |b| Some(b[..at].to_vec())));
            }
        }
        let mut broken = Liar::new(|name, bytes| if name == "snapshot" { Err(io::Error::other("a bad sector")) } else { Ok(bytes) });
        assert!(matches!(s.backup(&mut broken), Err(Error::Io(_))), "S26");
    }
}

/// Whole files with right checksums, but not of this store.
// rule: S26 v1
#[test]
fn s26_a_whole_store_with_something_else_in_it_is_an_error() {
    let clock = SimClock::at(NOON);
    let mut s = Store::open_with_clock(Liar::honest(), clock.for_store()).unwrap();
    s.put(b"milk", b"2").unwrap();
    s.put_ttl(b"session", b"anna", 60).unwrap();
    let ends = NOON + 60_000;
    let snapshot = |seq: u64, milk: &[u8], ends: Option<u64>| {
        let session = |key: Vec<u8>, value: Vec<u8>| match ends {
            Some(ends) => Op::PutUntil { key, value, ends },
            None => Op::Put { key, value },
        };
        let records = [vec![Op::Put { key: b"milk".to_vec(), value: milk.to_vec() }], vec![session(b"session".to_vec(), b"anna".to_vec())], vec![]];
        records.into_iter().flat_map(|ops| encode_frame(&encode_record(&Record { seq, ops }).unwrap()).unwrap()).collect::<Vec<u8>>()
    };
    let cases = [
        ("another value", snapshot(2, b"3", Some(ends)), 2u64),
        ("another moment", snapshot(2, b"2", Some(ends + 1)), 2),
        ("no moment", snapshot(2, b"2", None), 2),
        ("another number", snapshot(3, b"2", Some(ends)), 3),
    ];
    for (what, snapshot, seq) in cases {
        let note = encode_frame(&[seq.to_le_bytes(), seq.to_le_bytes()].concat()).unwrap();
        let mut other = Liar::new(move |name, bytes| {
            Ok(match name {
                "snapshot" => Some(snapshot.clone()),
                "wal.synced" => Some(note.clone()),
                _ => bytes,
            })
        });
        let result = s.backup(&mut other);
        assert!(matches!(result, Err(Error::Corrupt(_))), "S26: {what}: {result:?}");
    }
}
