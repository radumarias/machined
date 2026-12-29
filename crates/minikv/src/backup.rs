//! A copy of a store in a new folder.
//!
//! An empty folder passes for an empty store, so a copy can't be made in its place. It is made
//! beside it, in `<folder>.unfinished-<n>`, and gets its name once all of it is durable. What
//! a crash leaves there is never used or removed by a later backup, because it may be another
//! one that is still running, or somebody's own.

use crate::disk::{Disk, FsDisk};
use crate::store::{Error, Store};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// Copies `store`, which is in the folder `dir`, to the new folder `to`. Returns the number of the last
/// write in the copy. After an error there is no `to`, or a whole one, and then the error says so.
pub fn backup(store: &Store<impl Disk>, dir: &Path, to: &Path) -> Result<u64, Error> {
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return Err(Error::Invalid("a backup needs the name of a new folder"));
    };
    let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
    // Without a `/` or `/.` at the end, which would lead to what a link points to.
    let to = &parent.join(name);
    refuse_existing(to)?;
    // It isn't created: where a disk isn't mounted, that would put the copy on another one.
    let real_parent = parent.canonicalize().map_err(|e| named(e, "can't use the folder", parent))?;
    if real_parent.starts_with(dir.canonicalize()?) {
        return Err(Error::Invalid("a backup can't be inside the store"));
    }

    let unfinished = new_folder_beside(to)?;
    let made = fill(store, &unfinished).and_then(|seq| {
        // Again, because the copy can take a while, and a rename would replace an empty folder.
        refuse_existing(to)?;
        fs::rename(&unfinished, to)?;
        Ok(seq)
    });
    if made.is_err() {
        // The first error counts.
        let _ = fs::remove_dir_all(&unfinished);
    }
    let seq = made?;
    File::open(parent)
        .and_then(|parent| parent.sync_all())
        .map_err(|e| io::Error::new(e.kind(), format!("{e}; the copy is whole, but a power cut could still remove it")))?;
    Ok(seq)
}

fn fill(store: &Store<impl Disk>, folder: &Path) -> Result<u64, Error> {
    store.copy_to(&mut FsDisk::open(folder)?)
}

/// A link that leads nowhere is something too.
fn refuse_existing(to: &Path) -> Result<(), Error> {
    match fs::symlink_metadata(to) {
        Ok(_) => Err(Error::Invalid("there is already something with the name of the backup")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(named(e, "can't look for", to).into()),
    }
}

fn new_folder_beside(to: &Path) -> io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let mut name = to.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".unfinished-{number}"));
        let folder = to.with_file_name(name);
        match fs::create_dir(&folder) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(named(e, "can't create", &folder)),
            Ok(()) => return Ok(folder),
        }
    }
}

fn named(e: io::Error, what: &str, path: &Path) -> io::Error {
    io::Error::new(e.kind(), format!("{what} {}: {e}", path.display()))
}
