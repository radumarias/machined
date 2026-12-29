//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person checks that each test says what its criterion says. No person did.
//!
//! Hidden tests for change 21, keys that end by themselves. An agent that writes none of the code made
//! them from the accepted page `human/changes/0021-expiry.md` and the contracts, before it saw any
//! code of the change. `c1` to `c9` in a name is the criterion. The others are cases that the
//! contract implies.
//!
//! They need only the standard library and `minikv`. The disk in memory is their own, so that no
//! change of the test kit can change what they check.

use minikv::codec::{decode_frame, decode_record, encode_record, CodecError, Op, Record, MAX_KEY, MAX_PAYLOAD};
use minikv::disk::Disk;
use minikv::store::{Error, Store, MAX_TTL};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

// --- a clock that a test moves ----------------------------------------------------------------

/// 12:00:00.250 on some day.
const NOON: u64 = 1_800_014_400_250;
const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

#[derive(Clone)]
struct Clock(Arc<AtomicU64>);

impl Clock {
    fn at(ms: u64) -> Self {
        Clock(Arc::new(AtomicU64::new(ms)))
    }
    fn set(&self, ms: u64) {
        self.0.store(ms, Ordering::SeqCst);
    }
    fn open(&self, disk: &MemDisk) -> Store<MemDisk> {
        self.try_open(disk).unwrap()
    }
    fn try_open(&self, disk: &MemDisk) -> Result<Store<MemDisk>, Error> {
        let now = self.0.clone();
        Store::open_with_clock(disk.clone(), Box::new(move || now.load(Ordering::SeqCst)))
    }
}

// --- a disk in memory that can lose power -----------------------------------------------------

#[derive(Clone, Default)]
struct File {
    now: Vec<u8>,
    synced: Vec<u8>,
}

#[derive(Default)]
struct Files {
    files: Vec<File>,
    names: BTreeMap<String, usize>,
    synced_names: BTreeMap<String, usize>,
    /// The power goes after this many changes. `None`: it stays.
    left: Option<usize>,
    changes: usize,
}

/// What a crash leaves of the changes that weren't synced.
#[derive(Clone, Copy, Debug)]
enum Crash {
    /// Nothing. The power went.
    LosesAll,
    /// The names are there, and half of what was added to a file.
    TearsTheEnd,
    /// Everything. Only the program died.
    KeepsAll,
}

#[derive(Clone, Default)]
struct MemDisk(Arc<Mutex<Files>>);

impl MemDisk {
    fn power_off_after(&self, changes: usize) {
        self.0.lock().unwrap().left = Some(changes);
    }
    fn changes(&self) -> usize {
        self.0.lock().unwrap().changes
    }
    /// A disk of its own, as this one is after the crash.
    fn after(&self, crash: Crash) -> MemDisk {
        let old = self.0.lock().unwrap();
        let names = if matches!(crash, Crash::LosesAll) { old.synced_names.clone() } else { old.names.clone() };
        let files = old.files.iter().map(|f| survivor(f, crash)).collect();
        MemDisk(Arc::new(Mutex::new(Files { files, synced_names: names.clone(), names, left: None, changes: 0 })))
    }
    fn with(files: &[(&str, &[u8])]) -> MemDisk {
        let mut disk = MemDisk::default();
        for (name, data) in files {
            disk.append(name, data).unwrap();
            disk.sync(name).unwrap();
        }
        disk.sync_dir().unwrap();
        disk
    }
    /// Every file with its bytes.
    fn all(&self) -> BTreeMap<String, Vec<u8>> {
        let d = self.0.lock().unwrap();
        d.names.iter().map(|(name, i)| (name.clone(), d.files[*i].now.clone())).collect()
    }
    fn holds(&self, text: &str) -> bool {
        self.all().iter().any(|(name, data)| has(name.as_bytes(), text) || has(data, text))
    }
    fn change(&self, what: impl FnOnce(&mut Files) -> io::Result<()>) -> io::Result<()> {
        let mut d = self.0.lock().unwrap();
        if d.left == Some(0) {
            return Err(io::Error::other("the power is gone"));
        }
        d.left = d.left.map(|n| n - 1);
        d.changes += 1;
        what(&mut d)
    }
}

fn survivor(f: &File, crash: Crash) -> File {
    let kept = match crash {
        Crash::LosesAll => f.synced.clone(),
        Crash::KeepsAll => f.now.clone(),
        Crash::TearsTheEnd if f.now.starts_with(&f.synced) => f.now[..f.now.len().midpoint(f.synced.len())].to_vec(),
        Crash::TearsTheEnd => f.synced.clone(),
    };
    File { now: kept.clone(), synced: kept }
}

fn has(data: &[u8], text: &str) -> bool {
    data.windows(text.len()).any(|w| w == text.as_bytes())
}

fn missing() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

impl Files {
    fn file(&mut self, name: &str) -> io::Result<&mut File> {
        let i = *self.names.get(name).ok_or_else(missing)?;
        Ok(&mut self.files[i])
    }
}

impl Disk for MemDisk {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let d = self.0.lock().unwrap();
        if d.left == Some(0) {
            return Err(io::Error::other("the power is gone"));
        }
        Ok(d.names.get(name).map(|i| d.files[*i].now.clone()))
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        self.change(|d| {
            if !d.names.contains_key(name) {
                d.names.insert(name.into(), d.files.len());
                d.files.push(File::default());
            }
            d.file(name)?.now.extend(data);
            Ok(())
        })
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.change(|d| {
            d.file(name)?.now.truncate(len as usize);
            Ok(())
        })
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.change(|d| {
            let f = d.file(name)?;
            f.synced = f.now.clone();
            Ok(())
        })
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.change(|d| {
            let i = d.names.remove(from).ok_or_else(missing)?;
            d.names.insert(to.into(), i);
            Ok(())
        })
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.change(|d| {
            d.names.remove(name);
            Ok(())
        })
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        self.change(|d| {
            d.synced_names = d.names.clone();
            Ok(())
        })
    }
}

