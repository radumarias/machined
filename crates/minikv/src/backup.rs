//! `minikv <dir> backup FOLDER`: what happens around `Store::backup`, which knows only one disk and no folders.
//!
//! The copy is made in a working folder next to FOLDER, which gets the name FOLDER when it is whole. Folders are no
//! part of `Disk`, so no simulated power cut reaches this file. What it assumes about them is in
//! `human/contracts/disk.md`.

use crate::{has_store, lock};
use minikv::disk::FsDisk;
use minikv::store::{Error, Store};
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What `backup` makes in its working folder. Nothing else is ever removed there. The order is the reverse of
/// `Store::backup`: as long as the note `wal.synced` is there without the others, `open` refuses the folder.
const MADE: [&str; 4] = ["wal", "snapshot", "wal.synced", "lock"];

/// The error is the sentence for the person.
// rule: E7 v1, E8 v1, E11 v1
pub(crate) fn run(dir: &Path, folder: &Path) -> Result<ExitCode, String> {
    if !has_store(dir).map_err(|e| e.to_string())? {
        return Err(format!("there is no store in {} to copy", dir.display()));
    }
    let (folder, parent) = place(dir, folder)?;
    let _lock = lock(dir).map_err(|e| match e.kind() {
        ErrorKind::WouldBlock => format!("{} is in use: {e}", dir.display()),
        _ => e.to_string(),
    })?;
    let store = open(dir).map_err(|e| e.to_string())?.ok_or_else(|| {
        format!("the store in {0} is damaged, or a power cut left half a write at its end. Run `minikv {0} repair` first", dir.display())
    })?;
    let (last_seq, _its_lock) = copy(&store, &folder)?;
    // From here on nothing is removed any more: the whole copy has its name.
    let said = File::open(parent).and_then(|p| p.sync_all()).and_then(|()| writeln!(io::stdout(), "ok {last_seq}"));
    said.map_err(|e| format!("{e}; the whole copy is in {}, but a power cut could still take it away", folder.display()))?;
    Ok(ExitCode::SUCCESS)
}

/// The store, or nothing if it isn't fine. That has to be asked first, because opening it can cut off its end.
// rule: E8 v1, E11 v1
fn open(dir: &Path) -> Result<Option<Store<FsDisk>>, Error> {
    let disk = FsDisk::open(dir)?;
    if Store::is_fine(&disk)? { Store::open(disk).map(Some) } else { Ok(None) }
}

/// FOLDER without a slash at the end, and the folder it is in.
// rule: E10 v1, E11 v1
fn place(dir: &Path, folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    let folder: PathBuf = folder.components().collect();
    let shown = folder.display();
    // Not `exists`, which says no to a link that leads nowhere.
    match fs::symlink_metadata(&folder) {
        Ok(_) => return Err(format!("{shown} is there already, and backup overwrites nothing")),
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(format!("can't look for {shown}: {e}")),
        Err(_) => {}
    }
    let (Some(parent), Some(_)) = (folder.parent(), folder.file_name()) else {
        return Err(format!("{shown:?} is no name for a new folder"));
    };
    let parent = harmless(dir, parent).map_err(|why| format!("{shown} can't be made: {why}"))?;
    Ok((folder, parent))
}

/// The folder that FOLDER is in, if no store gets hurt by a new folder there.
// rule: E11 v1
fn harmless(dir: &Path, parent: &Path) -> Result<PathBuf, String> {
    let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
    // Without links and `..`, so that no other way to write it leads into the store.
    let real = |path: &Path| path.canonicalize().map_err(|e| format!("can't find the folder {}: {e}", path.display()));
    let (parent, dir) = (real(parent)?, real(dir)?);
    if parent.starts_with(&dir) {
        return Err(format!("it would be inside the store {}", dir.display()));
    }
    if has_store(&parent).map_err(|e| e.to_string())? {
        return Err(format!("{} is a store", parent.display()));
    }
    Ok(parent)
}

/// Makes the whole copy and gives it its name. Returns its last write, and the lock on it.
// rule: E7 v1, E9 v1, E10 v1
fn copy(store: &Store<FsDisk>, folder: &Path) -> Result<(u64, File), String> {
    let work = working_folder(folder).map_err(|e| format!("can't make a folder for {}: {e}", folder.display()))?;
    // Another command can be first in the new folder. Then the files in it are not ours.
    let lock = lock(&work).map_err(|e| {
        let ours: &[&str] = if e.kind() == ErrorKind::WouldBlock { &[] } else { &["lock"] };
        given_up(&format!("no copy was made: {e}"), &work, ours)
    })?;
    let last_seq = fill(store, &work).map_err(|e| {
        let ours: &[&str] = if let Error::Invalid(_) = e { &[] } else { &MADE };
        given_up(&format!("no copy was made: {e}"), &work, ours)
    })?;
    // In one step. It fails if FOLDER is anything but an empty folder by now.
    fs::rename(&work, folder).map_err(|e| given_up(&format!("can't give the copy the name {}: {e}", folder.display()), &work, &MADE))?;
    Ok((last_seq, lock))
}

fn fill(store: &Store<FsDisk>, work: &Path) -> Result<u64, Error> {
    store.backup(&mut FsDisk::open(work)?)
}

/// A new folder next to FOLDER, with the first name that nothing has.
// rule: E9 v1, E10 v1, E12 v1
fn working_folder(folder: &Path) -> io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let mut name = OsString::from(folder);
        name.push(if number == 1 { ".unfinished".into() } else { format!(".unfinished-{number}") });
        match private_folder(Path::new(&name)) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => number += 1,
            made => return made.map(|()| name.into()),
        }
    }
}

/// Only for the user who runs this, from the start. A disk without permissions makes it all the same.
// rule: E12 v1
fn private_folder(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// Removes these files and the working folder, and says why. It stops at the first one that can't be removed,
/// because the ones after it say that the copy isn't whole. A folder that something else is in stays.
// rule: E9 v1, E10 v1
fn given_up(why: &str, work: &Path, made: &[&str]) -> String {
    let removed = made.iter().try_for_each(|name| match fs::remove_file(work.join(name)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    });
    match removed.and_then(|()| fs::remove_dir(work)) {
        Ok(()) => why.into(),
        Err(e) => format!("{why}; the unfinished folder {} stayed behind: {e}", work.display()),
    }
}
