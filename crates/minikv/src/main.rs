//! The command line. Sections 5 and 6 of `human/contracts/CONTRACTS.md`.

mod backup;

use minikv::disk::FsDisk;
use minikv::flags::Flags;
use minikv::store::{Error, Store, MAX_TTL};
use std::fmt::Display;
use std::fs::{File, Metadata, TryLockError};
use std::io::{self, BufRead, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: minikv <dir> put K V | put K V ttl SECONDS | del K | get K | scan | count [PREFIX] | compact | load | repair | backup FOLDER
       minikv <dir> node <id> <addr>,<addr>,...    (id: this node's place in the list, from 0)
SECONDS is a whole number from 1 to 1000000000.";

enum Command<'a> {
    Put(&'a [u8], &'a [u8]),
    PutTtl(&'a [u8], &'a [u8], u64),
    Del(&'a [u8]),
    Get(&'a [u8]),
    Scan,
    Count(&'a [u8]),
    Compact,
    Load,
}

impl Command<'_> {
    fn writes(&self) -> bool {
        matches!(self, Command::Put(..) | Command::PutTtl(..) | Command::Del(_) | Command::Load)
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let bytes: Vec<&[u8]> = args.iter().map(|a| a.as_encoded_bytes()).collect();
    if let [_, b"node", id, addrs] = bytes[..] {
        return node(args[0].as_ref(), id, addrs);
    }
    if let [_, b"repair"] = bytes[..] {
        return repair(args[0].as_ref()).unwrap_or_else(store_error);
    }
    if let [_, b"backup", _] = bytes[..] {
        return backup::run(args[0].as_ref(), args[2].as_ref()).unwrap_or_else(store_error);
    }
    let Some(command) = bytes.get(1..).and_then(parse_command) else { return wrong_usage(USAGE) };
    run(args[0].as_ref(), command).unwrap_or_else(store_error)
}

/// The words after the folder.
fn parse_command<'a>(words: &[&'a [u8]]) -> Option<Command<'a>> {
    match *words {
        [b"put", key, value] => Some(Command::Put(key, value)),
        [b"put", key, value, b"ttl", seconds] => put_ttl(key, value, seconds),
        [b"del", key] => Some(Command::Del(key)),
        [b"get", key] => Some(Command::Get(key)),
        [b"scan"] => Some(Command::Scan),
        [b"count"] => Some(Command::Count(b"")),
        [b"count", prefix] => Some(Command::Count(prefix)),
        [b"compact"] => Some(Command::Compact),
        [b"load"] => Some(Command::Load),
        _ => None,
    }
}

// rule: E6 v1
fn put_ttl<'a>(key: &'a [u8], value: &'a [u8], seconds: &[u8]) -> Option<Command<'a>> {
    // Rust would also read `+5`.
    let digits = str::from_utf8(seconds).ok().filter(|s| s.bytes().all(|b| b.is_ascii_digit()))?;
    let seconds = digits.parse().ok().filter(|s| (1..=MAX_TTL).contains(s))?;
    Some(Command::PutTtl(key, value, seconds))
}

fn store_error(e: impl Display) -> ExitCode {
    eprintln!("minikv: {e}");
    ExitCode::from(3)
}

fn wrong_usage(why: &str) -> ExitCode {
    eprintln!("{why}");
    ExitCode::from(2)
}

fn node(dir: &Path, id: &[u8], addrs: &[u8]) -> ExitCode {
    let id = str::from_utf8(id).ok().and_then(|id| id.parse().ok());
    let addrs: Option<Vec<String>> = str::from_utf8(addrs).ok().map(|a| a.split(',').map(String::from).collect());
    let (Some(id), Some(addrs)) = (id, addrs) else { return wrong_usage(USAGE) };
    let has_port = |a: &String| a.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok());
    // Raft numbers its nodes with one byte.
    if usize::from(id) >= addrs.len() || addrs.len() > 256 || !addrs.iter().all(has_port) {
        return wrong_usage(USAGE);
    }
    let run = || {
        // N5: before `lock` adds its file, and again when no other process can start a store.
        refuse_plain_store(dir)?;
        let _lock = lock(dir)?;
        refuse_plain_store(dir)?;
        minikv::node::run(dir, id, &addrs, Flags::new())
    };
    let Err(e) = run();
    store_error(e)
}

/// A node writes `raft` before its store, so a store without one is not a node's.
// rule: N5 v2
fn refuse_plain_store(dir: &Path) -> io::Result<()> {
    if !dir.join("raft").try_exists()? && has_store(dir)? {
        return Err(io::Error::other("this folder holds a store that belongs to no node"));
    }
    Ok(())
}

/// A folder that can't be looked into is an error, and not one without a store.
// rule: S21 v2
fn has_store(dir: &Path) -> io::Result<bool> {
    any_of(dir, &["wal", "wal.synced", "snapshot"], |_| true)
}

/// Whether one of these names is there and `counts`.
fn any_of(dir: &Path, names: &[&str], counts: impl Fn(&Metadata) -> bool) -> io::Result<bool> {
    for name in names {
        match dir.join(name).metadata() {
            Ok(found) if counts(&found) => return Ok(true),
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(io::Error::new(e.kind(), format!("can't look for {name}: {e}")));
            }
            _ => {}
        }
    }
    Ok(false)
}