// --- short words for the store ----------------------------------------------------------------

fn get(s: &Store<MemDisk>, key: &str) -> Option<String> {
    s.get(key.as_bytes()).map(|v| String::from_utf8(v.to_vec()).unwrap())
}

fn scan_from(s: &Store<MemDisk>, from: &str, to: Option<&str>) -> String {
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
    let pairs = s.scan(from.as_bytes(), to.map(str::as_bytes));
    pairs.iter().map(|(k, v)| format!("{}={}", text(k), text(v))).collect::<Vec<_>>().join(" ")
}

fn scan(s: &Store<MemDisk>) -> String {
    scan_from(s, "", None)
}

fn put(s: &mut Store<MemDisk>, key: &str, value: &str) -> u64 {
    s.put(key.as_bytes(), value.as_bytes()).unwrap()
}

fn put_ttl(s: &mut Store<MemDisk>, key: &str, value: &str, seconds: u64) -> u64 {
    s.put_ttl(key.as_bytes(), value.as_bytes(), seconds).unwrap()
}

fn op(key: &str, value: &str) -> Op {
    Op::Put { key: key.into(), value: value.into() }
}

fn op_until(key: &str, value: &str, ends: u64) -> Op {
    Op::PutUntil { key: key.into(), value: value.into(), ends }
}

fn some(value: &str) -> Option<String> {
    Some(value.into())
}

// --- S10: ends on time ------------------------------------------------------------------------

// rule: S10 v1
#[test]
fn s10_c2_to_the_millisecond() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "session", "anna", 1800);
    put(&mut s, "milk", "2");
    clock.set(NOON + 30 * MINUTE - 1);
    assert_eq!(get(&s, "session"), some("anna"));
    assert_eq!(scan(&s), "milk=2 session=anna");
    clock.set(NOON + 30 * MINUTE);
    assert_eq!(get(&s, "session"), None);
    assert_eq!(scan(&s), "milk=2");
    assert_eq!(s.last_seq(), 2);
}

// rule: S10 v1
#[test]
fn s10_a_part_of_a_scan_leaves_out_ended_keys_too() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    for (i, key) in ["a", "b", "c", "d", "e"].iter().enumerate() {
        put_ttl(&mut s, key, "1", if i % 2 == 0 { 10 } else { 20 });
    }
    clock.set(NOON + 10 * SECOND);
    assert_eq!(scan_from(&s, "a", Some("d")), "b=1");
    assert_eq!(scan_from(&s, "a", None), "b=1 d=1");
    assert_eq!(scan_from(&s, "c", Some("d")), "");
}

// rule: S10 v1, S2 v1
#[test]
fn s10_an_ended_key_can_be_deleted_and_written_again() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "a", "1", 1);
    clock.set(NOON + HOUR);
    assert_eq!(s.last_seq(), 1, "ending is no write");
    assert_eq!(s.delete(b"a").unwrap(), 2);
    assert_eq!(put_ttl(&mut s, "a", "2", 1), 3);
    clock.set(NOON + HOUR + 999);
    assert_eq!(get(&s, "a"), some("2"));
    clock.set(NOON + HOUR + 1000);
    assert_eq!(get(&s, "a"), None);
    assert_eq!(put(&mut s, "a", "3"), 4);
    assert_eq!(get(&s, "a"), some("3"));
}

// rule: S10 v1, S5 v1
#[test]
fn s10_a_list_names_the_moments_itself() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put(&mut s, "old", "1");
    let list = vec![
        op_until("soon", "1", NOON + 1),
        op_until("now", "1", NOON),
        op_until("old", "2", NOON - 1),
        op_until("zero", "1", 0),
        op_until("late", "1", u64::MAX),
        op("milk", "2"),
    ];
    assert_eq!(s.write(list).unwrap(), 2);
    assert_eq!(scan(&s), "late=1 milk=2 soon=1", "a moment that has passed: the key isn't there, and its old value neither");
    clock.set(NOON + 1);
    assert_eq!(scan(&s), "late=1 milk=2");
    s.sync().unwrap();
    clock.set(NOON + 2_000_000 * HOUR);
    let mut s = clock.open(&disk.after(Crash::LosesAll));
    assert_eq!((scan(&s), s.last_seq()), ("late=1 milk=2".into(), 2));
    s.compact().unwrap();
    assert_eq!(scan(&s), "late=1 milk=2");
}

// rule: S10 v1, S11 v1
#[test]
fn s10_inside_a_list_the_last_one_counts() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    let soon = NOON + SECOND;
    let list = vec![
        op_until("stays", "1", soon),
        op("stays", "2"),
        op("ends", "1"),
        op_until("ends", "2", soon),
        op_until("gone", "1", soon),
        Op::Delete { key: "gone".into() },
    ];
    s.write(list).unwrap();
    assert_eq!(scan(&s), "ends=2 stays=2");
    clock.set(soon);
    assert_eq!(scan(&s), "stays=2");
    s.sync().unwrap();
    assert_eq!(scan(&clock.open(&disk)), "stays=2");
}

// --- S11: the last write counts ---------------------------------------------------------------

/// What the store says now, after opening it again, and after a compaction and opening again.
fn three_ways(clock: &Clock, disk: &MemDisk, mut s: Store<MemDisk>, key: &str) -> [Option<String>; 3] {
    s.sync().unwrap();
    let first = get(&s, key);
    drop(s);
    let mut s = clock.open(&disk.after(Crash::LosesAll));
    let second = get(&s, key);
    s.compact().unwrap();
    let third = get(&clock.open(&s.into_disk().after(Crash::LosesAll)), key);
    [first, second, third]
}

