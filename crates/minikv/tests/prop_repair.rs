//! Random stores with random damage in one place, and what must be left of them. Rules S16 to S20.
//! What can still be read is worked out here from where each write ended in the log, and not by reading it again.
use minikv::codec::{decode_frame, Op};
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use testkit::store_sim::random_op_at;
use testkit::{Rng, SimClock, SimDisk};

type Pairs = Vec<(Vec<u8>, Vec<u8>)>;

/// The stores are made at this moment. It is later than the computer's, so that `repair`, which asks that one,
/// finds no key ended.
const NOW: u64 = 4_000_000_000_000;

/// What the store on this disk has now and at two later moments, when some of its keys have ended.
fn seen(disk: &SimDisk) -> Vec<Pairs> {
    let at = |now| Store::open_with_clock(disk.fork(), SimClock::at(now).for_store()).unwrap().scan(b"", None);
    [NOW, NOW + 1500, NOW + 4000].into_iter().map(at).collect()
}

struct Made {
    disk: SimDisk,
    /// The state after each write, from none on.
    states: Vec<Vec<Pairs>>,
    /// How many writes the snapshot has.
    compacted: usize,
    /// Where each write after those ends in the log.
    ends: Vec<usize>,
    /// How many writes the last note says are synced.
    synced: usize,
}

fn make(rng: &mut Rng) -> Made {
    let disk = SimDisk::new();
    let mut s = Store::open_with_clock(disk.clone(), SimClock::at(NOW).for_store()).unwrap();
    let mut made = Made { disk: disk.clone(), states: vec![seen(&disk)], compacted: 0, ends: vec![], synced: 0 };
    for _ in 0..1 + rng.below(14) {
        let ops: Vec<Op> = (0..1 + rng.below(3)).map(|_| random_op_at(rng, NOW)).collect();
        s.write(ops).unwrap();
        made.states.push(seen(&disk));
        made.ends.push(disk.file("wal").unwrap().len());
        if rng.percent(30) {
            s.sync().unwrap();
            made.synced = made.states.len() - 1;
        }
        if rng.percent(12) {
            s.compact().unwrap();
            made.compacted = made.states.len() - 1;
            made.synced = made.compacted;
            made.ends.clear();
        }
    }
    made
}

/// Other bytes at one place: changed, cut off, or put in.
fn spoil(bytes: &mut Vec<u8>, at: usize, rng: &mut Rng) {
    match rng.below(4) {
        0 => bytes.truncate(at),
        1 => bytes[at..].iter_mut().for_each(|b| *b = !*b),
        _ => bytes[at] ^= 1 + rng.below(255) as u8,
    }
}

/// Whether every entry of the note is whole. If not, S17 wants the files set aside, also when `open` takes the store.
fn is_whole(note: Option<&Vec<u8>>) -> bool {
    note.is_none_or(|bytes| bytes.chunks(24).all(|entry| decode_frame(entry).is_ok()))
}

/// Damages one file. Returns how many writes can still be read.
fn damage(made: &Made, rng: &mut Rng) -> usize {
    let all = made.states.len() - 1;
    let names: Vec<_> = made.disk.file_names().into_iter().filter(|n| !made.disk.file(n).unwrap().is_empty()).collect();
    let name = &names[rng.below(names.len())];
    let mut bytes = made.disk.file(name).unwrap();
    let at = rng.below(bytes.len());
    if name == "snapshot" && rng.percent(40) {
        // Behind the snapshot, and all of it can still be read.
        let extra = if rng.percent(50) { bytes.clone() } else { rng.bytes(1 + at) };
        made.disk.set_file(name, [bytes, extra].concat());
        return all;
    }
    if rng.percent(10) {
        let mut disk = made.disk.clone();
        disk.remove(name).unwrap();
        disk.sync_dir().unwrap();
    } else {
        spoil(&mut bytes, at, rng);
        made.disk.set_file(name, bytes.clone());
    }
    let gone = made.disk.file(name).is_none();
    match name.as_str() {
        "wal" if gone => made.compacted,
        "wal" => made.compacted + made.ends.iter().filter(|end| **end <= at).count(),
        "snapshot" => 0,
        _ => all,
    }
}

