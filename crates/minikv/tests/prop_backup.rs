//! Copies of random stores, sometimes stopped, sometimes of damaged ones. Rules S22 to S25.
use minikv::codec::Op;
use minikv::store::{Error, Store};
use testkit::store_sim::random_op_at;
use testkit::{Rng, SimClock, SimDisk};

type Pairs = Vec<(Vec<u8>, Vec<u8>)>;
/// Later than the computer's clock, so that `repair`, which asks that one, finds no key ended.
const NOW: u64 = 4_000_000_000_000;

fn make(rng: &mut Rng, clock: &SimClock) -> (SimDisk, Store<SimDisk>) {
    let disk = SimDisk::new();
    let mut s = Store::open_with_clock(disk.clone(), clock.for_store()).unwrap();
    for _ in 0..rng.below(20) {
        let ops: Vec<Op> = (0..1 + rng.below(3)).map(|_| random_op_at(rng, clock.now())).collect();
        s.write(ops).unwrap();
        match rng.below(10) {
            0..=2 => s.sync().unwrap(),
            3 => s.compact().unwrap(),
            _ => clock.wait(rng.below(900) as u64),
        }
    }
    (disk, s)
}

/// What a store shows now and at each later moment at which a key could end.
fn seen(s: &Store<SimDisk>, clock: &SimClock) -> Vec<Pairs> {
    let now = clock.now();
    let seen = (0..70).map(|i| {
        clock.set(now + i * 100);
        s.scan(b"", None)
    }).collect();
    clock.set(now);
    seen
}

fn files(disk: &SimDisk) -> Vec<(String, Vec<u8>)> {
    disk.file_names().into_iter().map(|n| (n.clone(), disk.file(&n).unwrap())).collect()
}

// rule: S22 v1, S23 v1
#[test]
fn s22_any_store_and_its_copy_answer_the_same() {
    for seed in 0..2000 {
        let mut rng = Rng::new(seed);
        let clock = SimClock::at(NOW);
        let (disk, s) = make(&mut rng, &clock);
        let (before, there, other) = (files(&disk), seen(&s, &clock), SimDisk::new());
        let stopped = rng.percent(50);
        if stopped {
            other.power_off_after(rng.below(12) as u64);
        }
        let result = s.backup(&mut other.clone());
        assert_eq!(files(&disk), before, "S22: seed {seed}");
        let finished = result.is_ok();
        assert!(finished || stopped, "seed {seed}: {result:?}");
        other.crash(&mut rng);
        let empty = other.file_names().is_empty();
        match Store::open_with_clock(other.clone(), clock.for_store()) {
            Ok(copy) if finished || !empty => {
                assert_eq!(copy.last_seq(), s.last_seq(), "S22: seed {seed}");
                assert_eq!(seen(&copy, &clock), there, "S22: seed {seed}");
            }
            Ok(_) => {}
            Err(Error::Corrupt(_)) if !finished => {}
            Err(e) => panic!("S23: seed {seed}: {e:?}"),
        }
    }
}

// rule: S25 v1
#[test]
fn s25_fine_and_repair_agree_after_any_damage() {
    let mut fine_ones = 0;
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let (disk, s) = make(&mut rng, &SimClock::at(NOW));
        drop(s);
        if rng.percent(80) {
            let names = disk.file_names();
            let name = &names[rng.below(names.len())];
            let mut bytes = disk.file(name).unwrap();
            let at = rng.below(bytes.len() + 1);
            match rng.below(3) {
                0 => bytes.truncate(at),
                1 => bytes.extend(rng.bytes(1 + at)),
                _ => bytes.iter_mut().skip(at).take(1).for_each(|b| *b ^= 1 + rng.below(255) as u8),
            }
            disk.set_file(name, bytes);
        }
        let before = files(&disk);
        let fine = Store::is_fine(&disk).unwrap();
        assert_eq!(files(&disk), before, "S25: seed {seed}");
        let (_, aside) = Store::repair(disk).unwrap();
        assert_eq!(fine, aside.is_none(), "S25: seed {seed}: {aside:?}");
        fine_ones += u32::from(fine);
    }
    assert!((300..2700).contains(&fine_ones), "{fine_ones}");
}
