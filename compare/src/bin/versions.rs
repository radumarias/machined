//! The previous version and this one, side by side, on the same random work.
//!
//!     versions <lives> [check=call]...        a difference that is intended, like same_answers=scan
//!
//! Four checks:
//! * `same_answers`: with no crash, both give the same answer to every call.
//! * `new_opens_old`: after a crash, this version opens what the previous one left behind.
//! * `old_opens_new`: the other way round. Without it, going back to the previous version
//!   after a release loses data, and no flag can help.
//! * `raft_files`: each version reads the term, the vote and the log that the other one saved.
//!
//! The version that took over also writes, and both must read the mixed result.
//! Two versions may keep a different part of the unsynced writes after a crash, and both be
//! right. So after a crash neither is compared with the other, only with the rules S3 and S4.

use compare::disk_for_both;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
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

/// Term, vote and log.
type RaftState = (u64, Option<u8>, Vec<(u64, Vec<u8>)>);

/// One write, in a form that belongs to neither version. `None` deletes.
type Write = Vec<(Vec<u8>, Option<Vec<u8>>)>;

/// A store of either version, seen through the calls both have.
macro_rules! version {
    ($name:ident, $krate:ident) => {
        mod $name {
            use super::*;
            use $krate::{codec::Op, store::Store};
            use $krate::raft::{Entry, Envelope, Msg, Node};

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

            fn raft(disk: &SimDisk) -> Result<Node<Shared>, String> {
                Node::open(0, vec![1, 2], Shared(disk.clone())).map_err(|e| format!("does not open: {e:?}"))
            }

            /// What the files of a replication node say.
            pub fn raft_state(disk: &SimDisk) -> Result<RaftState, String> {
                raft(disk).map(|n| saved(&n))
            }

            fn saved(n: &Node<Shared>) -> RaftState {
                let log = (1..=n.last_index()).filter_map(|i| n.entry(i)).map(|e| (e.term, e.data.clone())).collect();
                (n.term(), n.voted_for(), log)
            }

            /// Some elections, votes and entries from a leader, conflicts included. R4 says that all of
            /// it is saved by the end of each call.
            pub fn raft_work(disk: &SimDisk, rng: &mut Rng) -> Result<RaftState, String> {
                let mut n = raft(disk)?;
                for _ in 0..rng.below(12) {
                    let term = n.term() + rng.below(2) as u64;
                    let msg = match rng.below(4) {
                        0 => {
                            n.campaign().map_err(|e| format!("{e:?}"))?;
                            continue;
                        }
                        1 => Msg::RequestVote { term, last_index: 99, last_term: 99 },
                        _ => {
                            let prev = rng.below(n.last_index() as usize + 1) as u64;
                            let prev_term = n.entry(prev).map_or(0, |e| e.term);
                            let entries = (0..rng.below(4)).map(|_| Entry { term, data: rng.bytes(9) }).collect();
                            Msg::Append { term, prev_index: prev, prev_term, entries, commit: 0 }
                        }
                    };
                    n.step(Envelope { from: 1, to: 0, msg }).map_err(|e| format!("{e:?}"))?;
                }
                Ok(saved(&n))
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

/// The intended differences, each with whether it was seen.
struct Intended(Vec<(String, Cell<bool>)>);

impl Intended {
    fn covers(&self, check: &str, call: &str) -> bool {
        self.0.iter().filter(|(i, _)| *i == format!("{check}={call}")).inspect(|(_, seen)| seen.set(true)).count() > 0
    }

    /// An intended difference in one call excuses that call only, and the life goes on.
    fn same<T: PartialEq + std::fmt::Debug>(&self, call: &str, old: T, new: T) -> Result<(), Difference> {
        if old == new || self.covers("same_answers", call) {
            return Ok(());
        }
        let short = |v: T| format!("{v:?}").chars().take(120).collect::<String>();
        Err(differ("same_answers", format!("{call}: the previous version says {}, this one {}", short(old), short(new))))
    }

    /// For the checks on files, the call is always `open`.
    fn files(&self, check: &'static str, result: Result<(), String>) -> Result<(), Difference> {
        match result {
            Err(e) if !self.covers(check, "open") => Err(differ(check, e)),
            _ => Ok(()),
        }
    }

    /// The result of `goes_on`, with the check for each of the two versions.
    fn after_a_change(&self, result: Result<(), (bool, String)>, taker: &'static str, other: &'static str) -> Result<(), Difference> {
        match result {
            Err((false, e)) => self.files(taker, Err(e)),
            Err((true, e)) => self.files(other, Err(format!("after the other version wrote to these files: {e}"))),
            Ok(()) => Ok(()),
        }
    }
}

/// The version that took over writes some more, and then both can read all of it. An error says
/// whether it is the other version that can't.
macro_rules! goes_on {
    ($taker:ident, $other:ident, $disk:expr, $history:expr) => {
        (|| {
            let own = |e: String| (false, e);
            let mut store = $taker::Version::open($disk).map_err(own)?;
            $history.allows(store.state()).map_err(own)?;
            for i in 0..3u8 {
                store.write(&vec![(vec![b'z', i], Some(vec![i; 5]))]).map_err(own)?;
            }
            store.sync().map_err(own)?;
            let wanted = store.state();
            for (other, state) in [(false, $taker::Version::open($disk).map(|v| v.state())), (true, $other::Version::open($disk).map(|v| v.state()))] {
                let state = state.map_err(|e| (other, e))?;
                if state != wanted {
                    return Err((other, "it reads something else".to_string()));
                }
            }
            Ok(())
        })()
    };
}

fn raft_life(seed: u64) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let disk = SimDisk::new();
    for turn in 0..4 {
        let (writer, wanted) = if (seed + turn) % 2 == 0 {
            ("the previous version", old::raft_work(&disk, &mut rng)?)
        } else {
            ("this version", new::raft_work(&disk, &mut rng)?)
        };
        disk.crash(&mut rng);
        for (reader, state) in [("the previous version", old::raft_state(&disk)?), ("this version", new::raft_state(&disk)?)] {
            if state != wanted {
                return Err(format!("{writer} saved {wanted:?}, and {reader} reads {state:?}").chars().take(300).collect());
            }
        }
    }
    Ok(())
}

fn life(seed: u64, intended: &Intended) -> Result<(), Difference> {
    intended.files("raft_files", raft_life(seed))?;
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
                intended.same("write", old.write(&write), new.write(&write))?;
                let (seq, pairs) = new.state();
                history.states.insert(seq, pairs);
            }
            60..=74 => {
                intended.same("sync", old.sync(), new.sync())?;
                history.synced = new.state().0;
            }
            75..=81 => {
                intended.same("compact", old.compact(), new.compact())?;
                history.synced = new.state().0;
            }
            82..=93 => {
                let (from, to) = (random_key(&mut rng), random_key(&mut rng));
                intended.same("get and scan", old.look(&from, &to), new.look(&from, &to))?;
            }
            _ => {
                (old, new) = match (old::Version::open(&old_disk), new::Version::open(&new_disk)) {
                    (Ok(old), Ok(new)) => (old, new),
                    (old, new) => {
                        intended.same("reopen", old.map(|v| v.state()), new.map(|v| v.state()))?;
                        return Ok(());
                    }
                };
            }
        }
        intended.same("state", old.state(), new.state())?;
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
    let taken_over = goes_on!(new, old, &old_disk, history);
    intended.after_a_change(taken_over, "new_opens_old", "old_opens_new")?;
    let gone_back = goes_on!(old, new, &new_disk, history);
    intended.after_a_change(gone_back, "old_opens_new", "new_opens_old")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lives: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(5000);
    let intended = Intended(args.into_iter().skip(1).map(|a| (a, Cell::new(false))).collect());
    let mut seen: BTreeMap<&str, (u64, u64, String)> = BTreeMap::new();
    std::panic::set_hook(Box::new(|_| {}));
    for seed in 0..lives {
        let result = catch_unwind(AssertUnwindSafe(|| life(seed, &intended))).unwrap_or_else(|panic| {
            let why = panic.downcast_ref::<String>().cloned().or(panic.downcast_ref::<&str>().map(|s| s.to_string()));
            Err(differ("no_panic", why.unwrap_or_default()))
        });
        if let Err(d) = result {
            seen.entry(d.check).or_insert((0, seed, d.what)).0 += 1;
        }
    }
    for check in ["no_panic", "same_answers", "new_opens_old", "old_opens_new", "raft_files"] {
        match seen.get(check) {
            None => println!("{check}: ok"),
            Some((count, seed, what)) => println!("{check}: FAILED in {count} of {lives} lives, first with seed {seed}: {what}"),
        }
    }
    if !seen.is_empty() {
        println!("A life stops at its first difference, so an ok above can hide a second one.");
    }
    for (name, seen) in &intended.0 {
        println!("intended difference {name}: {}", if seen.get() { "seen" } else { "declared, but never seen" });
    }
    std::process::exit(!seen.is_empty() as i32);
}
