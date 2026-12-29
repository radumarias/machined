//! The store: a sorted map in memory, and on disk a log of every write since the last
//! compaction.
//!
//! | File | Holds |
//! |---|---|
//! | `wal` | one frame per write, each a `Record` |
//! | `snapshot` | the pairs at the last compaction, one `Record` each, then an empty `Record` with the last seq |
//! | `wal.synced` | one frame per sync: the last durable seq, and the seq the log starts after |
//! | `store.tmp` | the next version of one of the others, until it is renamed |
//! | `<name>.damaged-<n>` | one of these as it was before a repair. `repair` compares it with the store, and nothing else uses it |
//! | `<name>.unfinished` | what `repair` writes, until all of it is whole and gets its names |
//!
//! A key that ended stays in the map and in the files until the next `compact`. Until then
//! every read asks the clock (S10), so that nothing has to happen at the moment it ends.
//!
//! `wal.synced` is what makes S6 possible. A write torn by a crash (S3) and a synced write
//! that was damaged later (S6) can be the same bytes. Only a note, made durable after the
//! log was, tells whether that write was ever promised.

use crate::codec::{decode_frame, decode_record, encode_frame, encode_record, CodecError, Op, Record};
use crate::disk::Disk;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::ops::Bound;
use std::time::{SystemTime, UNIX_EPOCH};

const WAL: &str = "wal";
const SNAPSHOT: &str = "snapshot";
const SYNCED: &str = "wal.synced";
const TMP: &str = "store.tmp";
/// The files that a store can have.
const FILES: [&str; 4] = [WAL, SYNCED, SNAPSHOT, TMP];
/// How far `repair` looks for a set of copies behind the first free number. Somebody can have deleted some
/// in between, and a `Disk` can't list its files.
const FURTHER: u64 = 100;
/// A frame with two `u64`s.
const NOTE_LEN: usize = 24;

/// The most seconds a key can be given to live.
pub const MAX_TTL: u64 = 1_000_000_000;

type Map = BTreeMap<Vec<u8>, Value>;

#[derive(Debug, PartialEq)]
struct Value {
    bytes: Vec<u8>,
    /// The key is there while the clock shows less than this.
    ends: Option<u64>,
}

impl Value {
    // rule: S10 v1
    fn is_there(&self, now: impl FnOnce() -> u64) -> bool {
        self.ends.is_none_or(|ends| now() < ends)
    }
}

/// Milliseconds since the start of 1970.
struct Clock(Box<dyn Fn() -> u64 + Send>);

impl Clock {
    fn now(&self) -> u64 {
        (self.0)()
    }
}

impl fmt::Debug for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Clock({})", self.now())
    }
}

/// A clock before 1970 is plainly wrong. Then nothing has ended yet.
fn computer_time() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[derive(Debug)]
pub enum Error {
    /// The caller asked for something that can't be stored. Nothing changed.
    Invalid(&'static str),
    /// What is on disk is not what was written.
    Corrupt(String),
    Io(io::Error),
    /// An earlier disk call failed. Open the store again.
    Poisoned,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid(why) => write!(f, "invalid: {why}"),
            Error::Corrupt(what) => write!(f, "corrupt: {what}"),
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::Poisoned => write!(f, "an earlier disk error stopped this store; open it again"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// What `repair` did to a store that was not fine.
#[derive(Debug)]
pub struct SetAside {
    /// The number at the end of the names of the files that were set aside.
    pub number: u64,
    /// How many writes at least were given up. `None` if nothing can tell whether any are missing.
    pub given_up: Option<u64>,
    /// Nothing but the note in `wal.synced` was broken, and a power cut can do that too.
    pub perhaps_power_cut: bool,
}

// rule: S20 v3
impl fmt::Display for SetAside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "files were set aside with the number {}, and ", self.number)?;
        match self.given_up {
            Some(1) => write!(f, "at least 1 write was given up")?,
            Some(n) => write!(f, "at least {n} writes were given up")?,
            None => write!(f, "minikv can't tell whether writes are missing")?,
        }
        if self.perhaps_power_cut { write!(f, "; it may only have been a power cut") } else { Ok(()) }
    }
}

