//! Makes a damaged store usable again, with every write before the first one that is lost.
//!
//! The order of the steps matters, because the power can fail between any two of them. First
//! all files are copied. Then each one is replaced in one step, and after each step `repair`
//! would still find the same writes, so it can simply be run again.

use super::{note_frame, parse_snapshot, read_files, replace_file, Error, Store, SNAPSHOT, SYNCED, TMP, WAL};
use crate::codec::{decode_frame, decode_record};
use crate::disk::Disk;
use std::io;

/// Not `TMP`: a crash may have left something there that is worth a copy.
const REPAIR_TMP: &str = "repair.tmp";

/// The name of a file, and what should be in it. `None` for no such file.
type File = (&'static str, Option<Vec<u8>>);

/// What `Store::repair` did.
#[derive(Debug)]
pub struct Repaired {
    /// The number of the last write that is in the store.
    pub last_seq: u64,
    /// Why the store didn't open. `None` if it was fine, and then nothing was changed.
    pub damage: Option<Error>,
    /// The names of the files that hold what was there before.
    pub copies: Vec<String>,
}

impl<D: Disk> Store<D> {
    /// Keeps every write up to the first one that can't be read. Whatever the files held
    /// before stays on the disk under other names.
    pub fn repair(mut disk: D) -> Result<Repaired, Error> {
        let damage = match read_files(&disk) {
            // Also what a crash left, which isn't damage: the next `open` deals with it.
            Ok((content, _)) => {
                // An earlier repair may have ended just before this, its last step.
                disk.sync_dir()?;
                return Ok(Repaired { last_seq: content.last_seq, damage: None, copies: vec![] });
            }
            Err(damage @ Error::Corrupt(_)) => damage,
            Err(e) => return Err(e),
        };
        let files = readable(&disk)?;
        let copies = copy_all(&mut disk)?;
        for (name, content) in files {
            if disk.read(name)? == content {
                continue;
            }
            match content {
                Some(content) => replace_file(&mut disk, REPAIR_TMP, name, &content)?,
                None => {
                    disk.remove(name)?;
                    disk.sync_dir()?;
                }
            }
        }
        // Read back, so that `ok` is only said about a store that works.
        let (content, _) = read_files(&disk)?;
        Ok(Repaired { last_seq: content.last_seq, damage: Some(damage), copies })
    }
}

/// The files of a store with every write that can be read, in the order in which to replace them.
///
/// The snapshot is last. If it can't be used, it keeps the store from opening until the other
/// two fit a store without one.
fn readable(disk: &impl Disk) -> io::Result<[File; 3]> {
    let mut snapshot = disk.read(SNAPSHOT)?;
    let parsed = snapshot.as_deref().and_then(parse_snapshot).map(|(seq, _, len)| (seq, len));
    // Without its end nobody knows which writes a snapshot lacks, so then it counts for nothing.
    // The log has all of them only if it starts at the first write.
    let snapshot_seq = parsed.map_or(0, |(seq, _)| seq);
    snapshot = snapshot.zip(parsed).map(|(bytes, (_, len))| bytes[..len].to_vec());

    let (log, last_seq) = readable_log(&disk.read(WAL)?.unwrap_or_default(), snapshot_seq);
    Ok([(WAL, Some(log)), (SYNCED, Some(note_frame(last_seq, snapshot_seq))), (SNAPSHOT, snapshot)])
}

/// The frames of the writes that follow write `after` without a gap, and the number of the last.
///
/// What `wal.synced` says about the log isn't used, because it can be damaged too. The numbers
/// in the log are enough.
fn readable_log(wal: &[u8], after: u64) -> (Vec<u8>, u64) {
    let (mut at, mut previous) = (0, None);
    let (mut frames, mut last_seq) = (Vec::new(), after);
    while let Ok((payload, used)) = decode_frame(&wal[at..]) {
        let Some(before) = decode_record(payload).ok().and_then(|rec| rec.seq.checked_sub(1)) else { break };
        // A log may start with writes that the snapshot has as well, after a crash in `compact`.
        if previous.map_or(before > after, |previous| previous != before) {
            break;
        }
        if before >= after {
            frames.extend(&wal[at..at + used]);
            last_seq = before + 1;
        }
        previous = Some(before + 1);
        at += used;
    }
    (frames, last_seq)
}

/// Copies every file of the store, also a whole one: without the snapshot it belongs to, a
/// damaged log is worth little. Copies and not new names, because a repair that was
/// interrupted would otherwise not find the files again.
fn copy_all(disk: &mut impl Disk) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    for name in [WAL, SYNCED, SNAPSHOT, TMP] {
        if let Some(content) = disk.read(name)? {
            files.push((name, content));
        }
    }
    let mut number = 1;
    loop {
        let names: Vec<String> = files.iter().map(|(name, _)| format!("{name}.before-repair-{number}")).collect();
        let mut missing = Vec::new();
        let mut free = true;
        for (copy, (_, content)) in names.iter().zip(&files) {
            match disk.read(copy)? {
                None => missing.push((copy, content)),
                // From a repair that was interrupted. One copy is enough.
                Some(there) => free &= there == *content,
            }
        }
        if free {
            for (copy, content) in missing {
                replace_file(disk, REPAIR_TMP, copy, content)?;
            }
            // For those that were there already.
            disk.sync_dir()?;
            return Ok(names);
        }
        number += 1;
    }
}
