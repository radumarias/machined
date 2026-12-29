//! The only way the code reaches storage. The `Disk` trait was given to the author agent;
//! `FsDisk` is its work.
//!
//! The rules a crash follows are in section 0 of `human/contracts/CONTRACTS.md`.

use std::collections::hash_map::{Entry, HashMap};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub trait Disk {
    /// The whole file, or `None` if there is no such file.
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>>;
    /// Adds to the end of a file, creating it first if needed. Not durable until `sync`.
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()>;
    /// Shortens an existing file to `len` bytes. Not durable until `sync`.
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()>;
    /// Makes the content of an existing file durable.
    fn sync(&mut self, name: &str) -> io::Result<()>;
    /// Replaces `to` with `from` in one step. Not durable until `sync_dir`.
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()>;
    /// Removes a file; fine if there is none. Not durable until `sync_dir`.
    fn remove(&mut self, name: &str) -> io::Result<()>;
    /// Makes creations, renames and removals durable.
    fn sync_dir(&mut self) -> io::Result<()>;
}

/// Real files in one folder.
#[derive(Debug)]
pub struct FsDisk {
    dir: PathBuf,
    /// Kept open between a write and its sync, because the system reports a failed write
    /// to the handles that were open at the time.
    open: HashMap<String, File>,
}

impl FsDisk {
    /// Creates the folder if needed.
    pub fn open(dir: impl AsRef<Path>) -> io::Result<FsDisk> {
        let dir = dir.as_ref().to_path_buf();
        create_folder(&dir)?;
        Ok(FsDisk { dir, open: HashMap::new() })
    }

    fn file(&mut self, name: &str, create: bool) -> io::Result<&mut File> {
        match self.open.entry(name.into()) {
            Entry::Occupied(e) => Ok(e.into_mut()),
            Entry::Vacant(e) => {
                Ok(e.insert(File::options().append(true).create(create).open(self.dir.join(name))?))
            }
        }
    }
}

/// Creates a folder and makes its name durable, or a power cut could take the whole
/// store away (E1).
// rule: E1 v1
fn create_folder(dir: &Path) -> io::Result<()> {
    if !dir.exists() {
        if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_folder(parent)?;
        }
        // Another process may create it between the check and this call.
        match std::fs::create_dir(dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    } else if dir.read_dir()?.next().is_some() {
        // Something is in it, so an earlier call got past this point.
        return Ok(());
    }
    File::open(dir.join(".."))?.sync_all()
}

impl Disk for FsDisk {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.dir.join(name)) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        self.file(name, true)?.write_all(data)
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        let file = self.file(name, false)?;
        if len > file.metadata()?.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "truncate cannot grow a file"));
        }
        file.set_len(len)
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.file(name, false)?.sync_all()
    }

    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.open.remove(from);
        self.open.remove(to);
        std::fs::rename(self.dir.join(from), self.dir.join(to))
    }

    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.open.remove(name);
        match std::fs::remove_file(self.dir.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn sync_dir(&mut self) -> io::Result<()> {
        File::open(&self.dir)?.sync_all()
    }
}
