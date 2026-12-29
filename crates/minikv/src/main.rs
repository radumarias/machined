//! The command line. Section 5 of `human/contracts/CONTRACTS.md`.

use minikv::disk::FsDisk;
use minikv::store::{Error, Store};
use std::fs::{File, TryLockError};
use std::io::{self, BufRead, BufWriter, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: minikv <dir> put K V | del K | get K | scan | compact | load";

enum Command<'a> {
    Put(&'a [u8], &'a [u8]),
    Del(&'a [u8]),
    Get(&'a [u8]),
    Scan,
    Compact,
    Load,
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
        _ => return wrong_usage(USAGE),
    };
    run(&args[0], command).unwrap_or_else(|e| {
        eprintln!("minikv: {e}");
        ExitCode::from(3)
    })
}

fn wrong_usage(why: &str) -> ExitCode {
    eprintln!("{why}");
    ExitCode::from(2)
}

fn run(dir: &std::ffi::OsStr, command: Command) -> Result<ExitCode, Error> {
    let disk = FsDisk::open(dir)?;
    // `open` may replace the log. Under another running process that would lose writes
    // it goes on to acknowledge (E1). The system frees the lock when a process dies.
    let lock = File::create(std::path::Path::new(dir).join("lock"))?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::Error(e) => e,
        TryLockError::WouldBlock => io::Error::other("another process is using this store"),
    })?;
    let mut store = Store::open(disk)?;
    let mut out = BufWriter::new(io::stdout().lock());
    match command {
        Command::Get(key) => {
            let Some(value) = store.get(key) else { return Ok(ExitCode::from(1)) };
            out.write_all(value)?;
            out.write_all(b"\n")?;
        }
        Command::Scan => {
            for (key, value) in store.scan(b"", None) {
                out.write_all(&[&key[..], b"\t", &value, b"\n"].concat())?;
            }
        }
        Command::Load => {
            for line in io::stdin().lock().split(b'\n') {
                let line = line?;
                let mut words = line.splitn(3, |b| *b == b' ');
                let change = match (words.next(), words.next(), words.next()) {
                    (Some(b"put"), Some(key), Some(value)) => Command::Put(key, value),
                    (Some(b"del"), Some(key), None) => Command::Del(key),
                    (Some(b"compact"), None, None) => Command::Compact,
                    _ => return Ok(wrong_usage("load takes the lines: put K V | del K | compact")),
                };
                acknowledge(&mut store, change, &mut out)?;
            }
        }
        change => acknowledge(&mut store, change, &mut out)?,
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

/// Makes one change, and prints `ok` only once it is durable (E1).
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
