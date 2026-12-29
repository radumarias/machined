//! Example tests for the store.
use minikv::codec::Op;
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use testkit::SimDisk;

fn open(disk: &SimDisk) -> Store<SimDisk> {
    Store::open(disk.clone()).unwrap()
}

#[test]
fn put_get_delete_scan() {
    let mut s = open(&SimDisk::new());
    s.put(b"b", b"2").unwrap();
    s.put(b"a", b"1").unwrap();
    s.put(b"c", b"3").unwrap();
    s.put(b"b", b"22").unwrap();
    s.delete(b"c").unwrap();
    assert_eq!(s.get(b"b"), Some(&b"22"[..]));
    assert_eq!(s.get(b"c"), None);
    assert_eq!(s.scan(b"", None), vec![(b"a".to_vec(), b"1".to_vec()), (b"b".to_vec(), b"22".to_vec())]);
    assert_eq!(s.scan(b"a", Some(b"b")).len(), 1);
    assert!(s.scan(b"z", Some(b"a")).is_empty());
}

#[test]
fn count_takes_the_keys_that_start_with_the_prefix() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    assert_eq!((s.count(b""), s.count(b"milk")), (0, 0));
    for key in [&b"mil"[..], b"milk", b"milkshake", b"mill", b"eggs", b"Milk", b"oat milk"] {
        s.put(key, b"milk").unwrap();
    }
    s.put(b"milk", b"again").unwrap();
    assert_eq!((s.count(b""), s.count(b"milk"), s.count(b"mil")), (7, 2, 4));
    assert_eq!((s.count(b"milkshakes"), s.count(b"z")), (0, 0));
    s.delete(b"milk").unwrap();
    s.delete(b"missing").unwrap();
    assert_eq!((s.count(b""), s.count(b"milk")), (6, 1));
    s.compact().unwrap();
    drop(s);
    assert_eq!((open(&disk).count(b""), open(&disk).count(b"milk")), (6, 1));
}

/// No byte string of the same length comes after this prefix, so there is no key to stop at.
#[test]
fn count_works_for_a_prefix_of_the_highest_bytes() {
    let mut s = open(&SimDisk::new());
    for key in [&[0xFE, 0xFF][..], &[0xFF], &[0xFF, 0], &[0xFF, 0xFF], &[0xFF, 0xFF, 1]] {
        s.put(key, b"").unwrap();
    }
    assert_eq!((s.count(&[0xFF]), s.count(&[0xFF, 0xFF]), s.count(&[0xFE])), (4, 2, 1));
}

#[test]
fn every_write_gets_the_next_number() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    assert_eq!(s.last_seq(), 0);
    assert_eq!(s.put(b"a", b"1").unwrap(), 1);
    assert_eq!(s.delete(b"missing").unwrap(), 2);
    assert!(matches!(s.put(b"", b"x"), Err(Error::Invalid(_))));
    s.compact().unwrap();
    drop(s);
    assert_eq!(open(&disk).put(b"b", b"2").unwrap(), 3);
}

#[test]
fn synced_writes_survive_a_crash() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put(b"a", b"1").unwrap();
    s.sync().unwrap();
    s.put(b"b", b"2").unwrap();
    drop(s);
    disk.crash_losing_all();
    let s = open(&disk);
    assert_eq!(s.get(b"a"), Some(&b"1"[..]));
    assert_eq!(s.get(b"b"), None);
    assert_eq!(s.last_seq(), 1);
}

#[test]
fn a_torn_tail_is_dropped_and_new_writes_follow() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put(b"a", b"1").unwrap();
    s.put(b"b", b"2").unwrap();
    s.sync().unwrap();
    drop(s);
    let mut wal = disk.file("wal").unwrap();
    wal.extend([9, 0, 0, 0, 1, 2]);
    disk.set_file("wal", wal);
    let mut s = open(&disk);
    assert_eq!(s.last_seq(), 2);
    s.put(b"c", b"3").unwrap();
    s.sync().unwrap();
    drop(s);
    disk.crash_losing_all();
    assert_eq!(open(&disk).get(b"c"), Some(&b"3"[..]));
}

#[test]
fn a_bad_batch_changes_nothing() {
    let mut s = open(&SimDisk::new());
    let bad = vec![Op::Put { key: b"a".to_vec(), value: vec![] }, Op::Delete { key: vec![] }];
    assert!(matches!(s.write(bad), Err(Error::Invalid(_))));
    assert!(matches!(s.write(vec![]), Err(Error::Invalid(_))));
    let huge = vec![Op::Put { key: b"a".to_vec(), value: vec![0; 1 << 20] }];
    assert!(matches!(s.write(huge), Err(Error::Invalid(_))));
    assert_eq!((s.get(b"a"), s.last_seq()), (None, 0));
    assert_eq!(s.put(b"a", b"ok").unwrap(), 1);
}