// rule: S12 v1, S16 v2, S17 v3, S18 v3, S19 v1, S20 v3
#[test]
fn s16_after_any_damage_every_write_before_it_is_there() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let made = make(&mut rng);
        let kept = if rng.percent(90) { damage(&made, &mut rng) } else { made.states.len() - 1 };
        let disk = &made.disk;
        let before: Vec<_> = disk.file_names().into_iter().map(|n| (n.clone(), disk.file(&n).unwrap())).collect();
        let note_is_whole = is_whole(disk.file("wal.synced").as_ref());
        let as_opened = disk.fork();
        let opened = Store::open(as_opened.clone());

        // Sometimes the first try is stopped.
        let stopped = rng.percent(40);
        if stopped {
            disk.power_off_after(rng.below(25) as u64);
            let done = Store::repair(disk.clone()).is_ok();
            // What was never synced may go in a power cut, and that is not what this test is about.
            disk.clear_fault();
            if !done && made.synced + 1 == made.states.len() {
                disk.crash(&mut rng);
            } else if disk.is_off() {
                continue;
            }
        }
        let (s, aside) = Store::repair(disk.clone()).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        assert_eq!(s.last_seq(), kept as u64, "S16: seed {seed}");
        drop(s);
        assert_eq!(seen(disk), made.states[kept], "S16, S12: seed {seed}");

        if !stopped {
            let opens = opened.is_ok();
            match (&aside, opened) {
                (None, Err(e)) => panic!("S17: seed {seed}: nothing set aside, but open said {e:?}"),
                (None, Ok(s)) => {
                    assert_eq!(s.last_seq(), kept as u64, "S18: seed {seed}");
                    assert!(note_is_whole, "S17: seed {seed}: a damaged note without a copy");
                }
                (Some(aside), opened) => {
                    assert_eq!(aside.number, 1, "S17: seed {seed}");
                    assert!(opened.is_err() || !note_is_whole || disk.file("wal.damaged-1") != disk.file("wal"), "S18: seed {seed}: a good store was set aside");
                    assert!(aside.given_up.is_none_or(|n| n > 0 && n as usize <= made.synced - kept), "S20: seed {seed}: {aside:?}");
                    // Only one file was damaged. If it was the note, nothing else was.
                    assert_eq!(aside.perhaps_power_cut, opens && !note_is_whole, "S20: seed {seed}: {aside:?}");
                }
            }
            if aside.is_none() {
                let files = |d: &SimDisk| d.file_names().into_iter().map(|n| d.file(&n)).collect::<Vec<_>>();
                assert_eq!(disk.file_names(), as_opened.file_names(), "S18: seed {seed}");
                assert_eq!(files(disk), files(&as_opened), "S18: seed {seed}");
            }
        }
        if aside.is_some() {
            for (name, bytes) in &before {
                let there = (1..3).any(|n| disk.file(&format!("{name}.damaged-{n}")).as_ref() == Some(bytes));
                assert!(there, "S17: seed {seed}: {name} is not there as it was");
            }
        }

        disk.crash_losing_all();
        let mut s = Store::open(disk.clone()).unwrap_or_else(|e| panic!("S19: seed {seed}: {e:?}"));
        assert_eq!((s.last_seq(), seen(disk)), (kept as u64, made.states[kept].clone()), "S19: seed {seed}");
        assert_eq!(s.put(b"next", b"1").unwrap(), kept as u64 + 1);
    }
}

/// Files that no store ever wrote, some with whole frames in them.
// rule: S16 v2, S21 v2
#[test]
fn s16_any_files_can_be_repaired() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let (made, other, disk) = (make(&mut rng), make(&mut rng), SimDisk::new());
        for name in ["wal", "wal.synced", "snapshot", "store.tmp"] {
            let from = [&made, &other][rng.below(2)].disk.file(["wal", "wal.synced", "snapshot"][rng.below(3)]);
            let mut bytes = from.unwrap_or_default();
            if rng.percent(40) {
                let len = rng.below(60);
                let at = rng.below(bytes.len() + 1);
                bytes.splice(at..at, rng.bytes(len));
            }
            if rng.percent(75) {
                disk.set_file(name, bytes);
            }
        }
        let has_store = ["wal", "wal.synced", "snapshot"].iter().any(|n| disk.file(n).is_some());
        let opened = Store::open(disk.fork());
        let repaired = Store::repair(disk.clone());
        let (s, aside) = match repaired {
            Err(Error::Invalid(_)) if !has_store => continue,
            other => other.unwrap_or_else(|e| panic!("S16: seed {seed}: {e:?}")),
        };
        assert!(has_store, "S21: seed {seed}");
        let state = (s.last_seq(), s.scan(b"", None));
        match opened {
            Ok(o) => assert_eq!((o.last_seq(), o.scan(b"", None)), state, "S18: seed {seed}"),
            Err(_) => assert!(aside.is_some(), "S17: seed {seed}"),
        }
        drop(s);
        disk.crash_losing_all();
        let again = Store::open(disk.clone()).unwrap_or_else(|e| panic!("S19: seed {seed}: {e:?}"));
        assert_eq!((again.last_seq(), again.scan(b"", None)), state, "S19: seed {seed}");
        assert!(Store::repair(disk.clone()).unwrap().1.is_none(), "S18: seed {seed}: repaired twice");
    }
}