// rule: S11 v1
#[test]
fn s11_c4_the_last_write_counts() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put(&mut s, "a", "1");
    put_ttl(&mut s, "a", "2", 10);
    clock.set(NOON + 10 * SECOND);
    assert_eq!(three_ways(&clock, &disk, s, "a"), [None, None, None]);

    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "b", "1", 10);
    put(&mut s, "b", "2");
    clock.set(NOON + HOUR);
    assert_eq!(three_ways(&clock, &disk, s, "b"), [some("2"), some("2"), some("2")]);
}

// rule: S11 v1
#[test]
fn s11_only_the_new_time_counts() {
    for (first, second) in [(10, 100), (100, 10)] {
        let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
        let mut s = clock.open(&disk);
        put_ttl(&mut s, "a", "1", first);
        clock.set(NOON + 5 * SECOND);
        put_ttl(&mut s, "a", "2", second);
        let end = NOON + 5 * SECOND + second * SECOND;
        clock.set(end - 1);
        assert_eq!(get(&s, "a"), some("2"), "{first} seconds, then {second}");
        clock.set(end);
        assert_eq!(three_ways(&clock, &disk, s, "a"), [None, None, None], "{first} seconds, then {second}");
    }
}

// rule: S11 v1, S8 v1
#[test]
fn s11_no_old_value_comes_back_from_a_compaction() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put(&mut s, "a", "1");
    put_ttl(&mut s, "b", "1", 5);
    s.compact().unwrap();
    put_ttl(&mut s, "a", "2", 10);
    put(&mut s, "b", "2");
    clock.set(NOON + 10 * SECOND);
    s.sync().unwrap();
    let mut s = clock.open(&disk.after(Crash::LosesAll));
    assert_eq!(scan(&s), "b=2");
    s.compact().unwrap();
    assert_eq!(scan(&clock.open(&disk.after(Crash::LosesAll))), "b=2");
}

// --- S12: the moment stays --------------------------------------------------------------------

// rule: S12 v1
#[test]
fn s12_c3_ten_minutes_left() {
    for compacted in [false, true] {
        let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
        let mut s = clock.open(&disk);
        put_ttl(&mut s, "session", "anna", 1800);
        s.sync().unwrap();
        clock.set(NOON + 20 * MINUTE);
        if compacted {
            s.compact().unwrap();
        }
        drop(s);
        let disk = disk.after(Crash::LosesAll);
        clock.set(NOON + 25 * MINUTE);
        let s = clock.open(&disk);
        assert_eq!(get(&s, "session"), some("anna"), "compacted: {compacted}");
        clock.set(NOON + 30 * MINUTE - 1);
        assert_eq!(get(&s, "session"), some("anna"), "compacted: {compacted}");
        clock.set(NOON + 30 * MINUTE);
        assert_eq!((get(&s, "session"), scan(&s)), (None, "".into()), "compacted: {compacted}");
        clock.set(NOON + 60 * MINUTE);
        let s = clock.open(&disk.after(Crash::LosesAll));
        assert_eq!((get(&s, "session"), s.last_seq()), (None, 1), "compacted: {compacted}");
    }
}

// rule: S12 v1, S8 v1
#[test]
fn s12_opening_and_compacting_again_and_again_moves_nothing() {
    let (mut disk, clock) = (MemDisk::default(), Clock::at(NOON));
    put_ttl(&mut clock.open(&disk), "a", "1", 100);
    for second in 1..10 {
        clock.set(NOON + second * 10 * SECOND + 7);
        let mut s = clock.open(&disk);
        s.compact().unwrap();
        disk = disk.after(Crash::LosesAll);
    }
    let s = clock.open(&disk);
    clock.set(NOON + 100 * SECOND - 1);
    assert_eq!(get(&s, "a"), some("1"));
    clock.set(NOON + 100 * SECOND);
    assert_eq!(get(&s, "a"), None);
}

/// The writes of `a_day`, with the moment each key ends, if it does.
const DAY: [(&str, &str, Option<u64>); 6] = [
    ("a", "old", None),
    ("a", "new", Some(NOON + 10 * SECOND)),
    ("b", "1", None),
    ("login", "x", Some(NOON + 30 * MINUTE)),
    ("b", "2", Some(NOON + 20 * SECOND + 40 * MINUTE)),
    ("c", "1", None),
];

/// What `scan` has to say when the first `p` writes are there.
fn state(p: u64, now: u64) -> String {
    let mut map = BTreeMap::new();
    for (key, value, ends) in &DAY[..p as usize] {
        map.insert(*key, (*value, *ends));
    }
    let there = map.iter().filter(|(_, (_, ends))| ends.is_none_or(|e| now < e));
    there.map(|(k, (v, _))| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
}

/// Runs until the power goes. `synced` is what was promised by then.
fn a_day(clock: &Clock, disk: &MemDisk, synced: &mut u64) -> Result<(), Error> {
    let mut s = clock.try_open(disk)?;
    s.put(b"a", b"old")?;
    s.put_ttl(b"a", b"new", 10)?;
    s.sync()?;
    *synced = 2;
    s.put(b"b", b"1")?;
    s.put_ttl(b"login", b"x", 1800)?;
    // `a` has ended, `login` hasn't.
    clock.set(NOON + 20 * SECOND);
    s.compact()?;
    *synced = 4;
    s.put_ttl(b"b", b"2", 2400)?;
    s.sync()?;
    *synced = 5;
    s.put(b"c", b"1")?;
    s.compact()?;
    *synced = 6;
    Ok(())
}

// rule: S12 v1, S3 v1, S4 v1, S8 v1, S11 v1
#[test]
fn s12_the_power_goes_at_every_single_moment() {
    let whole = MemDisk::default();
    a_day(&Clock::at(NOON), &whole, &mut 0).unwrap();
    for moment in 0..=whole.changes() {
        for crash in [Crash::LosesAll, Crash::TearsTheEnd, Crash::KeepsAll] {
            let (disk, clock, mut synced) = (MemDisk::default(), Clock::at(NOON), 0);
            disk.power_off_after(moment);
            let _ = a_day(&clock, &disk, &mut synced);
            let disk = disk.after(crash);
            for now in [20 * SECOND, 30 * MINUTE - 1, 30 * MINUTE, 40 * MINUTE + 20 * SECOND - 1, 40 * MINUTE + 20 * SECOND] {
                clock.set(NOON + now);
                let s = clock.try_open(&disk).unwrap_or_else(|e| panic!("moment {moment}, {crash:?}: {e}"));
                let p = s.last_seq();
                assert!(p >= synced, "moment {moment}, {crash:?}: {synced} writes were promised, {p} are there");
                assert_eq!(scan(&s), state(p, NOON + now), "moment {moment}, {crash:?}, {p} writes, {now} ms later");
            }
        }
    }
}

// --- S13: room comes back ---------------------------------------------------------------------

// rule: S13 v1
#[test]
fn s13_c5_room_comes_back() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "session", "anna-secret", 10);
    put(&mut s, "milk", "2");
    assert!(disk.holds("session") && disk.holds("anna-secret"), "the test looks in the wrong place");
    clock.set(NOON + 10 * SECOND);
    s.compact().unwrap();
    assert!(!disk.holds("session"), "the name is still there");
    assert!(!disk.holds("anna-secret"), "the value is still there");
    assert_eq!((get(&s, "milk"), s.last_seq()), (some("2"), 2));
    let s = clock.open(&disk.after(Crash::LosesAll));
    assert_eq!((scan(&s), s.last_seq()), ("milk=2".into(), 2));
}