#[test]
fn damage_in_the_first_record_is_reported() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put(b"a", b"1").unwrap();
    s.put(b"b", b"2").unwrap();
    s.sync().unwrap();
    drop(s);
    let mut wal = disk.file("wal").unwrap();
    wal[12] ^= 0x40;
    disk.set_file("wal", wal);
    assert!(matches!(Store::open(disk), Err(Error::Corrupt(_))));
}

#[test]
fn a_failed_sync_poisons_the_store() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put(b"a", b"1").unwrap();
    s.sync().unwrap();
    s.put(b"b", b"2").unwrap();
    disk.error_after(0);
    assert!(matches!(s.sync(), Err(Error::Io(_))));
    assert!(matches!(s.sync(), Err(Error::Poisoned)));
    assert!(matches!(s.put(b"c", b"3"), Err(Error::Poisoned)));
    assert!(matches!(s.compact(), Err(Error::Poisoned)));
    assert_eq!(s.get(b"a"), Some(&b"1"[..]));
}

#[test]
fn compaction_keeps_everything_and_empties_the_log() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    for i in 0..50u8 {
        s.put(&[b'k', i % 5], &[i]).unwrap();
    }
    s.delete(&[b'k', 0]).unwrap();
    let before = s.scan(b"", None);
    s.compact().unwrap();
    assert_eq!(disk.file("wal").unwrap_or_default(), b"");
    assert_eq!(s.scan(b"", None), before);
    drop(s);
    disk.crash_losing_all();
    let mut s = open(&disk);
    assert_eq!((s.scan(b"", None), s.last_seq()), (before, 51));
    s.compact().unwrap();
    s.put(b"after", b"1").unwrap();
    s.sync().unwrap();
    drop(s);
    assert_eq!(open(&disk).last_seq(), 52);
}

#[test]
fn garbage_does_not_panic() {
    for junk in [&b""[..], b"x", b"not a log at all, just some text", &[0; 64], &[0xFF; 64]] {
        let _ = Store::open(SimDisk::with_file("wal", junk.to_vec()));
    }
}

/// The new snapshot is in place and the log still whole. It was synced, so a missing or changed byte
/// is damage, also if the snapshot has it all.
#[test]
fn a_damaged_log_is_reported_also_in_the_middle_of_a_compaction() {
    let stopped_after = |calls| {
        let disk = SimDisk::new();
        let mut s = open(&disk);
        for i in 1..=3 {
            s.put(&[i], b"v").unwrap();
        }
        s.sync().unwrap();
        disk.power_off_after(calls);
        let _ = s.compact();
        disk.crash_losing_all();
        disk
    };
    let disk = (0..20).map(stopped_after).find(|disk| disk.file("snapshot").is_some()).unwrap();
    let wal = disk.file("wal").unwrap();
    assert!(!wal.is_empty(), "the log is replaced already, so this shows nothing");
    assert_eq!(open(&disk.fork()).last_seq(), 3);

    // Not a cut to nothing: that is what `compact` does next.
    let cuts = (1..wal.len()).map(|len| (format!("cut to {len} bytes"), wal[..len].to_vec()));
    let changes = (0..wal.len()).map(|at| {
        let mut bytes = wal.clone();
        bytes[at] ^= 0x10;
        (format!("byte {at} changed"), bytes)
    });
    for (what, bytes) in cuts.chain(changes) {
        let damaged = disk.fork();
        damaged.set_file("wal", bytes);
        assert!(matches!(Store::open(damaged), Err(Error::Corrupt(_))), "{what} and open said nothing");
    }
}

/// After a compaction only the snapshot has the writes.
#[test]
fn a_missing_or_older_snapshot_is_reported() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put(b"a", b"1").unwrap();
    s.compact().unwrap();
    let older = disk.file("snapshot").unwrap();
    s.put(b"b", b"2").unwrap();
    s.compact().unwrap();
    drop(s);

    let mut missing = disk.fork();
    missing.remove("snapshot").unwrap();
    assert!(matches!(Store::open(missing), Err(Error::Corrupt(_))), "both writes are silently gone");
    disk.set_file("snapshot", older);
    assert!(matches!(Store::open(disk), Err(Error::Corrupt(_))), "write 2 is silently gone");
}
