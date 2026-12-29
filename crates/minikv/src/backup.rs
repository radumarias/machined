//! `minikv <dir> backup FOLDER`: what happens around `Store::backup`, which knows only one disk and no folders.
//!
//! The copy is made in a working folder next to FOLDER, which gets the name FOLDER when it is whole. Folders are no
//! part of `Disk`, so no simulated power cut reaches this file. What it assumes about them is in
//! `human/contracts/disk.md`.

use crate::{any_of, lock};
use minikv::disk::{Disk, FsDisk};
use minikv::raft::Node;
use minikv::store::{Error, Store};
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, Metadata};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What `backup` makes in its working folder. Nothing else is ever removed there. The order is the reverse of
/// `Store::backup`: as long as the note `wal.synced` is there without the others, `open` refuses the folder.
const MADE: [&str; 4] = ["wal", "snapshot", "wal.synced", "lock"];

/// The error is the sentence for the person.
// rule: E7 v1, E8 v1, E11 v2
pub(crate) fn run(dir: &Path, folder: &Path) -> Result<ExitCode, String> {
    if !is_store(dir)? {
        return Err(format!("there is no store in {} to copy", dir.display()));
    }
    let (folder, parent) = place(dir, folder)?;
    let _lock = take(dir)?;
    let store = open(dir)?;
    let (last_seq, _its_lock) = copy(&store, &folder)?;
    // From here on nothing is removed any more: the whole copy has its name.
    let said = File::open(parent).and_then(|p| p.sync_all()).and_then(|()| writeln!(io::stdout(), "ok {last_seq}"));
    said.map_err(|e| format!("{e}; the whole copy is in {}, but a power cut could still take it away", folder.display()))?;
    Ok(ExitCode::SUCCESS)
}

/// Only files count. A folder with such a name can be an earlier copy.
// rule: E11 v2
fn is_store(dir: &Path) -> Result<bool, String> {
    any_of(dir, &["wal", "wal.synced", "snapshot"], Metadata::is_file).map_err(|e| e.to_string())
}

// rule: E11 v2
fn take(dir: &Path) -> Result<File, String> {
    lock(dir).map_err(|e| match e.kind() {
        ErrorKind::WouldBlock => format!("{} is in use: {e}", dir.display()),
        _ => e.to_string(),
    })
}

/// The store, if all of it can be copied. Whether it is fine has to be asked first, because opening it can cut off
/// its end.
// rule: E8 v1, E11 v2, E13 v1
fn open(dir: &Path) -> Result<Store<FsDisk>, String> {
    let disk = FsDisk::open(dir).map_err(|e| e.to_string())?;
    if !Store::is_fine(&disk).map_err(|e| e.to_string())? {
        let dir = dir.display();
        return Err(format!("the store in {dir} is damaged, or a power cut left half a write at its end. Run `minikv {dir} repair` first"));
    }
    let store = Store::open(disk).map_err(|e| e.to_string())?;
    if any_of(dir, &["raft", "raft.synced"], Metadata::is_file).map_err(|e| e.to_string())? {
        check_node(dir, store.last_seq())?;
    }
    Ok(store)
}

/// A node writes to its log before its store. What only the log has would be missing in the copy without a word.
// rule: E13 v1
fn check_node(dir: &Path, last_seq: u64) -> Result<(), String> {
    let scan = format!("`minikv {} scan` still shows what the store has", dir.display());
    let last_index = end_of_log(dir).map_err(|e| format!("the node's log can't be read: {e}. {scan}"))?;
    if last_index > last_seq {
        return Err(format!(
            "the node's log goes on to entry {last_index}, but its store ends with write {last_seq}. To copy all of it, start the node \
             again together with the others, let it catch up, stop it while nobody writes, and run `backup` again. If the others are gone \
             for good, {scan}"
        ));
    }
    Ok(())
}

/// The last entry in the log, read as the node itself reads it when it starts.
// rule: E13 v1
fn end_of_log(dir: &Path) -> Result<u64, Error> {
    let disk = ReadOnly(FsDisk::open(dir)?);
    // To a new node both are missing. Here one is there, so the other one got lost.
    for name in ["raft", "raft.synced"] {
        if disk.read(name)?.is_none() {
            return Err(Error::Corrupt(format!("the file {name} is missing")));
        }
    }
    Ok(Node::open(0, vec![], disk)?.last_index())
}

/// A node writes its files anew when it opens them. Here they stay as they are.
struct ReadOnly(FsDisk);

impl Disk for ReadOnly {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.0.read(name)
    }
    fn append(&mut self, _: &str, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
    fn truncate(&mut self, _: &str, _: u64) -> io::Result<()> {
        Ok(())
    }
    fn sync(&mut self, _: &str) -> io::Result<()> {
        Ok(())
    }
    fn rename(&mut self, _: &str, _: &str) -> io::Result<()> {
        Ok(())
    }
    fn remove(&mut self, _: &str) -> io::Result<()> {
        Ok(())
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// FOLDER without a slash at the end, and the folder it is in.
// rule: E10 v1, E11 v2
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
// rule: E11 v2
fn harmless(dir: &Path, parent: &Path) -> Result<PathBuf, String> {
    let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
    // Without links and `..`, so that no other way to write it leads into the store.
    let real = |path: &Path| path.canonicalize().map_err(|e| format!("can't find the folder {}: {e}", path.display()));
    let (parent, dir) = (real(parent)?, real(dir)?);
    if parent.starts_with(&dir) {
        return Err(format!("it would be inside the store {}", dir.display()));
    }
    if is_store(&parent)? {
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