// rule: S13 v1, S2 v1
#[test]
fn s13_also_when_an_earlier_compaction_had_kept_it_and_nothing_else_is_left() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "session", "anna-secret", 10);
    s.compact().unwrap();
    assert!(disk.holds("anna-secret"));
    assert_eq!(get(&s, "session"), some("anna-secret"));
    drop(s);
    clock.set(NOON + 10 * SECOND);
    let mut s = clock.open(&disk);
    s.compact().unwrap();
    assert!(!disk.holds("session") && !disk.holds("anna-secret"));
    let mut s = clock.open(&disk.after(Crash::LosesAll));
    assert_eq!((scan(&s), s.last_seq()), ("".into(), 1));
    assert_eq!(put(&mut s, "milk", "2"), 2, "the numbers go on");
}

// rule: S13 v1, S12 v1
#[test]
fn s13_what_a_compaction_took_stays_away_when_the_clock_is_corrected() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "short", "1", 10);
    put_ttl(&mut s, "long", "1", 7200);
    clock.set(NOON + HOUR);
    s.compact().unwrap();
    clock.set(NOON + SECOND);
    assert_eq!(scan(&s), "long=1");
    assert_eq!(scan(&clock.open(&disk)), "long=1");
}

// --- S14: a time that can't be ----------------------------------------------------------------

// rule: S14 v1
#[test]
fn s14_c6_a_time_that_cant_be() {
    assert_eq!(MAX_TTL, 1_000_000_000);
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put(&mut s, "milk", "2");
    s.sync().unwrap();
    let before = disk.all();
    for seconds in [0, 1_000_000_001, u64::MAX / 1000, u64::MAX / 1000 + 1, u64::MAX] {
        assert!(matches!(s.put_ttl(b"milk", b"3", seconds), Err(Error::Invalid(_))), "{seconds} seconds");
        assert_eq!((get(&s, "milk"), s.last_seq()), (some("2"), 1), "{seconds} seconds");
    }
    assert!(disk.all() == before, "a refused time changed a file");
    assert_eq!(put_ttl(&mut s, "milk", "3", 1_000_000_000), 2);
    clock.set(NOON + 1_000_000_000 * SECOND - 1);
    assert_eq!(get(&s, "milk"), some("3"));
    clock.set(NOON + 1_000_000_000 * SECOND);
    assert_eq!(get(&s, "milk"), None);
}

// rule: S14 v1, S11 v1
#[test]
fn s14_a_refused_write_leaves_the_old_time_alone() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "a", "1", 10);
    assert!(matches!(s.put_ttl(b"a", b"2", 0), Err(Error::Invalid(_))));
    assert!(matches!(s.put_ttl(b"", b"2", 5), Err(Error::Invalid(_))));
    assert!(matches!(s.put_ttl(&[b'k'; MAX_KEY + 1], b"2", 5), Err(Error::Invalid(_))));
    assert!(matches!(s.put_ttl(b"a", &vec![0; MAX_PAYLOAD], 5), Err(Error::Invalid(_))));
    clock.set(NOON + 10 * SECOND - 1);
    assert_eq!((get(&s, "a"), s.last_seq()), (some("1"), 1));
    clock.set(NOON + 10 * SECOND);
    assert_eq!(get(&s, "a"), None);
}

// --- S5, S6, S7: older rules hold for the new kind of write -------------------------------------

// rule: S5 v1
#[test]
fn s5_a_list_with_a_wrong_part_gives_nobody_a_time() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put(&mut s, "a", "1");
    assert!(matches!(s.write(vec![op_until("a", "2", NOON + 5), op_until("", "2", NOON + 5)]), Err(Error::Invalid(_))));
    clock.set(NOON + HOUR);
    assert_eq!((scan(&s), s.last_seq()), ("a=1".into(), 1));
    assert_eq!(s.write(vec![op_until("a", "2", NOON + HOUR + 5), op("b", "2")]).unwrap(), 2);
    clock.set(NOON + HOUR + 5);
    assert_eq!(scan(&s), "b=2");
}

