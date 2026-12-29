//! Tests for `Store::copy_to`, on disks that lose power and return errors.
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use testkit::{Rng, SimClock, SimDisk};

fn files(disk: &SimDisk) -> Vec<(String, Vec<u8>)> {
    disk.file_names().into_iter().map(|name| (name.clone(), disk.file(&name).unwrap())).collect()
}

fn copy(store: &Store<SimDisk>) -> SimDisk {
    let mut to = SimDisk::new();
    store.copy_to(&mut to).unwrap();
    to
}

fn open_at(disk: &SimDisk, clock: &SimClock) -> Store<SimDisk> {
    Store::open_with_clock(disk.clone(), clock.for_store()).unwrap()
}

/// Ten writes that leave seven keys.
fn ten_writes(compact_after: Option<u64>) -> Store<SimDisk> {
    let mut s = Store::open(SimDisk::new()).unwrap();
    for i in 1..=10 {
        let number = if i <= 8 { s.put(format!("k{i}").as_bytes(), b"v") } else { s.delete(format!("k{}", i - 8).as_bytes()) };
        assert_eq!(number.unwrap(), i);
        if compact_after == Some(i) {
            s.compact().unwrap();
        }
    }
    s.put(b"k3", b"new").unwrap();
    s.sync().unwrap();
    s
}

#[test]
fn the_copy_is_the_same_store_and_goes_on_by_itself() {
    for compact_after in [None, Some(5), Some(10)] {
        let s = ten_writes(compact_after);
        let (pairs, disk) = (s.scan(b"", None), s.into_disk());
        let before = files(&disk);
        let s = Store::open(disk.clone()).unwrap();
        let to = copy(&s);
        assert_eq!(files(&disk), before, "the first store changed");

        // A copy that was reported has to survive a power cut right after.
        to.crash_losing_all();
        let (mut c, aside) = Store::repair(to.clone()).unwrap();
        assert!(aside.is_none(), "{aside:?}");
        assert_eq!((c.last_seq(), c.scan(b"", None)), (11, pairs.clone()));
        assert_eq!(c.put(b"more", b"1").unwrap(), 12);
        c.sync().unwrap();
        c.compact().unwrap();
        drop(c);
        assert_eq!(Store::open(to).unwrap().scan(b"", None).len(), pairs.len() + 1);
        assert_eq!(Store::open(disk).unwrap().scan(b"", None), pairs, "a write in the copy reached the first store");
    }
}

#[test]
fn an_empty_store_has_a_copy_too() {
    let to = copy(&Store::open(SimDisk::new()).unwrap());
    assert_eq!(to.file_names(), ["snapshot", "wal", "wal.synced"]);
    let mut c = Store::open(to).unwrap();
    assert_eq!((c.last_seq(), c.scan(b"", None).len()), (0, 0));
    assert_eq!(c.put(b"a", b"1").unwrap(), 1);
}

/// The copy keeps the moment, not the seconds that were left. What has ended isn't in its files at all.
#[test]
fn keys_end_in_the_copy_when_they_end_in_the_store() {
    let clock = SimClock::at(1_000_000);
    let mut s = Store::open_with_clock(SimDisk::new(), clock.for_store()).unwrap();
    s.put(b"ended", b"old value").unwrap();
    s.put_ttl(b"ended", b"SECRET", 5).unwrap();
    s.put_ttl(b"short", b"1", 10).unwrap();
    s.put_ttl(b"long", b"2", 100).unwrap();
    clock.set(1_005_000);
    let to = copy(&s);
    assert!(files(&to).iter().all(|(_, bytes)| !bytes.windows(6).any(|w| w == b"SECRET")));
    for now in [1_004_999, 1_005_000, 1_009_999, 1_010_000, 1_099_999, 1_100_000] {
        clock.set(now);
        let c = open_at(&to, &clock);
        assert_eq!(c.last_seq(), 4);
        assert_eq!(c.get(b"ended"), None, "at {now}");
        assert_eq!(c.get(b"short").is_some(), now < 1_010_000, "at {now}");
        assert_eq!(c.get(b"long").is_some(), now < 1_100_000, "at {now}");
    }
    // Making the copy left it in the first store.
    clock.set(1_004_999);
    assert_eq!(s.get(b"ended"), Some(&b"SECRET"[..]));
}

