//! The previous version and this one, side by side, on the same random work.
//!
//!     versions <lives> [allowed difference]...
//!
//! Three checks:
//! * `same_answers`: with no crash, both give the same answer to every call.
//! * `new_opens_old`: after a crash, this version opens what the previous one left behind.
//! * `old_opens_new`: the other way round. Without it, going back to the previous version
//!   after a release loses data, and no flag can help.
//!
//! Two versions may keep a different part of the unsynced writes after a crash, and both be
//! right. So after a crash neither is compared with the other, only with the rules S3 and S4.

use compare::disk_for_both;
use std::collections::BTreeMap;
use std::io;
use testkit::{Rng, SimDisk};

#[derive(Clone)]
struct Shared(SimDisk);

impl Shared {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        minikv::disk::Disk::read(&self.0, name)
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        minikv::disk::Disk::append(&mut self.0, name, data)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        minikv::disk::Disk::truncate(&mut self.0, name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        minikv::disk::Disk::sync(&mut self.0, name)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        minikv::disk::Disk::rename(&mut self.0, from, to)
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        minikv::disk::Disk::remove(&mut self.0, name)
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        minikv::disk::Disk::sync_dir(&mut self.0)
    }
}
disk_for_both!(Shared);

type Pairs = Vec<(Vec<u8>, Vec<u8>)>;

/// One write, in a form that belongs to neither version. `None` deletes.
type Write = Vec<(Vec<u8>, Option<Vec<u8>>)>;

/// A store of either version, seen through the calls both have.
macro_rules! version {
    ($name:ident, $krate:ident) => {
        mod $name {
            use super::*;
            use $krate::{codec::Op, store::Store};

            pub struct Version(pub Store<Shared>);

            /// The kind of error. Its words may change.
            fn kind<T>(result: Result<T, $krate::store::Error>) -> Result<T, String> {
                result.map_err(|e| format!("{e:?}").split(['(', '{', ' ']).next().unwrap_or_default().to_string())
            }

            impl Version {
                pub fn open(disk: &SimDisk) -> Result<Self, String> {
                    Store::open(Shared(disk.clone())).map(Version).map_err(|e| format!("does not open: {e:?}"))
                }
                pub fn write(&mut self, ops: &Write) -> Result<u64, String> {
                    let op = |(key, value): &(Vec<u8>, Option<Vec<u8>>)| match value {
                        Some(value) => Op::Put { key: key.clone(), value: value.clone() },
                        None => Op::Delete { key: key.clone() },
                    };
                    kind(self.0.write(ops.iter().map(op).collect()))
                }
                pub fn sync(&mut self) -> Result<(), String> {
                    kind(self.0.sync())
                }
                pub fn compact(&mut self) -> Result<(), String> {
                    kind(self.0.compact())
                }
                pub fn state(&self) -> (u64, Pairs) {
                    (self.0.last_seq(), self.0.scan(b"", None))
                }
                pub fn look(&self, from: &[u8], to: &[u8]) -> (Option<Vec<u8>>, Pairs) {
                    (self.0.get(from).map(<[u8]>::to_vec), self.0.scan(from, Some(to)))
                }
            }
        }
    };
}
version!(old, minikv_prev);
version!(new, minikv);

fn random_key(rng: &mut Rng) -> Vec<u8> {
    match rng.below(40) {
        0 => vec![],
        1 => vec![b'k'; 1025],
        _ => vec![b'a' + rng.below(6) as u8; 1 + rng.below(3)],
    }
}

fn random_write(rng: &mut Rng) -> Write {
    let count = if rng.percent(25) { rng.below(5) } else { 1 };
    let one = |rng: &mut Rng| {
        let key = random_key(rng);
        let len = if rng.percent(5) { 3000 } else { rng.below(20) };
        (key, rng.percent(75).then(|| rng.bytes(len)))
    };
    (0..count).map(|_| one(rng)).collect()
}

/// Every state the store went through, by the number of its last write.
#[derive(Default)]
struct History {
    states: BTreeMap<u64, Pairs>,
    synced: u64,
}

impl History {
    /// S3 and S4: what came back is a state from the past, and no synced write is missing.
    fn allows(&self, (seq, pairs): (u64, Pairs)) -> Result<(), String> {
        if seq < self.synced {
            return Err(format!("S4: write {} was synced, but only {seq} came back", self.synced));
        }
        match self.states.get(&seq) {
            None => Err(format!("S3: it says that there were {seq} writes")),
            Some(state) if *state != pairs => Err(format!("S3: the state is not the one after write {seq}")),
            _ => Ok(()),
        }
    }
}

