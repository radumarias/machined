//! One seeded life of a store: writes, batches, syncs, compactions, reopens, disk errors
//! and power cuts at any moment, while time passes and keys end, checked against the reference after each step.

use crate::{to_ref, Rng, SimClock, SimDisk};
use minikv::codec::Op;
use minikv::store::{Error, Store};

#[derive(Default, Debug)]
pub struct Stats {
    pub writes: u64,
    pub crashes: u64,
    pub disk_errors: u64,
    pub compactions: u64,
}

macro_rules! ensure {
    ($cond:expr, $($why:tt)*) => { if !$cond { return Err(format!($($why)*)); } };
}

pub fn random_op(rng: &mut Rng) -> Op {
    let key = vec![b'a' + rng.below(6) as u8; 1 + rng.below(3)];
    if rng.percent(75) {
        let len = if rng.percent(5) { 3000 } else { rng.below(20) };
        Op::Put { key, value: rng.bytes(len) }
    } else {
        Op::Delete { key }
    }
}

/// Like `random_op`, and some puts end soon, right now, or have ended already.
pub fn random_op_at(rng: &mut Rng, now: u64) -> Op {
    match random_op(rng) {
        Op::Put { key, value } if rng.percent(40) => Op::PutUntil { key, value, ends: now - 500 + rng.below(6000) as u64 },
        op => op,
    }
}

/// S1, S3 and S4 after a reopen: the state is that of some prefix `p` in `at_least..=written`.
// rule: S3 v1, S4 v1
pub fn check_recovered(store: &Store<SimDisk>, model: &mut reference::Store, at_least: u64) -> Result<u64, String> {
    let p = store.last_seq();
    ensure!(p >= at_least, "S4: synced write {at_least} is lost, only {p} came back");
    ensure!(p <= model.last_seq(), "S3: last_seq is {p}, but only {} writes were made", model.last_seq());
    ensure!(store.scan(b"", None) == model.state_at(p), "S3: the state is not that of the first {p} writes");
    model.crash_to(p);
    Ok(p)
}

// rule: S1 v1, S2 v1, S7 v2, S8 v1, S10 v1, S11 v1, S12 v1
pub fn run(seed: u64) -> Result<Stats, String> {
    let mut rng = Rng::new(seed);
    let mut stats = Stats::default();
    let disk = SimDisk::new();
    let clock = SimClock::at(1_800_000_000_000);
    let mut model = reference::Store::at(clock.now());
    let mut synced = 0u64;
    let mut store = Store::open_with_clock(disk.clone(), clock.for_store()).map_err(|e| format!("a new store does not open: {e:?}"))?;
    let mut failed = false;

    for step in 0..80 {
        let at = |why: String| format!("seed {seed}, step {step}: {why}");
        // It goes on whatever happens to the store.
        if rng.percent(30) {
            clock.wait(rng.below(2000) as u64);
            model.now = clock.now();
        }
        match rng.below(100) {
            0..=54 => {
                let count = if rng.percent(25) { 1 + rng.below(4) } else { 1 };
                let ops: Vec<Op> = (0..count).map(|_| random_op_at(&mut rng, clock.now())).collect();
                let result = store.write(ops.clone());
                if failed {
                    ensure!(matches!(result, Err(Error::Poisoned)), "{}", at(format!("S7: write after a failure gave {result:?}")));
                    continue;
                }
                // A write whose disk call failed may or may not be there after a crash.
                let expected = model.write(ops.iter().map(to_ref).collect()).unwrap();
                stats.writes += 1;
                match result {
                    Ok(seq) => ensure!(seq == expected, "{}", at(format!("S2: got seq {seq}, expected {expected}"))),
                    Err(Error::Io(_)) => failed = true,
                    Err(e) => return Err(at(format!("unexpected {e:?}"))),
                }
            }
            55..=69 => match store.sync() {
                Ok(()) => {
                    ensure!(!failed, "{}", at("S7: sync after a failure said Ok".into()));
                    synced = model.last_seq();
                }
                Err(Error::Poisoned) if failed => {}
                Err(Error::Io(_)) if !failed => failed = true,
                Err(e) => return Err(at(format!("sync: unexpected {e:?}"))),
            },
            70..=77 => match store.compact() {
                Ok(()) => {
                    ensure!(!failed, "{}", at("S7: compact after a failure said Ok".into()));
                    stats.compactions += 1;
                    synced = model.last_seq();
                    ensure!(disk.file("wal").unwrap_or_default().is_empty(), "{}", at("S8: the log is not empty".into()));
                }
                Err(Error::Poisoned) if failed => {}
                Err(Error::Io(_)) if !failed => failed = true,
                Err(e) => return Err(at(format!("compact: unexpected {e:?}"))),
            },
            78..=83 if !failed => {
                let (writes, state) = (model.last_seq(), model.state_at(model.last_seq()));
                ensure!(store.last_seq() == writes, "{}", at("S2: wrong last_seq".into()));
                ensure!(store.scan(b"", None) == state, "{}", at("S1: scan differs from the reference".into()));
            }
            84..=87 if !failed => {
                // The process restarts, the machine does not: nothing may be lost.
                disk.clear_fault();
                drop(store);
                store = Store::open_with_clock(disk.clone(), clock.for_store()).map_err(|e| at(format!("clean reopen: {e:?}")))?;
                let all = model.last_seq();
                check_recovered(&store, &mut model, all).map_err(at)?;
            }
            88..=91 if !failed => disk.error_after(rng.below(6) as u64),
            92..=95 if !failed => disk.power_off_after(rng.below(8) as u64),
            _ => {
                drop(store);
                stats.crashes += 1;
                stats.disk_errors += failed as u64;
                // Sometimes only the process restarts after a disk error (decision 5).
                if failed && !disk.is_off() && rng.percent(30) {
                    disk.clear_fault();
                } else {
                    disk.crash(&mut rng);
                }
                failed = false;
                // Power can fail again while the store recovers.
                store = loop {
                    if rng.percent(25) {
                        disk.power_off_after(rng.below(3) as u64);
                    }
                    match Store::open_with_clock(disk.clone(), clock.for_store()) {
                        Ok(store) => break store,
                        Err(Error::Io(_)) => disk.crash(&mut rng),
                        Err(e) => return Err(at(format!("reopen after a crash: {e:?}"))),
                    }
                };
                disk.clear_fault();
                check_recovered(&store, &mut model, synced).map_err(at)?;
            }
        }
    }
    Ok(stats)
}
