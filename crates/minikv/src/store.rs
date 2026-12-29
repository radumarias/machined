//! The store: a sorted map in memory, and on disk a log of every write since the last
//! compaction.
//!
//! | File | Holds |
//! |---|---|
//! | `wal` | one frame per write, each a `Record` |
//! | `snapshot` | the pairs at the last compaction, one `Record` each, then an empty `Record` with the last seq |
//! | `wal.synced` | one frame per sync: the last durable seq, and the seq the log starts after |
//! | `store.tmp` | the next version of one of the others, until it is renamed |
//!
//! `repair` adds copies of these under the names `<file>.before-repair-<number>`.
//!
//! `wal.synced` is what makes it possible to notice damage. A write torn by a crash and a synced write
//! that was damaged later can be the same bytes. Only a note, made durable after the
//! log was, tells whether that write was ever promised.

use crate::codec::{decode_frame, decode_record, encode_frame, encode_record, CodecError, Op, Record};
use crate::disk::Disk;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::ops::Bound;

mod repair;
pub use repair::Repaired;

const WAL: &str = "wal";
const SNAPSHOT: &str = "snapshot";
const SYNCED: &str = "wal.synced";
const TMP: &str = "store.tmp";
/// A frame with two `u64`s.
const NOTE_LEN: usize = 24;

type Map = BTreeMap<Vec<u8>, Vec<u8>>;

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

#[derive(Debug)]
pub struct Store<D> {
    disk: D,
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

/// What the files say. The fields are those of `Store`.
struct Content {
    map: Map,
    last_seq: u64,
    synced: u64,
    log_start: u64,
}

/// What a crash left for `open` to do.
enum Repair {
    Nothing,
    /// A crash inside `compact`, after its snapshot was in place and before it was done.
    FinishCompaction,
    /// These frames are the log now. More may be in the file, or they may not be durable.
    RewriteLog(Vec<u8>),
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
        let (Content { map, last_seq, synced, log_start }, repair) = read_files(&disk)?;
        let mut store = Store { disk, map, last_seq, synced, log_start, owns_note: false, poisoned: false };
        match repair {
            Repair::Nothing => {}
            // The snapshot as well: it can be in place without being durable, and emptying
            // the log would then lose the writes that only the log still has.
            Repair::FinishCompaction => store.move_log_to_snapshot()?,
            // A new file and not a truncate and a sync: if a sync of this one failed
            // before, a later sync may say Ok without writing anything.
            Repair::RewriteLog(frames) => {
                store.replace(WAL, &frames)?;
                store.note_synced()?;
            }
        }
        Ok(store)
    }

    pub fn get(&self, key: &[u8]) -> Option<&[u8]> {
        self.map.get(key).map(Vec::as_slice)
    }

    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<u64, Error> {
        self.write(vec![Op::Put { key: key.to_vec(), value: value.to_vec() }])
    }

    pub fn delete(&mut self, key: &[u8]) -> Result<u64, Error> {
        self.write(vec![Op::Delete { key: key.to_vec() }])
    }

    /// Writes a batch as one record, so that it is there as a whole or not at all.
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

    pub fn sync(&mut self) -> Result<(), Error> {
        self.check()?;
        self.on_disk(|s| {
            if s.last_seq > s.synced {
                s.disk.sync(WAL)?;
                s.synced = s.last_seq;
            } else if s.owns_note {
                return Ok(());
            }
            // Also with nothing new, because the note `open` read may be in memory only.
            // The log is left alone then: if a needless sync of it failed, the next `open`
            // would see nothing wrong and go on with a file that can't be trusted.
            s.note_synced()
        })
    }

    /// Moves everything from the log into a new snapshot.
    pub fn compact(&mut self) -> Result<(), Error> {
        // First, so that after a crash the old log is either whole or damaged, never torn.
        self.sync()?;
        self.move_log_to_snapshot()
    }

    fn move_log_to_snapshot(&mut self) -> Result<(), Error> {
        let mut snapshot = Vec::new();
        for (key, value) in &self.map {
            let op = Op::Put { key: key.clone(), value: value.clone() };
            snapshot.extend(snapshot_frame(self.last_seq, vec![op])?);
        }
        snapshot.extend(snapshot_frame(self.last_seq, vec![])?);
        self.on_disk(|s| {
            s.replace(SNAPSHOT, &snapshot)?;
            s.start_log()
        })
    }

    /// The pairs with `from <= key < to`, in order.
    pub fn scan(&self, from: &[u8], to: Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.map
            .range::<[u8], _>((Bound::Included(from), Bound::Unbounded))
            .take_while(|(key, _)| to.is_none_or(|to| key.as_slice() < to))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }

    /// The number of the last write, 0 when there is none.
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    pub fn into_disk(self) -> D {
        self.disk
    }

    fn check(&self) -> Result<(), Error> {
        if self.poisoned { Err(Error::Poisoned) } else { Ok(()) }
    }

    /// Every disk call after `open` goes through here, so that no failure is forgotten.
    fn on_disk(&mut self, calls: impl FnOnce(&mut Self) -> io::Result<()>) -> Result<(), Error> {
        let result = calls(self);
        self.poisoned = result.is_err();
        Ok(result?)
    }