struct Difference {
    check: &'static str,
    what: String,
}

fn differ(check: &'static str, what: impl Into<String>) -> Difference {
    Difference { check, what: what.into() }
}

fn same<T: PartialEq + std::fmt::Debug>(call: &str, old: T, new: T) -> Result<(), Difference> {
    if old == new {
        return Ok(());
    }
    let short = |v: T| format!("{v:?}").chars().take(120).collect::<String>();
    Err(differ("same_answers", format!("{call}: the previous version says {}, this one {}", short(old), short(new))))
}

fn life(seed: u64) -> Result<(), Difference> {
    let mut rng = Rng::new(seed);
    let (old_disk, new_disk) = (SimDisk::new(), SimDisk::new());
    let mut old = old::Version::open(&old_disk).map_err(|e| differ("same_answers", format!("the previous version {e}")))?;
    let mut new = new::Version::open(&new_disk).map_err(|e| differ("same_answers", format!("this version {e}")))?;
    let mut history = History::default();
    history.states.insert(0, vec![]);

    for _ in 0..rng.below(60) {
        match rng.below(100) {
            0..=59 => {
                let write = random_write(&mut rng);
                same("write", old.write(&write), new.write(&write))?;
                let (seq, pairs) = new.state();
                history.states.insert(seq, pairs);
            }
            60..=74 => {
                same("sync", old.sync(), new.sync())?;
                history.synced = new.state().0;
            }
            75..=81 => {
                same("compact", old.compact(), new.compact())?;
                history.synced = new.state().0;
            }
            82..=93 => {
                let (from, to) = (random_key(&mut rng), random_key(&mut rng));
                same("get and scan", old.look(&from, &to), new.look(&from, &to))?;
            }
            _ => {
                (old, new) = match (old::Version::open(&old_disk), new::Version::open(&new_disk)) {
                    (Ok(old), Ok(new)) => (old, new),
                    (old, new) => {
                        same("reopen", old.map(|v| v.state()), new.map(|v| v.state()))?;
                        return Ok(());
                    }
                };
            }
        }
        same("state", old.state(), new.state())?;
    }

    // The power goes, for some lives in the middle of a call.
    if rng.percent(50) {
        let (write, after, call) = (random_write(&mut rng), rng.below(6) as u64, rng.below(3));
        old_disk.power_off_after(after);
        new_disk.power_off_after(after);
        let accepted = match call {
            0 => (old.write(&write).is_ok(), new.write(&write).is_ok()).1,
            1 => (old.sync().is_ok(), new.sync().is_ok()).1,
            _ => (old.compact().is_ok(), new.compact().is_ok()).1,
        };
        // A write that failed may still be there, so its result is one of the allowed states.
        if call == 0 && !accepted && !write.is_empty() {
            let last = history.states.keys().next_back().copied().unwrap_or(0);
            let mut state: BTreeMap<_, _> = history.states[&last].iter().cloned().collect();
            for (key, value) in write {
                match value {
                    Some(value) => state.insert(key, value),
                    None => state.remove(&key),
                };
            }
            history.states.insert(last + 1, state.into_iter().collect());
        } else if call == 0 {
            let (seq, pairs) = new.state();
            history.states.insert(seq, pairs);
        }
    }
    old_disk.crash(&mut rng);
    new_disk.crash(&mut rng);
    let taken_over = new::Version::open(&old_disk).and_then(|v| history.allows(v.state()));
    taken_over.map_err(|e| differ("new_opens_old", format!("this version on files of the previous one: {e}")))?;
    let gone_back = old::Version::open(&new_disk).and_then(|v| history.allows(v.state()));
    gone_back.map_err(|e| differ("old_opens_new", format!("the previous version on files of this one: {e}")))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lives: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(5000);
    let allowed = &args[1.min(args.len())..];
    let mut seen: BTreeMap<&str, (u64, u64, String)> = BTreeMap::new();
    for seed in 0..lives {
        if let Err(d) = life(seed) {
            seen.entry(d.check).or_insert((0, seed, d.what)).0 += 1;
        }
    }
    let mut bad = false;
    for check in ["same_answers", "new_opens_old", "old_opens_new"] {
        let intended = allowed.iter().any(|a| a == check);
        match seen.get(check) {
            None if intended => println!("{check}: no difference in {lives} lives, though one was declared"),
            None => println!("{check}: ok in {lives} lives"),
            Some((count, seed, what)) => {
                bad |= !intended;
                println!("{check}: {} in {count} of {lives} lives, first with seed {seed}: {what}", if intended { "differs as declared" } else { "FAILED" });
            }
        }
    }
    std::process::exit(bad as i32);
}
