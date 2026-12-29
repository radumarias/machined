//! A disk that loses power.
//!
//! It keeps what was synced apart from what was not. `crash` then throws away a random
//! part of what was not synced, by the rules in section 0 of the contracts.
//! `SimDisk` is a handle: clones see the same disk, so a test can keep one while the
//! store owns another.

use crate::Rng;
use minikv::disk::Disk;
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone, Debug)]
enum Change {
    Append(Vec<u8>),
    Truncate(u64),
}

#[derive(Clone, Debug, Default)]
struct File {
    synced: Vec<u8>,
    pending: Vec<Change>,
    /// A sync failed. As on Linux, later syncs say Ok but the earlier changes are gone.
    lying: bool,
}

impl File {
    fn content(&self) -> Vec<u8> {
        let mut data = self.synced.clone();
        self.pending.iter().for_each(|c| apply(&mut data, c));
        data
    }
}

fn apply(data: &mut Vec<u8>, change: &Change) {
    match change {
        Change::Append(bytes) => data.extend(bytes),
        Change::Truncate(len) => data.truncate(*len as usize),
    }
}

#[derive(Clone, Debug)]
enum DirChange {
    Create(String, usize),
    Rename(String, String),
    Remove(String),
}

fn apply_dir(names: &mut BTreeMap<String, usize>, change: &DirChange) {
    match change {
        DirChange::Create(name, id) => {
            names.insert(name.clone(), *id);
        }
        DirChange::Rename(from, to) => {
            if let Some(id) = names.remove(from) {
                names.insert(to.clone(), id);
            }
        }
        DirChange::Remove(name) => {
            names.remove(name);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    /// The machine loses power: this call and every later one fail until `crash`.
    PowerOff,
    /// One call fails, and the disk goes on.
    OneError,
}

#[derive(Clone, Debug, Default)]
struct Inner {
    files: Vec<File>,
    names: BTreeMap<String, usize>,
    synced_names: BTreeMap<String, usize>,
    pending_names: Vec<DirChange>,
    changes_done: u64,
    fault: Option<(u64, Fault)>,
    off: bool,
}

impl Inner {
    fn enter(&mut self) -> io::Result<()> {
        if self.off {
            return Err(io::Error::other("simulated power loss"));
        }
        if let Some((left, fault)) = self.fault {
            if left == 0 {
                self.fault = None;
                self.off = fault == Fault::PowerOff;
                return Err(io::Error::other(format!("simulated {fault:?}")));
            }
            self.fault = Some((left - 1, fault));
        }
        self.changes_done += 1;
        Ok(())
    }

    fn id(&self, name: &str) -> io::Result<usize> {
        self.names.get(name).copied().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, name.to_string()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct SimDisk(Arc<Mutex<Inner>>);

impl SimDisk {
    pub fn new() -> Self {
        Self::default()
    }

    /// A disk whose files are all durable.
    pub fn with_file(name: &str, data: Vec<u8>) -> Self {
        let disk = Self::new();
        disk.set_file(name, data);
        disk
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap()
    }

    /// An independent copy of the disk as it is now.
    pub fn fork(&self) -> SimDisk {
        SimDisk(Arc::new(Mutex::new(self.lock().clone())))
    }

    pub fn set_file(&self, name: &str, data: Vec<u8>) {
        let mut d = self.lock();
        d.files.push(File { synced: data, ..File::default() });
        let id = d.files.len() - 1;
        d.names.insert(name.into(), id);
        d.synced_names.insert(name.into(), id);
    }

    pub fn file(&self, name: &str) -> Option<Vec<u8>> {
        let d = self.lock();
        d.names.get(name).map(|id| d.files[*id].content())
    }

    pub fn file_names(&self) -> Vec<String> {
        self.lock().names.keys().cloned().collect()
    }

    /// How many calls that change the disk have succeeded.
    pub fn changes_done(&self) -> u64 {
        self.lock().changes_done
    }

    /// Lose power after `n` more changes.
    pub fn power_off_after(&self, n: u64) {
        self.lock().fault = Some((n, Fault::PowerOff));
    }

    /// Fail one call after `n` more changes.
    pub fn error_after(&self, n: u64) {
        self.lock().fault = Some((n, Fault::OneError));
    }

    /// Whether the power is out. If not, only the process failed, and the files are still there.
    pub fn is_off(&self) -> bool {
        self.lock().off
    }

    pub fn clear_fault(&self) {
        self.lock().fault = None;
    }

    /// Power comes back. Synced data is there; of the rest, a random prefix is.
    pub fn crash(&self, rng: &mut Rng) {
        let mut torn = Rng::new(rng.draw());
        self.crash_with(|n| rng.below(n + 1), Some(&mut torn));
    }

    /// The harshest crash: everything that was not synced is gone.
    pub fn crash_losing_all(&self) {
        self.crash_with(|_| 0, None);
    }

    fn crash_with(&self, mut keep: impl FnMut(usize) -> usize, mut torn: Option<&mut Rng>) {
        let mut d = self.lock();
        for file in &mut d.files {
            let kept = keep(file.pending.len());
            let changes = std::mem::take(&mut file.pending);
            for change in &changes[..kept] {
                apply(&mut file.synced, change);
            }
            if let (Some(rng), Some(Change::Append(bytes))) = (torn.as_deref_mut(), changes.get(kept)) {
                file.synced.extend(tear(bytes, rng));
            }
            file.lying = false;
        }
        let kept = keep(d.pending_names.len());
        let changes = std::mem::take(&mut d.pending_names);
        for change in &changes[..kept] {
            apply_dir(&mut d.synced_names, change);
        }
        d.names = d.synced_names.clone();
        d.fault = None;
        d.off = false;
    }
}

/// What a half-written append can leave behind.
fn tear(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let cut = rng.below(bytes.len() + 1);
    let mut out = bytes[..cut].to_vec();
    match rng.below(4) {
        0 => out.clear(),
        1 => {}
        2 => out.resize(bytes.len(), 0),
        _ => out.extend(rng.bytes(bytes.len() - cut)),
    }
    out
}

impl Disk for SimDisk {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        if self.lock().off {
            return Err(io::Error::other("simulated power loss"));
        }
        Ok(self.file(name))
    }

    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut d = self.lock();
        if d.names.contains_key(name) {
            // A failed append may still have written a part.
            let id = d.id(name)?;
            if let Err(e) = d.enter() {
                d.files[id].pending.push(Change::Append(data[..data.len() / 2].to_vec()));
                return Err(e);
            }
            d.files[id].pending.push(Change::Append(data.to_vec()));
        } else {
            d.enter()?;
            d.files.push(File { pending: vec![Change::Append(data.to_vec())], ..File::default() });
            let id = d.files.len() - 1;
            d.names.insert(name.into(), id);
            d.pending_names.push(DirChange::Create(name.into(), id));
        }
        Ok(())
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        let mut d = self.lock();
        let id = d.id(name)?;
        d.enter()?;
        if len > d.files[id].content().len() as u64 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "truncate cannot grow a file"));
        }
        d.files[id].pending.push(Change::Truncate(len));
        Ok(())
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.lock();
        let id = d.id(name)?;
        if let Err(e) = d.enter() {
            d.files[id].lying = true;
            return Err(e);
        }
        if !d.files[id].lying {
            let content = d.files[id].content();
            d.files[id].synced = content;
            d.files[id].pending.clear();
        }
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let mut d = self.lock();
        d.id(from)?;
        d.enter()?;
        let change = DirChange::Rename(from.into(), to.into());
        apply_dir(&mut d.names, &change);
        d.pending_names.push(change);
        Ok(())
    }

    fn remove(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.lock();
        d.enter()?;
        let change = DirChange::Remove(name.into());
        apply_dir(&mut d.names, &change);
        d.pending_names.push(change);
        Ok(())
    }

    fn sync_dir(&mut self) -> io::Result<()> {
        let mut d = self.lock();
        d.enter()?;
        d.synced_names = d.names.clone();
        d.pending_names.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_keeps_what_was_synced_and_only_that() {
        let mut disk = SimDisk::new();
        disk.append("f", b"one").unwrap();
        disk.sync("f").unwrap();
        disk.sync_dir().unwrap();
        disk.append("f", b"two").unwrap();
        assert_eq!(disk.file("f").unwrap(), b"onetwo");
        disk.crash_losing_all();
        assert_eq!(disk.file("f").unwrap(), b"one");
    }

    #[test]
    fn a_synced_file_with_an_unsynced_name_is_gone() {
        let mut disk = SimDisk::new();
        disk.append("f", b"one").unwrap();
        disk.sync("f").unwrap();
        disk.crash_losing_all();
        assert_eq!(disk.file("f"), None);
    }

    #[test]
    fn a_failed_sync_loses_the_data_even_if_a_later_one_says_ok() {
        let mut disk = SimDisk::with_file("f", b"one".to_vec());
        disk.append("f", b"two").unwrap();
        disk.error_after(0);
        assert!(disk.sync("f").is_err());
        assert!(disk.sync("f").is_ok());
        disk.crash_losing_all();
        assert_eq!(disk.file("f").unwrap(), b"one");
    }

    #[test]
    fn a_rename_needs_the_directory_synced() {
        let mut disk = SimDisk::with_file("old", b"x".to_vec());
        disk.rename("old", "new").unwrap();
        let other = disk.fork();
        disk.crash_losing_all();
        assert_eq!(disk.file_names(), ["old"]);
        let mut other = other;
        other.sync_dir().unwrap();
        other.crash_losing_all();
        assert_eq!(other.file_names(), ["new"]);
    }

    #[test]
    fn every_crash_leaves_a_prefix_or_a_torn_append() {
        for seed in 0..500 {
            let mut disk = SimDisk::with_file("f", b"base".to_vec());
            disk.append("f", b"AAAA").unwrap();
            disk.append("f", b"BBBB").unwrap();
            disk.crash(&mut Rng::new(seed));
            let left = disk.file("f").unwrap();
            assert!(left.starts_with(b"base") && left.len() <= 12);
            if left.len() > 8 {
                assert!(left.starts_with(b"baseAAAA"));
            }
        }
    }
}
