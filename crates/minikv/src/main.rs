//! The command line.

use minikv::backup::{backup, refuse_unfinished};
use minikv::disk::FsDisk;
use minikv::flags::Flags;
use minikv::store::{Error, Store, MAX_TTL};
use std::fs::{File, TryLockError};
use std::io::{self, BufRead, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: minikv <dir> put K V | put K V ttl SECONDS | del K | get K | scan | count [PREFIX] | compact | load | repair | backup FOLDER
       minikv <dir> node <id> <addr>,<addr>,...    (id: this node's place in the list, from 0)
SECONDS is a whole number from 1 to 1000000000. FOLDER is a new name for the copy.";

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
        return back_up(args[0].as_ref(), args[2].as_ref()).unwrap_or_else(store_error);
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

fn put_ttl<'a>(key: &'a [u8], value: &'a [u8], seconds: &[u8]) -> Option<Command<'a>> {
    // Rust would also read `+5`.
    let digits = str::from_utf8(seconds).ok().filter(|s| s.bytes().all(|b| b.is_ascii_digit()))?;
    let seconds = digits.parse().ok().filter(|s| (1..=MAX_TTL).contains(s))?;
    Some(Command::PutTtl(key, value, seconds))
}

fn store_error(e: Error) -> ExitCode {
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
        refuse_unfinished(dir)?;
        // before `lock` adds its file, and again when no other process can start a store.
        refuse_plain_store(dir)?;
        let _lock = lock(dir)?;
        refuse_plain_store(dir)?;
        minikv::node::run(dir, id, &addrs, Flags::new())
    };
    let Err(e) = run();
    store_error(e)
}

/// A node writes `raft` before its store, so a store without one is not a node's.
fn refuse_plain_store(dir: &Path) -> io::Result<()> {
    if !dir.join("raft").try_exists()? && has_store(dir)? {
        return Err(io::Error::other("this folder holds a store that belongs to no node"));
    }
    Ok(())
}

/// A folder that can't be looked into is an error, and not one without a store.
fn has_store(dir: &Path) -> io::Result<bool> {
    for name in ["wal", "wal.synced", "snapshot"] {
        let exists = dir.join(name).try_exists();
        if exists.map_err(|e| io::Error::new(e.kind(), format!("can't look for {name}: {e}")))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes the folder, and creates it if needed. The caller has it until the file is dropped.
fn lock(dir: &Path) -> io::Result<File> {
    refuse_unfinished(dir)?;
    FsDisk::open(dir)?;
    // `Store::open` may replace the log. Under another running process that would lose writes
    // it goes on to acknowledge. The system frees the lock when a process dies.
    let lock = File::create(dir.join("lock"))?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::Error(e) => e,
        TryLockError::WouldBlock => io::Error::other("another process is using this store"),
    })?;
    Ok(lock)
}

fn run(dir: &Path, command: Command) -> Result<ExitCode, Error> {
    let _lock = lock(dir)?;
    // a write of its own would shift every later one of a node.
    if command.writes() && dir.join("raft").try_exists()? {
        return Err(io::Error::other("this store belongs to a node, which takes the writes").into());
    }
    let mut store = Store::open(FsDisk::open(dir)?)?;
    carry_out(&mut store, command, &mut BufWriter::new(io::stdout().lock()))
}

/// The store is open here, so nothing is printed about one that is damaged or in use.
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
fn repair(dir: &Path) -> Result<ExitCode, Error> {
    refuse_unfinished(dir)?;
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

/// Like `repair` it creates no folder, or a mistyped name would give an empty copy and an `ok`.
fn back_up(dir: &Path, target: &Path) -> Result<ExitCode, Error> {
    refuse_unfinished(dir)?;
    if !has_store(dir)? {
        return Err(Error::Invalid("there is no store in this folder to back up"));
    }
    let _lock = lock(dir)?;
    let store = Store::open(FsDisk::open(dir)?).map_err(|e| match e {
        Error::Corrupt(what) => Error::Corrupt(format!("{what}; no copy was made; run repair first")),
        other => other,
    })?;
    backup(&store, dir, target)?;
    // Whoever sees only the error has to learn that there is a copy.
    let said = writeln!(io::stdout(), "ok {}", store.last_seq());
    said.map_err(|e| io::Error::new(e.kind(), format!("{e}; the copy is whole and has its name")))?;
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
fn parse_put<'a>(key: &'a [u8], text: &'a [u8]) -> Option<Command<'a>> {
    let mut words = text.rsplitn(3, |b| *b == b' ');
    match (words.next(), words.next(), words.next()) {
        // The seconds can be missing here. That is a wrong time too.
        (Some(seconds), Some(b"ttl"), Some(value)) => put_ttl(key, value, seconds),
        _ => Some(Command::Put(key, text)),
    }
}

/// Makes one change, and prints `ok` only once it is durable.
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