impl SetAside {
    /// Whoever sees only the error has to learn that there are new files, and what to do.
    // rule: S20 v3
    fn explain(&self, error: Error) -> Error {
        match error {
            Error::Io(e) => io::Error::new(e.kind(), format!("{e}; {self}; run repair again")).into(),
            other => other,
        }
    }
}

#[derive(Debug)]
pub struct Store<D> {
    disk: D,
    clock: Clock,
    map: Map,
    last_seq: u64,
    /// The last write known to be durable.
    synced: u64,
    /// The first frame of the log has the seq after this one.
    log_start: u64,
    /// This store wrote the whole `wal.synced` itself, so it can add to it.
    owns_note: bool,
    poisoned: bool,
}

/// What a crash left for `open` to do.
enum Repair {
    Nothing,
    /// A crash inside `compact`, after its snapshot was in place and before it was done (S8).
    FinishCompaction,
    /// These frames are the log now. They may not be durable, and `cut` says that the file has
    /// more, which can't be read.
    RewriteLog { frames: Vec<u8>, cut: bool },
}

/// What the files say, before anything is changed.
struct Found {
    map: Map,
    last_seq: u64,
    synced: u64,
    log_start: u64,
}

/// The part of the log that can be read.
struct Log {
    frames: Vec<u8>,
    records: Vec<Record>,
    /// The seq of the last record, or the one the log starts after.
    end: u64,
    /// Something that is no whole frame came after `frames`.
    bad_tail: bool,
}

impl<D: Disk> Store<D> {
    pub fn open(disk: D) -> Result<Self, Error> {
        Self::open_with_clock(disk, Box::new(computer_time))
    }

    /// The clock answers with the milliseconds since the start of 1970, UTC.
    // rule: S3 v1, S4 v1, S8 v1
    pub fn open_with_clock(disk: D, clock: Box<dyn Fn() -> u64 + Send>) -> Result<Self, Error> {
        let (Found { map, last_seq, synced, log_start }, repair) = read_files(&disk)?;
        let clock = Clock(clock);
        let mut store = Store { disk, clock, map, last_seq, synced, log_start, owns_note: false, poisoned: false };
        match repair {
            Repair::Nothing => {}
            // The snapshot as well: it can be in place without being durable, and emptying
            // the log would then lose the writes that only the log still has (S4, S8).
            Repair::FinishCompaction => store.move_log_to_snapshot()?,
            // A new file and not a truncate and a sync: if a sync of this one failed
            // before, a later sync may say Ok without writing anything (S4, S7).
            Repair::RewriteLog { frames, .. } => {
                replace(&mut store.disk, WAL, &frames)?;
                store.note_synced()?;
            }
        }
        Ok(store)
    }

    /// Opens a store that may be damaged, with every write up to the first one that can't be read.
    // rule: S16 v2, S17 v3, S18 v3, S19 v1, S21 v2
    pub fn repair(mut disk: D) -> Result<(Self, Option<SetAside>), Error> {
        if !has_store(&disk)? {
            return Err(Error::Invalid("there is no store here to repair"));
        }
        let broken = find_broken(&disk)?;
        if let Broken::Nothing = broken {
            // It can look fine only because of an earlier repair whose last call failed. This
            // changes no file, but without it a power cut could still undo that repair (S19).
            disk.sync_dir()?;
            return Ok((Self::open(disk)?, None));
        }
        let set_aside = mend(&mut disk, matches!(broken, Broken::OnlyNote))?;
        let store = Self::open(disk).map_err(|e| set_aside.explain(e))?;
        Ok((store, Some(set_aside)))
    }

    /// Whether there is a store for which `repair` would set nothing aside. After `open` it is too late to ask, because that can cut off
    /// the end of the log.
    // rule: S25 v2
    pub fn is_fine(disk: &D) -> Result<bool, Error> {
        Ok(has_store(disk)? && matches!(find_broken(disk)?, Broken::Nothing))
    }