// rule: S6 v1
#[test]
fn s6_a_damaged_time_is_reported() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "a", "1", 10);
    s.sync().unwrap();
    drop(s);
    let files = disk.all();
    assert!(!files["wal"].is_empty());
    clock.set(NOON + 10 * SECOND);
    assert_eq!(get(&clock.open(&disk), "a"), None, "without damage it opens, and the key has ended");
    for at in 0..files["wal"].len() {
        let mut hurt = files.clone();
        hurt.get_mut("wal").unwrap()[at] ^= 1;
        let hurt: Vec<(&str, &[u8])> = hurt.iter().map(|(n, d)| (n.as_str(), &d[..])).collect();
        assert!(matches!(clock.try_open(&MemDisk::with(&hurt)), Err(Error::Corrupt(_))), "byte {at}");
    }
}

// rule: S7 v2
#[test]
fn s7_after_a_failed_disk_put_ttl_is_refused() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "a", "1", 10);
    disk.power_off_after(0);
    assert!(matches!(s.put_ttl(b"b", b"1", 10), Err(Error::Io(_))));
    assert!(matches!(s.put_ttl(b"b", b"1", 10), Err(Error::Poisoned)));
    clock.set(NOON + 10 * SECOND);
    assert_eq!(get(&s, "a"), None, "reads go on, and so does the time");
}

// --- S15: old files ---------------------------------------------------------------------------

/// `put milk 2` and `del eggs`, one `load`, by the program from before this change.
const OLD_WAL: &str = "18000000d1f9ab2b0100000000000000010000000104006d696c6b0100000032130000004916d31e02000000000000000100000002040065676773";
const OLD_NOTE: &str = "10000000a83013ef000000000000000000000000000000001000000039a17b410100000000000000000000000000000010000000cb15b36802000000000000000000000000000000";
/// The same store after `compact`. The log is empty then.
const OLD_SNAPSHOT: &str = "18000000f950b5730200000000000000010000000104006d696c6b01000000320c0000000206a2a7020000000000000000000000";
const OLD_NOTE_COMPACTED: &str = "10000000b612962a02000000000000000200000000000000";

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

fn old_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![("wal", hex(OLD_WAL)), ("wal.synced", hex(OLD_NOTE))]
}

fn old_files_compacted() -> Vec<(&'static str, Vec<u8>)> {
    vec![("snapshot", hex(OLD_SNAPSHOT)), ("wal", vec![]), ("wal.synced", hex(OLD_NOTE_COMPACTED))]
}

// rule: S15 v1
#[test]
fn s15_c8_a_store_from_before_opens_and_keeps_its_keys() {
    for files in [old_files(), old_files_compacted()] {
        let files: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (*n, &d[..])).collect();
        let (disk, clock) = (MemDisk::with(&files), Clock::at(NOON + 100 * 365 * 24 * HOUR));
        let mut s = clock.open(&disk);
        assert_eq!((get(&s, "milk"), scan(&s), s.last_seq()), (some("2"), "milk=2".into(), 2));
        // The old key stays, also next to one that ends, and after a compaction.
        assert_eq!(put_ttl(&mut s, "tea", "hot", 1), 3);
        clock.set(NOON + 200 * 365 * 24 * HOUR);
        s.compact().unwrap();
        assert_eq!(scan(&clock.open(&disk.after(Crash::LosesAll))), "milk=2");
    }
}

// rule: S15 v1
#[test]
fn s15_c8_without_times_the_files_are_the_old_ones() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put(&mut s, "milk", "2");
    s.sync().unwrap();
    s.delete(b"eggs").unwrap();
    s.sync().unwrap();
    assert!(disk.all() == old_files().into_iter().map(|(n, d)| (n.to_string(), d)).collect(), "the log: {:?}", disk.all());
    s.compact().unwrap();
    let after: BTreeMap<_, _> = old_files_compacted().into_iter().map(|(n, d)| (n.to_string(), d)).collect();
    assert!(disk.all() == after, "after compact: {:?}", disk.all());
}

// rule: S15 v1
#[test]
fn s15_when_all_times_are_over_a_compaction_leaves_nothing_new_in_the_files() {
    let (disk, clock) = (MemDisk::default(), Clock::at(NOON));
    let mut s = clock.open(&disk);
    put_ttl(&mut s, "session", "anna", 10);
    put_ttl(&mut s, "b", "1", 1000);
    put(&mut s, "b", "2");
    clock.set(NOON + 10 * SECOND);
    s.compact().unwrap();
    assert_eq!(scan(&s), "b=2");
    let files = disk.all();
    assert!(files["wal"].is_empty());
    // The program from before keeps what `compact` made in this file.
    let mut rest = &files["snapshot"][..];
    while !rest.is_empty() {
        let (payload, used) = decode_frame(rest).unwrap();
        let ops = decode_record(payload).unwrap().ops;
        assert!(ops.iter().all(|op| matches!(op, Op::Put { .. })), "the older program can't read {ops:?}");
        rest = &rest[used..];
    }
}

// --- C1, C5, C6: the new kind of change as bytes ----------------------------------------------

// rule: C1 v1
#[test]
fn c1_the_documented_bytes_of_a_put_until() {
    let rec = Record { seq: 7, ops: vec![op_until("k", "vv", 0x0102_0304_0506_0708), op("x", "")] };
    let bytes = encode_record(&rec).unwrap();
    let layout = [
        &[7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0][..],
        &[3, 1, 0, b'k', 2, 0, 0, 0, b'v', b'v', 8, 7, 6, 5, 4, 3, 2, 1],
        &[1, 1, 0, b'x', 0, 0, 0, 0],
    ];
    assert_eq!(bytes, layout.concat());
    assert_eq!(decode_record(&bytes), Ok(rec));
}

// rule: C2 v1, C5 v1
#[test]
fn c5_a_cut_put_until_and_an_unknown_kind_are_corrupt() {
    let rec = Record { seq: 1, ops: vec![op_until("k", "v", u64::MAX)] };
    let bytes = encode_record(&rec).unwrap();
    assert_eq!(decode_record(&bytes), Ok(rec));
    for cut in 0..bytes.len() {
        assert_eq!(decode_record(&bytes[..cut]), Err(CodecError::Corrupt), "cut at {cut}");
    }
    for kind in [0, 4, 255] {
        let mut wrong = bytes.clone();
        wrong[12] = kind;
        assert_eq!(decode_record(&wrong), Err(CodecError::Corrupt), "kind {kind}");
    }
}

