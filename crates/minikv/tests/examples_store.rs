//! Example tests for the store. Rules S1 to S9.
use minikv::codec::Op;
use minikv::disk::Disk;
use minikv::store::{Error, Store};
use testkit::SimDisk;

fn open(disk: &SimDisk) -> Store<SimDisk> {
    Store::open(disk.clone()).unwrap()
}

// rule: S1 v1
#[test]
fn s1_put_get_delete_scan() {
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

// rule: S2 v1
#[test]
fn s2_every_write_gets_the_next_number() {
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

// rule: S4 v1
#[test]
fn s4_synced_writes_survive_a_crash() {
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

// rule: S3 v1, S4 v1
#[test]
fn s3_a_torn_tail_is_dropped_and_new_writes_follow() {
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

// rule: S2 v1, S5 v1
#[test]
fn s5_a_bad_batch_changes_nothing() {
    let mut s = open(&SimDisk::new());
    let bad = vec![Op::Put { key: b"a".to_vec(), value: vec![] }, Op::Delete { key: vec![] }];
    assert!(matches!(s.write(bad), Err(Error::Invalid(_))));
    assert!(matches!(s.write(vec![]), Err(Error::Invalid(_))));
    let huge = vec![Op::Put { key: b"a".to_vec(), value: vec![0; 1 << 20] }];
    assert!(matches!(s.write(huge), Err(Error::Invalid(_))));
    assert_eq!((s.get(b"a"), s.last_seq()), (None, 0));
    assert_eq!(s.put(b"a", b"ok").unwrap(), 1);
}

// rule: S6 v1
#[test]
fn s6_damage_in_the_first_record_is_reported() {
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

// rule: S7 v1
#[test]
fn s7_a_failed_sync_poisons_the_store() {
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

// rule: S8 v1
#[test]
fn s8_compaction_keeps_everything_and_empties_the_log() {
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

// rule: S9 v1
#[test]
fn s9_garbage_does_not_panic() {
    for junk in [&b""[..], b"x", b"not a log at all, just some text", &[0; 64], &[0xFF; 64]] {
        let _ = Store::open(SimDisk::with_file("wal", junk.to_vec()));
    }
}

/// The new snapshot is in place and the log still whole. It was synced, so a missing or changed byte
/// is damage, also if the snapshot has it all.
// rule: S6 v1, S8 v1
#[test]
fn s6_a_damaged_log_is_reported_also_in_the_middle_of_a_compaction() {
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
        assert!(matches!(Store::open(damaged), Err(Error::Corrupt(_))), "S6: {what} and open said nothing");
    }
}

/// After a compaction only the snapshot has the writes.
// rule: S6 v1
#[test]
fn s6_a_missing_or_older_snapshot_is_reported() {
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
    assert!(matches!(Store::open(missing), Err(Error::Corrupt(_))), "S6: both writes are silently gone");
    disk.set_file("snapshot", older);
    assert!(matches!(Store::open(disk), Err(Error::Corrupt(_))), "S6: write 2 is silently gone");
}