/// Takes the folder, and creates it if needed. The caller has it until the file is dropped.
// rule: E1 v1
fn lock(dir: &Path) -> io::Result<File> {
    FsDisk::open(dir)?;
    // `Store::open` may replace the log. Under another running process that would lose writes
    // it goes on to acknowledge (E1). The system frees the lock when a process dies.
    let path = dir.join("lock");
    // Behind a link is somebody else's file. Nothing is written into `lock`, so nothing is emptied either.
    if path.symlink_metadata().is_ok_and(|found| !found.is_file()) {
        return Err(io::Error::other("lock is a link or a folder, and not a file of this store"));
    }
    let lock = File::options().write(true).create(true).truncate(false).open(path)?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::Error(e) => e,
        TryLockError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, "another process is using this store"),
    })?;
    Ok(lock)
}

// rule: N2 v1
fn run(dir: &Path, command: Command) -> Result<ExitCode, Error> {
    let _lock = lock(dir)?;
    // N2: a write of its own would shift every later one of a node.
    if command.writes() && dir.join("raft").try_exists()? {
        return Err(io::Error::other("this store belongs to a node, which takes the writes").into());
    }
    let mut store = Store::open(FsDisk::open(dir)?)?;
    carry_out(&mut store, command, &mut BufWriter::new(io::stdout().lock()))
}

/// The store is open here, so nothing is printed about one that is damaged or in use (E4).
// rule: E4 v1
fn carry_out(store: &mut Store<FsDisk>, command: Command, out: &mut impl Write) -> Result<ExitCode, Error> {
    match command {
        Command::Get(key) => get(store, key, out),
        Command::Scan => scan(store, out),
        Command::Count(prefix) => count(store, prefix, out),
        Command::Load => load(store, out),
        change => acknowledge(store, change, out).map(|()| ExitCode::SUCCESS),
    }
}

/// Unlike the other commands it creates no folder, so that a mistyped name is no empty store.
// rule: S20 v3, S21 v2
fn repair(dir: &Path) -> Result<ExitCode, Error> {
    if !has_store(dir)? {
        return Err(Error::Invalid("there is no store in this folder to repair"));
    }
    let _lock = lock(dir)?;
    let (store, set_aside) = Store::repair(FsDisk::open(dir)?)?;
    let said = writeln!(io::stdout(), "ok {}", store.last_seq());
    let Some(set_aside) = set_aside else { return Ok(said.map(|()| ExitCode::SUCCESS)?) };
    // Like an error of the repair itself: one line that says everything.
    said.map_err(|e| io::Error::new(e.kind(), format!("{e}; {set_aside}; run repair again")))?;
    // The store is repaired either way, so a closed stderr is no reason to stop.
    let _ = writeln!(io::stderr(), "minikv: {set_aside}");
    Ok(ExitCode::SUCCESS)
}

fn get(store: &Store<FsDisk>, key: &[u8], out: &mut impl Write) -> Result<ExitCode, Error> {
    let Some(value) = store.get(key) else { return Ok(ExitCode::from(1)) };
    out.write_all(value)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

fn scan(store: &Store<FsDisk>, out: &mut impl Write) -> Result<ExitCode, Error> {
    for (key, value) in store.scan(b"", None) {
        out.write_all(&[&key[..], b"\t", &value, b"\n"].concat())?;
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

/// The keys are sorted, so those that start with `prefix` stand together, from `prefix` on.
// rule: E2 v1, E3 v1
fn count(store: &Store<FsDisk>, prefix: &[u8], out: &mut impl Write) -> Result<ExitCode, Error> {
    let pairs = store.scan(prefix, None);
    let number = pairs.iter().take_while(|(key, _)| key.starts_with(prefix)).count();
    writeln!(out, "{number}")?;
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

/// Makes the changes that come in on stdin, one per line.
fn load(store: &mut Store<FsDisk>, out: &mut impl Write) -> Result<ExitCode, Error> {
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        let Some(change) = parse_change(&line) else {
            return Ok(wrong_usage("load takes the lines: put K V | put K V ttl SECONDS | del K | compact"));
        };
        acknowledge(store, change, out)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn parse_change(line: &[u8]) -> Option<Command<'_>> {
    let mut words = line.splitn(3, |b| *b == b' ');
    match (words.next(), words.next(), words.next()) {
        (Some(b"put"), Some(key), Some(value)) => parse_put(key, value),
        (Some(b"del"), Some(key), None) => Some(Command::Del(key)),
        (Some(b"compact"), None, None) => Some(Command::Compact),
        _ => None,
    }
}

/// `text` is all that comes after the key.
// rule: E5 v2
fn parse_put<'a>(key: &'a [u8], text: &'a [u8]) -> Option<Command<'a>> {
    let mut words = text.rsplitn(3, |b| *b == b' ');
    match (words.next(), words.next(), words.next()) {
        // The seconds can be missing here. That is a wrong time too (E6).
        (Some(seconds), Some(b"ttl"), Some(value)) => put_ttl(key, value, seconds),
        _ => Some(Command::Put(key, text)),
    }
}

/// Makes one change, and prints `ok` only once it is durable (E1).
// rule: E1 v1
fn acknowledge(store: &mut Store<FsDisk>, change: Command, out: &mut impl Write) -> Result<(), Error> {
    match change {
        Command::Put(key, value) => store.put(key, value).map(drop),
        Command::PutTtl(key, value, seconds) => store.put_ttl(key, value, seconds).map(drop),
        Command::Del(key) => store.delete(key).map(drop),
        _ => store.compact(),
    }?;
    store.sync()?;
    writeln!(out, "ok {}", store.last_seq())?;
    // Now, because whoever feeds `load` may be waiting for it.
    Ok(out.flush()?)
}