/// Whatever is on the disk after a power cut is no store, or it is the whole copy.
#[test]
fn a_copy_cut_short_is_never_taken_for_a_store() {
    let s = ten_writes(Some(5));
    let steps = copy(&s).changes_done();
    let (mut refused, mut whole) = (0, 0);
    for step in 0..=steps {
        for seed in 0..40 {
            let to = SimDisk::new();
            to.power_off_after(step);
            assert_eq!(s.copy_to(&mut to.clone()).is_ok(), step == steps, "step {step}");
            to.crash(&mut Rng::new(seed));
            match Store::open(to.fork()) {
                Err(Error::Corrupt(_)) => refused += 1,
                Err(e) => panic!("step {step}, seed {seed}: {e}"),
                Ok(c) if c.last_seq() == 0 => {
                    // Nothing has begun yet. The name of the folder has to say it here.
                    let names = to.file_names();
                    assert!(names.iter().all(|name| name == "store.tmp"), "step {step}, seed {seed}: {names:?}");
                }
                Ok(c) => {
                    assert_eq!((c.last_seq(), c.scan(b"", None)), (11, s.scan(b"", None)), "step {step}, seed {seed}");
                    whole += 1;
                }
            }
        }
    }
    assert!(refused > 0 && whole > 0, "{refused} {whole}");
}

#[test]
fn every_disk_error_is_reported_and_harms_only_the_copy() {
    let s = ten_writes(None);
    let steps = copy(&s).changes_done();
    let mut reported = 0;
    for step in 0..steps {
        let to = SimDisk::new();
        to.error_after(step);
        reported += u64::from(matches!(s.copy_to(&mut to.clone()), Err(Error::Io(_))));
    }
    assert_eq!(reported, steps);
    assert_eq!(copy(&s).file_names().len(), 3, "the store can still be copied");
}

#[test]
fn a_store_that_failed_has_no_copy() {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"a", b"1").unwrap();
    disk.error_after(0);
    s.sync().unwrap_err();
    let mut to = SimDisk::new();
    assert!(matches!(s.copy_to(&mut to), Err(Error::Poisoned)));
    assert!(to.file_names().is_empty());
}

/// Any history: the copy answers like the store, now and at any later time.
#[test]
fn random_stores_and_their_copies_agree() {
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let clock = SimClock::at(50_000);
        let mut s = Store::open_with_clock(SimDisk::new(), clock.for_store()).unwrap();
        for _ in 0..rng.below(40) {
            let key = [b'a' + rng.below(6) as u8];
            match rng.below(8) {
                0 => drop(s.delete(&key).unwrap()),
                1 | 2 => drop(s.put_ttl(&key, &rng.below(1000).to_le_bytes(), 1 + rng.below(30) as u64).unwrap()),
                3 => s.compact().unwrap(),
                4 => clock.wait(rng.below(10_000) as u64),
                _ => drop(s.put(&key, &rng.below(1000).to_le_bytes()).unwrap()),
            }
        }
        let to = copy(&s);
        to.crash_losing_all();
        let c = open_at(&to, &clock);
        assert_eq!(c.last_seq(), s.last_seq(), "seed {seed}");
        for _ in 0..8 {
            assert_eq!(c.scan(b"", None), s.scan(b"", None), "seed {seed}");
            clock.wait(5_000);
        }
    }
}

/// `store.tmp` of the copy is not left behind, and the note is there before the rest.
#[test]
fn nothing_but_the_files_of_a_store_is_in_the_copy() {
    let mut to = SimDisk::new();
    ten_writes(None).copy_to(&mut to).unwrap();
    assert_eq!(to.file_names(), ["snapshot", "wal", "wal.synced"]);
    assert_eq!(to.read("wal").unwrap().unwrap(), b"");
}
