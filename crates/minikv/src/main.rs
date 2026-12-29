//! The command line. Sections 5 and 6 of `human/contracts/CONTRACTS.md`.

use minikv::disk::FsDisk;
use minikv::store::{Error, SetAside, Store};
use std::fs::{File, TryLockError};
use std::io::{self, BufRead, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: minikv <dir> put K V | del K | get K | scan | compact | load | repair
       minikv <dir> node <id> <addr>,<addr>,...    (id: this node's place in the list, from 0)";

enum Command<'a> {
    Put(&'a [u8], &'a [u8]),
    Del(&'a [u8]),
    Get(&'a [u8]),
    Scan,
    Compact,
    Load,
}

impl Command<'_> {
    fn writes(&self) -> bool {
        matches!(self, Command::Put(..) | Command::Del(_) | Command::Load)
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let bytes: Vec<&[u8]> = args.iter().map(|a| a.as_encoded_bytes()).collect();
    let command = match bytes[..] {
        [_, b"put", key, value] => Command::Put(key, value),
        [_, b"del", key] => Command::Del(key),
        [_, b"get", key] => Command::Get(key),
        [_, b"scan"] => Command::Scan,
        [_, b"compact"] => Command::Compact,
        [_, b"load"] => Command::Load,
        [_, b"repair"] => return repair(args[0].as_ref()).unwrap_or_else(store_error),
        [_, b"node", id, addrs] => return node(args[0].as_ref(), id, addrs),
        _ => return wrong_usage(USAGE),
    };
    run(args[0].as_ref(), command).unwrap_or_else(store_error)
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
        // N5: before `lock` adds its file, and again when no other process can start a store.
        refuse_plain_store(dir)?;
        let _lock = lock(dir)?;
        refuse_plain_store(dir)?;
        minikv::node::run(dir, id, &addrs)
    };
    let Err(e) = run();
    store_error(e)
}

/// A node writes `raft` before its store, so a store without one is not a node's.
// rule: N5 v2
fn refuse_plain_store(dir: &Path) -> io::Result<()> {
    if !dir.join("raft").exists() && has_store(dir) {
        return Err(io::Error::other("this folder holds a store that belongs to no node"));
    }
    Ok(())
}

fn has_store(dir: &Path) -> bool {
    ["wal", "wal.synced", "snapshot"].iter().any(|name| dir.join(name).exists())
}

/// Takes the folder, and creates it if needed. The caller has it until the file is dropped.
// rule: E1 v1
fn lock(dir: &Path) -> io::Result<File> {
    FsDisk::open(dir)?;
    // `Store::open` may replace the log. Under another running process that would lose writes
    // it goes on to acknowledge (E1). The system frees the lock when a process dies.
    let lock = File::create(dir.join("lock"))?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::Error(e) => e,
        TryLockError::WouldBlock => io::Error::other("another process is using this store"),
    })?;
    Ok(lock)
}

// rule: N2 v1
fn run(dir: &Path, command: Command) -> Result<ExitCode, Error> {
    let _lock = lock(dir)?;
    // N2: a write of its own would shift every later one of a node.
    if command.writes() && dir.join("raft").exists() {
        return Err(io::Error::other("this store belongs to a node, which takes the writes").into());
    }
    let mut store = Store::open(FsDisk::open(dir)?)?;
    let mut out = BufWriter::new(io::stdout().lock());
    match command {
        Command::Get(key) => get(&store, key, &mut out),
        Command::Scan => scan(&store, &mut out),
        Command::Load => load(&mut store, &mut out),
        change => acknowledge(&mut store, change, &mut out).map(|()| ExitCode::SUCCESS),
    }
}

/// Unlike the other commands it creates no folder, so that a mistyped name is no empty store.
// rule: S20 v1, S21 v1
fn repair(dir: &Path) -> Result<ExitCode, Error> {
    if !has_store(dir) {
        return Err(Error::Invalid("there is no store in this folder to repair"));
    }
    let _lock = lock(dir)?;
    let (store, set_aside) = Store::repair(FsDisk::open(dir)?)?;
    if let Some(SetAside { number, given_up }) = set_aside {
        let lost = lost(given_up);
        // The store is repaired either way, so a closed stderr is no reason to stop.
        let _ = writeln!(io::stderr(), "minikv: files were set aside with the number {number}, and {lost}");
    }
    writeln!(io::stdout(), "ok {}", store.last_seq())?;
    Ok(ExitCode::SUCCESS)
}

// rule: S20 v1
fn lost(given_up: Option<u64>) -> String {
    match given_up {
        Some(1) => "at least 1 write was given up".into(),
        Some(n) => format!("at least {n} writes were given up"),
        None => "minikv can't tell whether writes are missing".into(),
    }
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

/// Makes the changes that come in on stdin, one per line.
fn load(store: &mut Store<FsDisk>, out: &mut impl Write) -> Result<ExitCode, Error> {
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        let Some(change) = parse_change(&line) else {
            return Ok(wrong_usage("load takes the lines: put K V | del K | compact"));
        };
        acknowledge(store, change, out)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn parse_change(line: &[u8]) -> Option<Command<'_>> {
    let mut words = line.splitn(3, |b| *b == b' ');
    match (words.next(), words.next(), words.next()) {
        (Some(b"put"), Some(key), Some(value)) => Some(Command::Put(key, value)),
        (Some(b"del"), Some(key), None) => Some(Command::Del(key)),
        (Some(b"compact"), None, None) => Some(Command::Compact),
        _ => None,
    }
}

/// Makes one change, and prints `ok` only once it is durable (E1).
// rule: E1 v1
fn acknowledge(store: &mut Store<FsDisk>, change: Command, out: &mut impl Write) -> Result<(), Error> {
    match change {
        Command::Put(key, value) => store.put(key, value).map(drop)?,
        Command::Del(key) => store.delete(key).map(drop)?,
        _ => store.compact()?,
    }
    store.sync()?;
    writeln!(out, "ok {}", store.last_seq())?;
    // Now, because whoever feeds `load` may be waiting for it.
    Ok(out.flush()?)
}
