//! A copy of a store in a folder of its own.
//!
//! The copy is made next to its place, as `<name>.unfinished-<n>`, and gets its name in one step when
//! all of it is durable. So whatever stops it, a folder with the right name is a whole copy.

use crate::disk::FsDisk;
use crate::raft::Node;
use crate::store::{Error, Store};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const UNFINISHED: &str = ".unfinished-";

/// A label that is longer than this is cut, so that the end fits behind it. Names have at most 255 bytes.
const MAX_LABEL: usize = 220;

/// Copies the store in the folder `dir` to `target`, a new name in a folder that is there.
pub fn backup(store: &Store<FsDisk>, dir: &Path, target: &Path) -> Result<(), Error> {
    refuse_behind(store, dir)?;
    let (parent, name) = find_place(dir, target)?;
    let place = parent.join(&name);
    let unfinished = create_unfinished(&parent, &name, dir)?;
    let made = fill(store, &unfinished).and_then(|()| Ok(give_name(&unfinished, &place, &parent)?));
    made.map_err(|e| {
        let left = fs::remove_dir_all(&unfinished).err().filter(|e| e.kind() != ErrorKind::NotFound);
        let left = left.map(|e| format!("; {unfinished:?} is left, and can be deleted: {e}")).unwrap_or_default();
        match e {
            Error::Io(e) => io::Error::new(e.kind(), format!("can't make the copy: {e}{left}")).into(),
            other => other,
        }
    })
}

/// Refuses a folder that a stopped backup left, by its name alone: it may still be empty, and
/// an empty folder is an empty store.
pub fn refuse_unfinished(dir: &Path) -> io::Result<()> {
    // For `.` and links. A folder that isn't there yet has only the name it was given.
    let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    if real.file_name().is_some_and(is_unfinished) {
        return Err(io::Error::other("this folder is an unfinished copy of a store; make a new backup"));
    }
    Ok(())
}

fn is_unfinished(name: &OsStr) -> bool {
    let name = name.as_encoded_bytes();
    let digits = name.iter().rev().take_while(|b| b.is_ascii_digit()).count();
    digits > 0 && name[..name.len() - digits].ends_with(UNFINISHED.as_bytes())
}

/// A node confirms a write that is safe in its `raft` log. Its store gets it a little later and without a
/// sync, so after a stop the log can have more. Only the node can tell which of that was confirmed.
fn refuse_behind(store: &Store<FsDisk>, dir: &Path) -> Result<(), Error> {
    let logged = Node::last_index_on(FsDisk::open(dir)?).map_err(|e| match e {
        Error::Corrupt(what) => Error::Corrupt(format!("{what}; no copy was made")),
        other => other,
    })?;
    if logged <= store.last_seq() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "no copy was made: the store of this node has {} of the {logged} writes in its log; start the node, let it catch up, stop it, and make the backup then",
        store.last_seq()
    ))
    .into())
}

/// The folder that the copy goes into, and its name there. Changes nothing.
fn find_place(dir: &Path, target: &Path) -> Result<(PathBuf, OsString), Error> {
    let there = || Error::from(io::Error::new(ErrorKind::AlreadyExists, format!("{target:?} is already there; a backup needs a new name")));
    // `/` and `a/..` have no name.
    let Some(name) = target.file_name() else {
        return Err(if target.exists() { there() } else { Error::Invalid("a backup needs a name for its folder") });
    };
    let parent = target.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let cant = |e: io::Error| io::Error::new(e.kind(), format!("can't make a copy in {parent:?}: {e}"));
    let real = parent.canonicalize().map_err(cant)?;
    // Not `exists`, which says no to a link that leads nowhere.
    match real.join(name).symlink_metadata() {
        Ok(_) => return Err(there()),
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(cant(e).into()),
        Err(_) => {}
    }
    // A copy with the name of one of its files would break that store.
    if real.starts_with(dir.canonicalize()?) || holds_store(&real) {
        return Err(Error::Invalid("a copy can't go inside a store"));
    }
    if is_unfinished(name) {
        return Err(Error::Invalid("a name that ends like this is only for unfinished copies"));
    }
    Ok((real, name.into()))
}

/// Files only, because a copy can be called `snapshot`, and the folder it is in is no store.
fn holds_store(dir: &Path) -> bool {
    ["wal", "wal.synced", "snapshot"].iter().any(|name| dir.join(name).is_file())
}

/// Creates the first one that isn't there. An older one stays as it is.
fn create_unfinished(parent: &Path, name: &OsStr, like: &Path) -> io::Result<PathBuf> {
    let (label, builder) = (label(name), as_private_as(like)?);
    for number in 1u64.. {
        let mut unfinished = label.clone();
        unfinished.push(format!("{UNFINISHED}{number}"));
        let path = parent.join(unfinished);
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(io::Error::new(e.kind(), format!("can't create {path:?}: {e}"))),
        }
    }
    unreachable!("a folder can't hold that many")
}

/// What an unfinished folder is called before the end that says so.
fn label(name: &OsStr) -> OsString {
    if name.len() <= MAX_LABEL {
        return name.into();
    }
    let mut len = 0;
    let fits = |c: &char| {
        len += c.len_utf8();
        len <= MAX_LABEL
    };
    name.to_string_lossy().chars().take_while(fits).collect::<String>().into()
}

/// Nobody can look into the copy who can't look into the folder of the store, not even while it is made.
fn as_private_as(like: &Path) -> io::Result<DirBuilder> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        // The owner has to be able to write the copy.
        builder.mode(fs::metadata(like)?.permissions().mode() & 0o777 | 0o700);
    }
    #[cfg(not(unix))]
    let _ = like;
    Ok(builder)
}

fn fill(store: &Store<FsDisk>, unfinished: &Path) -> Result<(), Error> {
    store.copy_to(&mut FsDisk::open(unfinished)?)
}

/// The name is durable when this is done. After an error the copy doesn't have it.
fn give_name(unfinished: &Path, place: &Path, parent: &Path) -> io::Result<()> {
    // A rename replaces an empty folder, which can have been created in the meantime. It does that
    // too if one is created after this line, but it never replaces anything else.
    if place.symlink_metadata().is_ok() {
        return Err(taken());
    }
    fs::rename(unfinished, place).map_err(|e| match e.kind() {
        ErrorKind::DirectoryNotEmpty | ErrorKind::AlreadyExists | ErrorKind::NotADirectory => taken(),
        _ => e,
    })?;
    File::open(parent).and_then(|parent| parent.sync_all()).map_err(|e| {
        // Back first, so that a stop while it is deleted leaves no half copy with the right name.
        match fs::rename(place, unfinished) {
            Ok(()) => e,
            Err(_) => io::Error::new(e.kind(), format!("{e}; {place:?} is whole now, but a power cut may take it away")),
        }
    })
}

fn taken() -> io::Error {
    io::Error::new(ErrorKind::AlreadyExists, "something with this name is already there")
}
