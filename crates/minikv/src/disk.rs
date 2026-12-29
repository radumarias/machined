//! The only way the code reaches storage. Given to the author agent, not written by it.
//!
//! The rules a crash follows are in section 0 of `human/contracts/CONTRACTS.md`.

use std::io;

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