    /// Makes a store of its own on another disk, with the pairs of this one, and reads it back.
    // rule: S7 v2, S22 v1, S24 v1
    pub fn backup(&self, to: &mut D) -> Result<u64, Error> {
        self.check()?;
        for name in FILES {
            if read_file(to, name)?.is_some() {
                return Err(Error::Invalid("there is a store already where the copy should go"));
            }
        }
        let now = self.clock.now();
        let there = || self.map.iter().filter(|(_, value)| value.is_there(|| now));
        let copy = [
            (SYNCED, note_frame(self.last_seq, self.last_seq)),
            (SNAPSHOT, snapshot_of(there(), self.last_seq)?),
            (WAL, Vec::new()),
        ];
        write_copy(to, &copy)?;
        read_back(to, &copy, there(), self.last_seq)?;
        Ok(self.last_seq)
    }

    // rule: S10 v1
    pub fn get(&self, key: &[u8]) -> Option<&[u8]> {
        self.map.get(key).filter(|value| value.is_there(|| self.clock.now())).map(|value| value.bytes.as_slice())
    }

    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<u64, Error> {
        self.write(vec![Op::Put { key: key.to_vec(), value: value.to_vec() }])
    }

    /// A put of a key that ends `seconds` from now.
    // rule: S10 v1, S12 v1, S14 v1
    pub fn put_ttl(&mut self, key: &[u8], value: &[u8], seconds: u64) -> Result<u64, Error> {
        self.check()?;
        if !(1..=MAX_TTL).contains(&seconds) {
            return Err(Error::Invalid("a key can live for 1 to 1000000000 seconds"));
        }
        let ends = self.clock.now().saturating_add(seconds * 1000);
        self.write(vec![Op::PutUntil { key: key.to_vec(), value: value.to_vec(), ends }])
    }

    pub fn delete(&mut self, key: &[u8]) -> Result<u64, Error> {
        self.write(vec![Op::Delete { key: key.to_vec() }])
    }

    /// Writes a batch as one record, so that it is there as a whole or not at all (S5).
    // rule: S2 v1, S5 v1
    pub fn write(&mut self, ops: Vec<Op>) -> Result<u64, Error> {
        self.check()?;
        if ops.is_empty() {
            return Err(Error::Invalid("an empty batch"));
        }
        let rec = Record { seq: self.last_seq + 1, ops };
        let frame = record_frame(&rec)
            .map_err(|_| Error::Invalid("a key is empty or too long, or the batch is too large"))?;
        self.on_disk(|s| {
            // The note `open` read may itself not be durable. Settle that before the log
            // moves on, or a crash could bring back a note that doesn't fit the log.
            if !s.owns_note {
                s.note_synced()?;
            }
            s.disk.append(WAL, &frame)
        })?;
        self.last_seq = rec.seq;
        apply(&mut self.map, rec.ops);
        Ok(rec.seq)
    }

    // rule: S4 v1, S6 v1
    pub fn sync(&mut self) -> Result<(), Error> {
        self.check()?;
        self.on_disk(|s| {
            if s.last_seq > s.synced {
                s.disk.sync(WAL)?;
                s.synced = s.last_seq;
            } else if s.owns_note {
                return Ok(());
            }
            // Also with nothing new, because the note `open` read may be in memory only (S6).
            // The log is left alone then: if a needless sync of it failed, the next `open`
            // would see nothing wrong and go on with a file that can't be trusted (S4).
            s.note_synced()
        })
    }

    /// Moves everything from the log into a new snapshot (S8).
    // rule: S8 v1
    pub fn compact(&mut self) -> Result<(), Error> {
        // First, so that after a crash the old log is either whole or damaged, never torn.
        self.sync()?;
        self.move_log_to_snapshot()
    }

    // rule: S8 v1, S13 v1
    fn move_log_to_snapshot(&mut self) -> Result<(), Error> {
        // Also from memory, or a clock that is set back would show here what no file has.
        let now = self.clock.now();
        self.map.retain(|_, value| value.is_there(|| now));
        let snapshot = snapshot_of(self.map.iter(), self.last_seq)?;
        self.on_disk(|s| {
            replace(&mut s.disk, SNAPSHOT, &snapshot)?;
            s.start_log()
        })
    }

