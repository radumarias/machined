//! `copy_to` on random stores: the copy has what the store shows, and a stopped copy is never taken for a store.
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use testkit::store_sim::random_op_at;
use testkit::{Rng, SimClock, SimDisk};

const NOW: u64 = 4_000_000_000_000;

fn open(disk: &SimDisk, now: u64) -> Result<Store<SimDisk>, Error> {
    Store::open_with_clock(disk.clone(), SimClock::at(now).for_store())
}

fn random_store(rng: &mut Rng) -> Store<SimDisk> {
    let mut store = open(&SimDisk::new(), NOW).unwrap();
    for _ in 0..rng.below(20) {
        store.write((0..1 + rng.below(3)).map(|_| random_op_at(rng, NOW)).collect()).unwrap();
        if rng.percent(15) {
            store.compact().unwrap();
        }
    }
    store
}

#[test]
fn a_copy_shows_the_same_now_and_later_and_goes_on_from_there() {
    for seed in 0..500 {
        let mut rng = Rng::new(seed);
        let store = random_store(&mut rng);
        let mut copy = SimDisk::new();
        assert_eq!(store.copy_to(&mut copy).unwrap(), store.last_seq(), "seed {seed}");
        copy.crash_losing_all();
        let mut original = store.into_disk();
        original.sync("wal").unwrap();
        for later in [0, 1500, 4000, 10_000] {
            let (a, b) = (open(&original.fork(), NOW + later).unwrap(), open(&copy.fork(), NOW + later).unwrap());
            assert_eq!(a.scan(b"", None), b.scan(b"", None), "seed {seed}, {later} ms later");
            assert_eq!(a.last_seq(), b.last_seq(), "seed {seed}");
        }
        let (repaired, set_aside) = Store::repair(copy.fork()).unwrap();
        assert!(set_aside.is_none(), "seed {seed}: the copy needed a repair");
        let next = repaired.last_seq() + 1;
        let mut copy = open(&copy, NOW).unwrap();
        assert_eq!(copy.put(b"new", b"1").unwrap(), next);
        copy.compact().unwrap();
        assert_eq!(open(&copy.into_disk(), NOW).unwrap().get(b"new"), Some(&b"1"[..]));
    }
}

/// The other computer's clock may be behind.
#[test]
fn a_key_that_had_ended_is_not_in_the_copy() {
    let clock = SimClock::at(NOW);
    let mut store = Store::open_with_clock(SimDisk::new(), clock.for_store()).unwrap();
    store.put(b"session", b"old").unwrap();
    store.put_ttl(b"session", b"anna", 1).unwrap();
    store.put_ttl(b"tea", b"hot", 5).unwrap();
    clock.wait(1000);
    let mut copy = SimDisk::new();
    assert_eq!(store.copy_to(&mut copy).unwrap(), 3);
    let copy = open(&copy, NOW).unwrap();
    assert_eq!(copy.scan(b"", None), [(b"tea".to_vec(), b"hot".to_vec())]);
}

#[test]
fn a_copy_stopped_anywhere_is_whole_or_refused() {
    for seed in 0..150 {
        let mut rng = Rng::new(seed);
        let mut store = random_store(&mut rng);
        store.put(b"last", b"1").unwrap();
        for power_cut in [true, false] {
            for calls in 0.. {
                let mut disk = SimDisk::new();
                if power_cut { disk.power_off_after(calls) } else { disk.error_after(calls) }
                let result = store.copy_to(&mut disk);
                disk.clear_fault();
                if power_cut {
                    disk.crash(&mut rng);
                }
                if disk.file_names().iter().any(|name| name != "store.tmp") {
                    match open(&disk, NOW) {
                        Ok(copy) => {
                            assert_eq!(copy.last_seq(), store.last_seq(), "seed {seed}, {calls} calls");
                            assert_eq!(copy.scan(b"", None), store.scan(b"", None), "seed {seed}, {calls} calls");
                        }
                        Err(Error::Corrupt(_)) => assert!(result.is_err(), "seed {seed}, {calls} calls: ok for a bad copy"),
                        Err(e) => panic!("seed {seed}, {calls} calls: {e:?}"),
                    }
                }
                if result.is_ok() {
                    break;
                }
            }
        }
    }
}

#[test]
fn nothing_is_copied_over_a_store_or_from_a_failed_one() {
    let mut store = open(&SimDisk::new(), NOW).unwrap();
    store.put(b"a", b"1").unwrap();
    let mut other = open(&SimDisk::new(), NOW).unwrap();
    other.put(b"b", b"2").unwrap();
    let mut taken = other.into_disk();
    assert!(matches!(store.copy_to(&mut taken), Err(Error::Invalid(_))));
    assert_eq!(open(&taken, NOW).unwrap().get(b"b"), Some(&b"2"[..]));

    let disk = SimDisk::new();
    let mut store = open(&disk, NOW).unwrap();
    disk.error_after(0);
    store.put(b"a", b"1").unwrap_err();
    let mut copy = SimDisk::new();
    assert!(matches!(store.copy_to(&mut copy), Err(Error::Poisoned)));
    assert!(copy.file_names().is_empty());
}