// rule: C6 v1
#[test]
fn c6_the_limits_count_the_moment_too() {
    let record = |key: usize, value: usize| Record { seq: 1, ops: vec![Op::PutUntil { key: vec![b'k'; key], value: vec![0; value], ends: 1 }] };
    // 12 bytes for the record, 1 + 2 + 1 for the kind and the key, 4 for the length, 8 for the moment.
    let most = MAX_PAYLOAD - 28;
    assert_eq!(encode_record(&record(1, most)).unwrap().len(), MAX_PAYLOAD);
    assert_eq!(encode_record(&record(1, most + 1)), Err(CodecError::TooLarge));
    assert_eq!(encode_record(&record(0, 1)), Err(CodecError::TooLarge));
    assert_eq!(encode_record(&record(MAX_KEY + 1, 1)), Err(CodecError::TooLarge));
}

// --- the real program -------------------------------------------------------------------------

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-hidden-expiry-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Dir(dir)
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_minikv"));
        c.arg(&self.0);
        c
    }
    fn run(&self, args: &[&str]) -> (i32, String) {
        said(self.cmd().args(args).output().unwrap())
    }
    /// What it printed, when it went well.
    fn ok(&self, args: &[&str]) -> String {
        let (code, out) = self.run(args);
        assert_eq!(code, 0, "{args:?}");
        out
    }
    fn load(&self, lines: &str) -> (i32, String) {
        let mut child = self.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        // It may have stopped before the last line.
        let _ = child.stdin.take().unwrap().write_all(lines.as_bytes());
        said(child.wait_with_output().unwrap())
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn said(out: Output) -> (i32, String) {
    (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
}

const NOTHING: (i32, String) = (1, String::new());

/// Runs `work`, which must see a key of `seconds` alive, and says when it began. A machine that was too
/// slow for that proves nothing, so it gets more tries, each in a folder of its own.
fn alive_within(name: &str, seconds: u64, work: impl Fn(&Dir) -> bool) -> (Dir, Instant) {
    for attempt in 0..5 {
        let (d, start) = (Dir::new(&format!("{name}-{attempt}")), Instant::now());
        let good = work(&d);
        if start.elapsed() < Duration::from_secs(seconds) {
            assert!(good, "{name}: the key isn't there, though its time isn't over");
            return (d, start);
        }
    }
    panic!("this machine is too slow for a key of {seconds} seconds");
}

/// Waits until `seconds` after now. Every write so far is older than that.
fn wait(seconds: u64) {
    sleep(Duration::from_secs(seconds));
}

// rule: S10 v1, E1 v1
#[test]
fn s10_c1_the_example_from_the_brief() {
    let (d, _) = alive_within("brief", 3, |d| {
        assert_eq!(d.ok(&["put", "session", "anna", "ttl", "3"]), "ok 1\n");
        d.run(&["get", "session"]) == (0, "anna\n".into())
    });
    wait(4);
    assert_eq!(d.run(&["get", "session"]), NOTHING);
    assert_eq!(d.ok(&["scan"]), "");
    assert_eq!(d.ok(&["put", "milk", "2"]), "ok 2\n");
}

// rule: S10 v1
#[test]
fn s10_c1_count_leaves_out_ended_keys() {
    let (d, _) = alive_within("count", 3, |d| {
        d.ok(&["put", "session", "anna", "ttl", "3"]);
        d.run(&["count"]) == (0, "1\n".into())
    });
    wait(4);
    assert_eq!(d.ok(&["count"]), "0\n");
    assert_eq!(d.ok(&["count", "sess"]), "0\n");
}

// rule: S13 v1
#[test]
fn s13_the_command_compact_makes_room_in_real_files() {
    let d = Dir::new("room");
    d.ok(&["put", "session", "anna-secret", "ttl", "1"]);
    d.ok(&["put", "milk", "2"]);
    wait(2);
    assert_eq!(d.ok(&["compact"]), "ok 2\n");
    for file in std::fs::read_dir(&d.0).unwrap() {
        let path = file.unwrap().path();
        let data = std::fs::read(&path).unwrap();
        assert!(!has(&data, "session") && !has(&data, "anna-secret"), "{path:?}");
    }
    assert_eq!(d.ok(&["scan"]), "milk\t2\n");
}

// rule: E1 v1, S12 v1
#[test]
fn e1_a_time_survives_kill_9() {
    let (d, _) = alive_within("kill", 4, |d| {
        let mut child = d.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.as_mut().unwrap().write_all(b"put a 1\nput a 2 ttl 4\n").unwrap();
        let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
        assert_eq!([answers.next(), answers.next()].map(|a| a.unwrap().unwrap()), ["ok 1", "ok 2"]);
        child.kill().unwrap();
        child.wait().unwrap();
        d.run(&["get", "a"]) == (0, "2\n".into())
    });
    wait(5);
    assert_eq!(d.run(&["get", "a"]), NOTHING);
}

// rule: S10 v1
#[test]
fn s10_in_load_the_time_starts_with_its_own_line() {
    let (d, start) = alive_within("lines", 6, |d| {
        let mut child = d.cmd().arg("load").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = child.stdin.take().unwrap();
        lines.write_all(b"put a 1 ttl 2\n").unwrap();
        let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
        assert_eq!(answers.next().unwrap().unwrap(), "ok 1");
        wait(3);
        lines.write_all(b"put b 1 ttl 3\n").unwrap();
        drop(lines);
        assert!(child.wait().unwrap().success());
        d.run(&["scan"]) == (0, "b\t1\n".into())
    });
    assert!(start.elapsed() >= Duration::from_secs(3));
    wait(4);
    assert_eq!(d.ok(&["scan"]), "");
}

// --- E5: which lines have a time --------------------------------------------------------------

// rule: E5 v2
#[test]
fn e5_c7_the_lines_of_load() {
    let d = Dir::new("load");
    let lines = "put session anna b ttl 1800\nput a ttl 5\nput b see ttl\nput c 5\n";
    assert_eq!(d.load(lines), (0, "ok 1\nok 2\nok 3\nok 4\n".into()));
    for (key, value) in [("session", "anna b\n"), ("a", "ttl 5\n"), ("b", "see ttl\n"), ("c", "5\n")] {
        assert_eq!(d.ok(&["get", key]), value);
    }
    wait(6);
    assert_eq!(d.ok(&["get", "a"]), "ttl 5\n", "this line has no time");
}

// rule: E5 v2
#[test]
fn e5_c7_a_value_in_quotes_is_kept() {
    let d = Dir::new("quotes");
    assert_eq!(d.ok(&["put", "note", "see ttl 5"]), "ok 1\n");
    assert_eq!(d.ok(&["get", "note"]), "see ttl 5\n");
    wait(6);
    assert_eq!(d.ok(&["get", "note"]), "see ttl 5\n");
}

// rule: E5 v2
#[test]
fn e5_c7_an_empty_value_can_have_a_time() {
    for by_load in [true, false] {
        let (d, _) = alive_within(&format!("empty-{by_load}"), 3, |d| {
            let said = if by_load { d.load("put session  ttl 3\n") } else { d.run(&["put", "session", "", "ttl", "3"]) };
            assert_eq!(said, (0, "ok 1\n".into()));
            d.run(&["get", "session"]) == (0, "\n".into())
        });
        wait(4);
        assert_eq!(d.run(&["get", "session"]), NOTHING);
    }
}

// rule: E5 v2
#[test]
fn e5_c7_only_the_exact_form_is_a_time() {
    let d = Dir::new("exact");
    assert_eq!(d.load("put session anna TTL 1800\n"), (0, "ok 1\n".into()));
    assert_eq!(d.ok(&["get", "session"]), "anna TTL 1800\n");
    assert_eq!(d.load("put a x ttl  1\nput b x ttl 1 \nput c x  TTL 1\n"), (0, "ok 2\nok 3\nok 4\n".into()));
    wait(2);
    assert_eq!(d.ok(&["scan"]), "a\tx ttl  1\nb\tx ttl 1 \nc\tx  TTL 1\nsession\tanna TTL 1800\n");
}

// rule: E5 v2
#[test]
fn e5_only_the_end_of_the_line_is_the_time() {
    let (d, _) = alive_within("twice", 3, |d| {
        assert_eq!(d.load("put a x ttl 1800 ttl 3\nput b ttl ttl 3\nput c x  ttl 3\n"), (0, "ok 1\nok 2\nok 3\n".into()));
        d.run(&["scan"]) == (0, "a\tx ttl 1800\nb\tttl\nc\tx \n".into())
    });
    wait(4);
    assert_eq!(d.ok(&["scan"]), "");
}

// rule: E5 v2
#[test]
fn e5_as_a_command_only_the_five_words_give_a_time() {
    let d = Dir::new("words");
    for args in [&["put", "a", "1", "ttl"][..], &["put", "a", "1", "TTL", "5"], &["put", "a", "1", "ttl", "5", "6"], &["put", "a", "1", "2", "ttl", "5"]] {
        assert_eq!(d.run(args), (2, String::new()), "{args:?}");
    }
    assert_eq!(d.ok(&["put", "a", "see ttl 5", "ttl", "1800"]), "ok 1\n");
    assert_eq!(d.ok(&["get", "a"]), "see ttl 5\n");
}

// --- E6: a time that isn't understood ---------------------------------------------------------

const WRONG: [&str; 9] = ["0", "-5", "+5", "1.5", "soon", "", "1000000001", "000", "18446744073709551617"];

// rule: E6 v1
#[test]
fn e6_c6_a_wrong_time_changes_nothing() {
    let d = Dir::new("wrong");
    d.ok(&["put", "milk", "2"]);
    for seconds in WRONG {
        assert_eq!(d.run(&["put", "milk", "3", "ttl", seconds]), (2, String::new()), "ttl {seconds:?}");
    }
    assert_eq!(d.ok(&["get", "milk"]), "2\n");
    assert_eq!(d.ok(&["put", "tea", "1", "ttl", "1000000000"]), "ok 2\n");
}

// rule: E6 v1
#[test]
fn e6_c6_zeros_in_front_dont_matter() {
    let (d, _) = alive_within("zeros", 3, |d| {
        assert_eq!(d.ok(&["put", "tea", "hot", "ttl", "0003"]), "ok 1\n");
        d.run(&["get", "tea"]) == (0, "hot\n".into())
    });
    wait(4);
    assert_eq!(d.run(&["get", "tea"]), NOTHING);
    // More digits than any number of the machine has, and still 60.
    assert_eq!(d.ok(&["put", "tea", "hot", "ttl", &format!("{}60", "0".repeat(40))]), "ok 2\n");
    assert_eq!(d.load("put tea hot ttl 0060\n"), (0, "ok 3\n".into()));
    assert_eq!(d.ok(&["get", "tea"]), "hot\n");
}

// rule: E6 v1
#[test]
fn e6_c7_a_wrong_time_stops_load() {
    let d = Dir::new("stops");
    d.load("put s 1\nput s 2\nput s 3\nput s 4\n");
    assert_eq!(d.load("put d 1\nput note see ttl below\nput e 1\n"), (2, "ok 5\n".into()));
    assert_eq!(d.ok(&["scan"]), "d\t1\ns\t4\n");
    for seconds in WRONG {
        assert_eq!(d.load(&format!("put note 1 ttl {seconds}\nput e 1\n")), (2, String::new()), "ttl {seconds:?}");
    }
    assert_eq!(d.ok(&["put", "f", "1"]), "ok 6\n");
}

// rule: E6 v1, E5 v2
#[test]
fn e6_a_line_without_the_seconds_stops_load() {
    // Decided by the person after the first version of this file: a space at the end, and no seconds after it.
    let d = Dir::new("cut-off");
    assert_eq!(d.load("put a 1\nput x 1 ttl \nput b 1\n"), (2, "ok 1\n".into()));
    assert_eq!(d.ok(&["scan"]), "a\t1\n");
    // Without that space there is no time in the line, and nothing to be wrong.
    assert_eq!(d.load("put x 1 ttl\n"), (0, "ok 2\n".into()));
    assert_eq!(d.ok(&["get", "x"]), "1 ttl\n");
}

// --- N6: a node refuses times -----------------------------------------------------------------

/// A node, alone or with others that don't run.
struct Lonely {
    process: Child,
    address: String,
    /// Goes after the process.
    _dir: Dir,
}

impl Lonely {
    fn start(name: &str, others: usize) -> Self {
        Self::on(Dir::new(name), others)
    }
    fn on(dir: Dir, others: usize) -> Self {
        let held: Vec<TcpListener> = (0..=others).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
        let addrs: Vec<String> = held.iter().map(|l| l.local_addr().unwrap().to_string()).collect();
        drop(held);
        let process = dir.cmd().args(["node", "0", &addrs.join(",")]).stdin(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let node = Lonely { process, address: addrs[0].clone(), _dir: dir };
        node.until("it answers", "status", |a| !a.is_empty());
        node
    }
    fn ask(&self, line: &str) -> String {
        self.try_ask(line).unwrap_or_else(|e| panic!("{line:?}: {e}"))
    }
    fn try_ask(&self, line: &str) -> io::Result<String> {
        let mut conn = TcpStream::connect(&self.address)?;
        conn.set_read_timeout(Some(Duration::from_secs(5)))?;
        conn.write_all(format!("{line}\n").as_bytes())?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer)?;
        Ok(answer.strip_suffix('\n').unwrap_or(&answer).into())
    }
    /// Asks again and again, for ten seconds.
    fn until(&self, what: &str, line: &str, good: impl Fn(&str) -> bool) -> String {
        let start = Instant::now();
        loop {
            match self.try_ask(line) {
                Ok(answer) if good(&answer) => return answer,
                answer => assert!(start.elapsed() < Duration::from_secs(10), "{what}: {line:?} gave {answer:?}"),
            }
            sleep(Duration::from_millis(20));
        }
    }
    fn write(&self, line: &str) {
        self.until("a node that takes writes", line, |a| a.starts_with("ok "));
    }
}

impl Drop for Lonely {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

// rule: N6 v1
#[test]
fn n6_c9_a_node_refuses_times() {
    let n = Lonely::start("node", 0);
    n.write("put milk 2");
    // All that is committed is in its store.
    let settled = |a: &str| a.split(' ').nth(2) == a.split(' ').nth(3);
    let before = n.until("it applied the write", "status", settled);
    assert_eq!(n.ask("put session anna ttl 1800"), "error");
    assert_eq!(n.ask("get session"), "none");
    for line in ["put session  ttl 1800", "put session anna b ttl 5", "put milk 3 ttl 0", "put milk 3 ttl 0060", "put milk 3 ttl 1000000001"] {
        assert_eq!(n.ask(line), "error", "{line:?}");
    }
    let huge = format!("put milk 3 ttl {}", "9".repeat(40));
    assert_eq!(n.ask(&huge), "error", "a whole number in digits, however long");
    assert_eq!((n.ask("get session"), n.ask("get milk")), ("none".into(), "value 2".into()));
    assert_eq!(n.ask("status"), before, "a refused line is no entry");
}

// rule: N6 v1
#[test]
fn n6_c9_all_other_lines_work_as_before() {
    let n = Lonely::start("others", 0);
    let values = ["see ttl below", "ttl 5", "see ttl", "anna TTL 1800", "anna ttl  1800", "anna ttl 1800 ", "anna ttl ", "anna ttl +5", "anna ttl 1.5", "anna ttl -5", "5"];
    for value in values {
        n.write(&format!("put note {value}"));
        n.until("the value", "get note", |a| a == format!("value {value}"));
    }
}

// rule: N6 v1
#[test]
fn n6_also_a_node_that_doesnt_lead_says_error() {
    let n = Lonely::start("follower", 2);
    assert_eq!(n.ask("put milk 2"), "retry", "this one can't lead");
    assert_eq!(n.ask("put session anna ttl 1800"), "error");
}

// rule: N6 v1
#[test]
fn n6_what_a_node_holds_already_stays() {
    // The folder of a node from before this change, stopped after `put note see ttl 5`.
    let files = [
        ("raft", "0a00000021dc35fb01010000000000000000310000001b1340f402010000000000000001000000000000000100000000000000010000000104006e6f7465090000007365652074746c2035"),
        ("raft.synced", "0800000091b0d97d000000000000000008000000c78647431200000000000000080000002a6e2e094b00000000000000"),
        ("wal", "20000000f9a3e6ec0100000000000000010000000104006e6f7465090000007365652074746c2035"),
        ("wal.synced", "10000000a83013ef00000000000000000000000000000000"),
    ];
    let dir = Dir::new("holds");
    std::fs::create_dir_all(&dir.0).unwrap();
    for (name, bytes) in files {
        std::fs::write(dir.0.join(name), hex(bytes)).unwrap();
    }
    let n = Lonely::on(dir, 0);
    n.write("put milk 2");
    assert_eq!(n.ask("get note"), "value see ttl 5");
    wait(6);
    assert_eq!(n.ask("get note"), "value see ttl 5");
}