    /// The pairs with `from <= key < to`, in order.
    // rule: S1 v1, S10 v1
    pub fn scan(&self, from: &[u8], to: Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> {
        let now = self.clock.now();
        self.map
            .range::<[u8], _>((Bound::Included(from), Bound::Unbounded))
            .take_while(|(key, _)| to.is_none_or(|to| key.as_slice() < to))
            .filter(|(_, value)| value.is_there(|| now))
            .map(|(key, value)| (key.clone(), value.bytes.clone()))
            .collect()
    }

    /// The number of the last write, 0 when there is none.
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    pub fn into_disk(self) -> D {
        self.disk
    }

    // rule: S7 v2
    fn check(&self) -> Result<(), Error> {
        if self.poisoned { Err(Error::Poisoned) } else { Ok(()) }
    }

    /// Every disk call after `open` goes through here, so that no failure is forgotten (S7).
    // rule: S7 v2
    fn on_disk(&mut self, calls: impl FnOnce(&mut Self) -> io::Result<()>) -> Result<(), Error> {
        let result = calls(self);
        self.poisoned = result.is_err();
        Ok(result?)
    }

    /// Empties the log, whose writes the snapshot now holds.
    fn start_log(&mut self) -> io::Result<()> {
        replace(&mut self.disk, WAL, b"")?;
        self.log_start = self.last_seq;
        // A new note, so that the file doesn't grow forever.
        self.owns_note = false;
        self.synced = self.last_seq;
        self.note_synced()
    }

    /// Makes `synced` and `log_start` durable. The log must already be durable up to there.
    fn note_synced(&mut self) -> io::Result<()> {
        let frame = note_frame(self.synced, self.log_start);
        if self.owns_note {
            self.disk.append(SYNCED, &frame)?;
            self.disk.sync(SYNCED)
        } else {
            replace(&mut self.disk, SYNCED, &frame)?;
            self.owns_note = true;
            Ok(())
        }
    }
}

/// Puts a durable file in place in one step.
fn replace(disk: &mut impl Disk, name: &str, data: &[u8]) -> io::Result<()> {
    disk.remove(TMP)?;
    let written = disk.append(TMP, data).and_then(|()| disk.sync(TMP)).and_then(|()| disk.rename(TMP, name));
    if written.is_err() {
        // The first error counts. On a full disk, a half-written file would only make it worse.
        let _ = disk.remove(TMP);
    }
    written?;
    disk.sync_dir()
}

/// If a file can't be read, whoever has to see to it needs its name.
fn read_file(disk: &impl Disk, name: &str) -> io::Result<Option<Vec<u8>>> {
    disk.read(name).map_err(|e| io::Error::new(e.kind(), format!("can't read {name}: {e}")))
}

fn note_frame(synced: u64, log_start: u64) -> Vec<u8> {
    encode_frame(&[synced.to_le_bytes(), log_start.to_le_bytes()].concat()).expect("16 bytes fit in a frame")
}

/// Reads and checks everything, and changes nothing. The store is not safe to use before
/// the repair is done.
// rule: S6 v1
fn read_files(disk: &impl Disk) -> Result<(Found, Repair), Error> {
    let (snapshot_seq, mut map) = read_snapshot(disk)?;
    let note = read_note(disk)?;
    let log = read_log(disk, note)?;
    check_log(&log, note, snapshot_seq)?;

    let (synced, log_start) = note.unwrap_or((0, 0));
    let last_seq = log.end.max(snapshot_seq);
    if last_seq < synced {
        return Err(Error::Corrupt(format!(
            "write {synced} was synced, but the log is readable only up to write {last_seq}"
        )));
    }
    let repair = if snapshot_seq > log_start {
        Repair::FinishCompaction
    } else {
        log.records.into_iter().for_each(|rec| apply(&mut map, rec.ops));
        if note.is_none() || log.bad_tail || last_seq > synced {
            Repair::RewriteLog { frames: log.frames, cut: log.bad_tail }
        } else {
            Repair::Nothing
        }
    };
    Ok((Found { map, last_seq, synced, log_start }, repair))
}

// rule: S21 v2
fn has_store(disk: &impl Disk) -> io::Result<bool> {
    for name in [WAL, SYNCED, SNAPSHOT] {
        if read_file(disk, name)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Nothing for damaged files. Any other error is still one.
fn if_whole<T>(result: Result<T, Error>) -> Result<Option<T>, Error> {
    match result {
        Err(Error::Corrupt(_)) => Ok(None),
        other => other.map(Some),
    }
}

enum Broken {
    /// The store is fine.
    Nothing,
    /// `open` takes the store and cuts nothing off the log, but an entry of the note is broken.
    OnlyNote,
    More,
}

// rule: S18 v3, S20 v3
fn find_broken(disk: &impl Disk) -> Result<Broken, Error> {
    let Some((_, repair)) = if_whole(read_files(disk))? else { return Ok(Broken::More) };
    if let Repair::RewriteLog { cut: true, .. } = repair {
        return Ok(Broken::More);
    }
    let note = read_file(disk, SYNCED)?.unwrap_or_default();
    let whole = note.chunks(NOTE_LEN).all(|entry| read_entry(entry).is_some());
    Ok(if whole { Broken::Nothing } else { Broken::OnlyNote })
}

/// Makes files that `open` takes out of files that it may refuse.
// rule: S19 v1, S20 v3
fn mend(disk: &mut impl Disk, perhaps_power_cut: bool) -> Result<SetAside, Error> {
    let synced = if_whole(read_note(disk))?.flatten().map_or(0, |(synced, _)| synced);
    let readable = find_readable(disk)?;
    let given_up = synced.checked_sub(readable.last_seq).filter(|n| *n > 0);
    let done = set_aside(disk, |number| SetAside { number, given_up, perhaps_power_cut })?;
    keep(disk, &readable).map_err(|e| done.explain(e.into()))?;
    Ok(done)
}

/// Copies every file of the store, or finds an earlier set of copies that is the same. `with` makes the answer from its number.
/// All copies are durable before the first file changes, so a stop can't lose one.
// rule: S17 v3, S19 v1, S20 v3
fn set_aside(disk: &mut impl Disk, with: impl Fn(u64) -> SetAside) -> Result<SetAside, Error> {
    // All of them before the first copy: if one can't be read, nothing changes.
    let mut files = Vec::new();
    for name in FILES {
        files.extend(read_file(disk, name)?.map(|bytes| (name, bytes)));
    }
    if let Some(number) = find_set(disk, &files)? {
        // The repair that made it may have failed before its names were durable.
        disk.sync_dir().map_err(|e| with(number).explain(e.into()))?;
        return Ok(with(number));
    }
    let (number, mut named) = (free_number(disk)?, 0);
    let copied = put_in_place(disk, &files, |name| aside(name, number), &mut named);
    copied.map(|()| with(number)).map_err(|e| match named {
        0 => e.into(),
        n if n == files.len() => with(number).explain(e.into()),
        _ => some_copies(&e, number),
    })
}

/// The store hasn't changed then, but there are new files.
// rule: S20 v3
fn some_copies(e: &io::Error, number: u64) -> Error {
    let what = format!("{e}; the store is as it was, and copies of some of its files stay, with the number {number}; run repair again");
    io::Error::new(e.kind(), what).into()
}

/// Writes these files and gives them their names in this order. None gets its name before all of them are
/// whole and durable. So a full disk stops this before anything has changed, and then nothing is left of it.
/// `named` counts the files that have their names, also if the disk fails right after.
// rule: S17 v3, S19 v1
fn put_in_place(disk: &mut impl Disk, files: &[(&str, Vec<u8>)], name_for: impl Fn(&str) -> String, named: &mut usize) -> io::Result<()> {
    let result = write_unfinished(disk, files).and_then(|()| {
        files.iter().try_for_each(|(name, _)| {
            disk.rename(&unfinished(name), &name_for(name))?;
            *named += 1;
            disk.sync_dir()
        })
    });
    if result.is_err() {
        // The first error counts. What stays now goes at the next repair.
        let _ = clear_unfinished(disk);
    }
    result
}

fn write_unfinished(disk: &mut impl Disk, files: &[(&str, Vec<u8>)]) -> io::Result<()> {
    clear_unfinished(disk)?;
    files.iter().try_for_each(|(name, bytes)| {
        disk.append(&unfinished(name), bytes)?;
        disk.sync(&unfinished(name))
    })
}

fn clear_unfinished(disk: &mut impl Disk) -> io::Result<()> {
    FILES.iter().try_for_each(|name| disk.remove(&unfinished(name)))
}

fn unfinished(name: &str) -> String {
    format!("{name}.unfinished")
}

fn aside(name: &str, number: u64) -> String {
    format!("{name}.damaged-{number}")
}

fn free_number(disk: &impl Disk) -> io::Result<u64> {
    let mut number = 1;
    while is_taken(disk, number)? {
        number += 1;
    }
    Ok(number)
}

fn is_taken(disk: &impl Disk, number: u64) -> io::Result<bool> {
    for name in FILES {
        if read_file(disk, &aside(name, number))?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The number of an earlier set that is exactly what the store has now.
// rule: S17 v3
fn find_set(disk: &impl Disk, files: &[(&str, Vec<u8>)]) -> io::Result<Option<u64>> {
    for number in 1..free_number(disk)? + FURTHER {
        if is_set_of(disk, number, files)? {
            return Ok(Some(number));
        }
    }
    Ok(None)
}

/// Whether the copies with this number are these files, with none more or less and every byte the same.
// rule: S17 v3
fn is_set_of(disk: &impl Disk, number: u64, files: &[(&str, Vec<u8>)]) -> io::Result<bool> {
    for name in FILES {
        let now = files.iter().find(|file| file.0 == name).map(|file| &file.1);
        if read_file(disk, &aside(name, number))?.as_ref() != now {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Every write up to the first one that can't be read.
struct Readable {
    snapshot: OldSnapshot,
    /// The last write in it, or 0 if it is unreadable.
    start: u64,
    /// The part of the log that goes on from there.
    frames: Vec<u8>,
    last_seq: u64,
}

enum OldSnapshot {
    Good,
    /// More bytes came after its end. This is the part before them.
    GoesOn(Vec<u8>),
    /// Damaged, or not there.
    Unreadable,
}

// rule: S16 v2
fn find_readable(disk: &impl Disk) -> Result<Readable, Error> {
    let mut bytes = read_file(disk, SNAPSHOT)?.unwrap_or_default();
    let (snapshot, start) = match if_whole(parse_snapshot(&bytes))? {
        None => (OldSnapshot::Unreadable, 0),
        Some(found) if found.len == bytes.len() => (OldSnapshot::Good, found.seq),
        Some(found) => {
            bytes.truncate(found.len);
            (OldSnapshot::GoesOn(bytes), found.seq)
        }
    };
    let log = read_file(disk, WAL)?.unwrap_or_default();
    let (frames, last_seq) = readable_log(&log, start);
    Ok(Readable { snapshot, start, frames, last_seq })
}

/// Leaves a log, a note and perhaps a snapshot that fit together. After a stop in between, `open`
/// still refuses the store or finds the right writes in it. The snapshot goes last: as long as a damaged
/// one or one with more bytes behind it is there, `open` refuses the store.
// rule: S16 v2, S17 v3, S19 v1
fn keep(disk: &mut impl Disk, readable: &Readable) -> io::Result<()> {
    let mut files = vec![(WAL, readable.frames.clone()), (SYNCED, note_frame(readable.last_seq, readable.start))];
    if let OldSnapshot::GoesOn(whole) = &readable.snapshot {
        files.push((SNAPSHOT, whole.clone()));
    }
    put_in_place(disk, &files, str::to_string, &mut 0)?;
    if let OldSnapshot::Unreadable = readable.snapshot {
        disk.remove(SNAPSHOT)?;
    }
    disk.remove(TMP)?;
    disk.sync_dir()
}

/// The frames that go on from write `after` without a gap, and the number of the last one. After a
/// stopped compaction the log can start with writes that the snapshot has too. They are skipped, like
/// any other write that is there already.
// rule: S16 v2
fn readable_log(log: &[u8], after: u64) -> (Vec<u8>, u64) {
    let (mut frames, mut end, mut rest) = (Vec::new(), after, log);
    while let Ok((payload, used)) = decode_frame(rest) {
        let seq = decode_record(payload).map_or(0, |rec| rec.seq);
        if seq > end {
            if seq - 1 != end {
                break;
            }
            frames.extend(&rest[..used]);
            end = seq;
        }
        rest = &rest[used..];
    }
    (frames, end)
}

fn corrupt(what: &str) -> Error {
    Error::Corrupt(what.into())
}

/// A key that has ended goes in too, because it replaces an older value (S11).
// rule: S1 v1, S11 v1, S12 v1, S15 v1
fn apply(map: &mut Map, ops: Vec<Op>) {
    for op in ops {
        match op {
            Op::Put { key, value } => map.insert(key, Value { bytes: value, ends: None }),
            Op::PutUntil { key, value, ends } => map.insert(key, Value { bytes: value, ends: Some(ends) }),
            Op::Delete { key } => map.remove(&key),
        };
    }
}

/// All bytes of a snapshot with these pairs.
// rule: S8 v1, S15 v1, S22 v1
fn snapshot_of<'a>(pairs: impl Iterator<Item = (&'a Vec<u8>, &'a Value)>, seq: u64) -> Result<Vec<u8>, Error> {
    let mut snapshot = Vec::new();
    for (key, Value { bytes, ends }) in pairs {
        let (key, value) = (key.clone(), bytes.clone());
        // S15: without a time, the same bytes as ever.
        let op = match *ends {
            None => Op::Put { key, value },
            Some(ends) => Op::PutUntil { key, value, ends },
        };
        snapshot.extend(snapshot_frame(seq, vec![op])?);
    }
    snapshot.extend(snapshot_frame(seq, vec![])?);
    Ok(snapshot)
}

/// Writes new files in this order, each durable before the next. The note goes first: it promises a log and a
/// snapshot, so `open` refuses the disk until both are there. Its name has to be durable too before the
/// others come, or a power cut could leave them without it.
// rule: S23 v1
fn write_copy(disk: &mut impl Disk, files: &[(&str, Vec<u8>)]) -> io::Result<()> {
    files.iter().try_for_each(|(name, bytes)| {
        disk.append(name, bytes)?;
        disk.sync(name)?;
        disk.sync_dir()
    })
}

/// Compares the bytes with what was written, and what `open` makes of them with the store itself.
// rule: S26 v1
fn read_back<'a>(disk: &impl Disk, files: &[(&str, Vec<u8>)], mut pairs: impl Iterator<Item = (&'a Vec<u8>, &'a Value)>, seq: u64) -> Result<(), Error> {
    for (name, bytes) in files {
        if read_file(disk, name)?.as_ref() != Some(bytes) {
            return Err(Error::Corrupt(format!("{name} reads back other than it was written")));
        }
    }
    let (found, _) = read_files(disk)?;
    let same = found.map.iter().all(|pair| pairs.next() == Some(pair)) && pairs.next().is_none();
    if found.last_seq != seq || !same {
        return Err(corrupt("the copy reads back as another store"));
    }
    Ok(())
}

fn record_frame(rec: &Record) -> Result<Vec<u8>, CodecError> {
    encode_frame(&encode_record(rec)?)
}

fn snapshot_frame(seq: u64, ops: Vec<Op>) -> Result<Vec<u8>, Error> {
    // Can't fail: a pair that was accepted in a batch also fits in a record of its own.
    record_frame(&Record { seq, ops }).map_err(|_| Error::Invalid("a pair is too large"))
}

/// The last seq in the snapshot, and its pairs. It is renamed into place when it is
/// complete, so unlike the log it has no torn tail to forgive.
// rule: S9 v1
fn read_snapshot(disk: &impl Disk) -> Result<(u64, Map), Error> {
    let Some(bytes) = read_file(disk, SNAPSHOT)? else { return Ok((0, Map::new())) };
    let found = parse_snapshot(&bytes)?;
    if found.len < bytes.len() {
        return Err(corrupt("the snapshot goes on after its end"));
    }
    Ok((found.seq, found.map))
}

struct Snapshot {
    seq: u64,
    map: Map,
    /// Where it ends. What stands behind that is not part of it.
    len: usize,
}

/// Reads up to the record without operations, which is the last one that a compaction writes.
// rule: S9 v1, S16 v2
fn parse_snapshot(bytes: &[u8]) -> Result<Snapshot, Error> {
    let (mut map, mut len) = (Map::new(), 0);
    loop {
        let (payload, used) = decode_frame(&bytes[len..]).map_err(|_| corrupt("the snapshot is damaged"))?;
        let rec = decode_record(payload).map_err(|_| corrupt("the snapshot is damaged"))?;
        len += used;
        if rec.ops.is_empty() {
            return Ok(Snapshot { seq: rec.seq, map, len });
        }
        apply(&mut map, rec.ops);
    }
}

/// `synced` and `log_start`, if this entry of the note is whole.
fn read_entry(entry: &[u8]) -> Option<(u64, u64)> {
    let (payload, _) = decode_frame(entry).ok()?;
    let (synced, log_start) = payload.split_first_chunk()?;
    Some((u64::from_le_bytes(*synced), u64::from_le_bytes(log_start.try_into().ok()?)))
}

/// The last whole entry of the note. A torn one was never relied on.
// rule: S6 v1, S9 v1
fn read_note(disk: &impl Disk) -> Result<Option<(u64, u64)>, Error> {
    let Some(bytes) = read_file(disk, SYNCED)? else { return Ok(None) };
    match bytes.chunks(NOTE_LEN).filter_map(read_entry).next_back() {
        Some(note) => Ok(Some(note)),
        None => Err(corrupt("the note of what was synced is damaged")),
    }
}

/// Reads the log up to the first bad frame.
// rule: S2 v1, S3 v1, S6 v1, S9 v1
fn read_log(disk: &impl Disk, note: Option<(u64, u64)>) -> Result<Log, Error> {
    let wal = read_file(disk, WAL)?;
    if wal.is_none() && note.is_some() {
        return Err(corrupt("the log is missing"));
    }
    let mut frames = wal.unwrap_or_default();
    let (_, log_start) = note.unwrap_or((0, 0));
    let (mut records, mut good, mut end) = (Vec::new(), 0, log_start);
    while let Ok((payload, used)) = decode_frame(&frames[good..]) {
        // The checksum is right, so this is no torn write: something else wrote it (S6).
        let rec = decode_record(payload)
            .ok()
            .filter(|rec| rec.seq.checked_sub(1) == Some(end))
            .ok_or_else(|| Error::Corrupt(format!("the log has a wrong record after write {end}")))?;
        end = rec.seq;
        records.push(rec);
        good += used;
    }
    let bad_tail = good < frames.len();
    frames.truncate(good);
    Ok(Log { frames, records, end, bad_tail })
}

/// Whether the log and the snapshot can be what this store left behind, also in a crash.
// rule: S6 v1, S8 v1
fn check_log(log: &Log, note: Option<(u64, u64)>, snapshot_seq: u64) -> Result<(), Error> {
    let (_, log_start) = note.unwrap_or((0, 0));
    match snapshot_seq.cmp(&log_start) {
        // A crash inside `compact`, after the snapshot was in place (S8). `compact` syncs the
        // log first, so the old one is whole or already replaced.
        Ordering::Greater if log.bad_tail || (!log.records.is_empty() && log.end != snapshot_seq) => {
            Err(corrupt("the log is damaged before the end of its snapshot"))
        }
        Ordering::Less => Err(corrupt("the snapshot is missing or old")),
        // The note is durable before the first append, so without one nothing can be torn.
        Ordering::Equal if log.bad_tail && note.is_none() => {
            Err(corrupt("the log is damaged and nothing says how much of it was synced"))
        }
        _ => Ok(()),
    }
}