    /// Puts a durable file in place in one step.
    fn replace(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        replace_file(&mut self.disk, TMP, name, data)
    }

    /// Empties the log, whose writes the snapshot now holds.
    fn start_log(&mut self) -> io::Result<()> {
        self.replace(WAL, b"")?;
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
            self.replace(SYNCED, &frame)?;
            self.owns_note = true;
            Ok(())
        }
    }
}

/// Puts a durable file in place in one step. `tmp` holds it until then.
fn replace_file(disk: &mut impl Disk, tmp: &str, name: &str, data: &[u8]) -> io::Result<()> {
    disk.remove(tmp)?;
    disk.append(tmp, data)?;
    disk.sync(tmp)?;
    disk.rename(tmp, name)?;
    disk.sync_dir()
}

fn note_frame(synced: u64, log_start: u64) -> Vec<u8> {
    let mut payload = synced.to_le_bytes().to_vec();
    payload.extend(log_start.to_le_bytes());
    encode_frame(&payload).expect("16 bytes fit in a frame")
}

fn corrupt(what: &str) -> Error {
    Error::Corrupt(what.into())
}

fn apply(map: &mut Map, ops: Vec<Op>) {
    for op in ops {
        match op {
            Op::Put { key, value } => map.insert(key, value),
            Op::Delete { key } => map.remove(&key),
        };
    }
}

fn record_frame(rec: &Record) -> Result<Vec<u8>, CodecError> {
    encode_frame(&encode_record(rec)?)
}

fn snapshot_frame(seq: u64, ops: Vec<Op>) -> Result<Vec<u8>, Error> {
    // Can't fail: a pair that was accepted in a batch also fits in a record of its own.
    record_frame(&Record { seq, ops }).map_err(|_| Error::Invalid("a pair is too large"))
}

/// Reads and checks everything, and changes nothing. A store with this content is not
/// safe to use before the repair is done.
fn read_files(disk: &impl Disk) -> Result<(Content, Repair), Error> {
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
            Repair::RewriteLog(log.frames)
        } else {
            Repair::Nothing
        }
    };
    Ok((Content { map, last_seq, synced, log_start }, repair))
}

/// The last seq in the snapshot, and its pairs. It is renamed into place when it is
/// complete, so unlike the log it has no torn tail to forgive.
fn read_snapshot(disk: &impl Disk) -> Result<(u64, Map), Error> {
    let Some(bytes) = disk.read(SNAPSHOT)? else { return Ok((0, Map::new())) };
    let (seq, map, len) = parse_snapshot(&bytes).ok_or_else(|| corrupt("the snapshot is damaged"))?;
    if len < bytes.len() {
        return Err(corrupt("the snapshot goes on after its end"));
    }
    Ok((seq, map))
}

/// The last seq of the snapshot that `bytes` starts with, its pairs, and its length.
fn parse_snapshot(bytes: &[u8]) -> Option<(u64, Map, usize)> {
    let (mut map, mut len) = (Map::new(), 0);
    loop {
        let (payload, used) = decode_frame(&bytes[len..]).ok()?;
        let rec = decode_record(payload).ok()?;
        len += used;
        if rec.ops.is_empty() {
            return Some((rec.seq, map, len));
        }
        apply(&mut map, rec.ops);
    }
}

/// `synced` and `log_start` from the last whole note. A torn one was never relied on.
fn read_note(disk: &impl Disk) -> Result<Option<(u64, u64)>, Error> {
    let Some(bytes) = disk.read(SYNCED)? else { return Ok(None) };
    let note = |chunk| {
        let (payload, _) = decode_frame(chunk).ok()?;
        let (synced, log_start) = payload.split_first_chunk()?;
        Some((u64::from_le_bytes(*synced), u64::from_le_bytes(log_start.try_into().ok()?)))
    };
    match bytes.chunks(NOTE_LEN).filter_map(note).next_back() {
        Some(note) => Ok(Some(note)),
        None => Err(corrupt("the note of what was synced is damaged")),
    }
}

/// Reads the log up to the first bad frame.
fn read_log(disk: &impl Disk, note: Option<(u64, u64)>) -> Result<Log, Error> {
    let wal = disk.read(WAL)?;
    if wal.is_none() && note.is_some() {
        return Err(corrupt("the log is missing"));
    }
    let mut frames = wal.unwrap_or_default();
    let (_, log_start) = note.unwrap_or((0, 0));
    let (mut records, mut good, mut end) = (Vec::new(), 0, log_start);
    while let Ok((payload, used)) = decode_frame(&frames[good..]) {
        // The checksum is right, so this is no torn write: something else wrote it.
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
fn check_log(log: &Log, note: Option<(u64, u64)>, snapshot_seq: u64) -> Result<(), Error> {
    let (_, log_start) = note.unwrap_or((0, 0));
    match snapshot_seq.cmp(&log_start) {
        // A crash inside `compact`, after the snapshot was in place. `compact` syncs the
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
