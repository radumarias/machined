//! Example tests for the store. Rules S1 to S15.
use minikv::codec::Op;
use minikv::disk::Disk;
use minikv::store::{Error, Store, MAX_TTL};
use testkit::{SimClock, SimDisk};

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

/// A quarter of a second past noon.
const NOON: u64 = 1_798_545_600_250;
const MINUTE: u64 = 60_000;

fn open_at(disk: &SimDisk, clock: &SimClock) -> Store<SimDisk> {
    Store::open_with_clock(disk.clone(), clock.for_store()).unwrap()
}

fn holds(disk: &SimDisk, word: &[u8]) -> bool {
    disk.file_names().iter().any(|name| disk.file(name).unwrap().windows(word.len()).any(|w| w == word))
}

// rule: S2 v1, S10 v1
#[test]
fn s10_a_key_ends_to_the_millisecond_and_uses_no_number() {
    let clock = SimClock::at(NOON);
    let mut s = open_at(&SimDisk::new(), &clock);
    assert_eq!(s.put_ttl(b"session", b"anna", 1800).unwrap(), 1);
    assert_eq!(s.put(b"milk", b"2").unwrap(), 2);
    clock.set(NOON + 30 * MINUTE - 1);
    assert_eq!(s.get(b"session"), Some(&b"anna"[..]));
    assert_eq!(s.scan(b"", None).len(), 2);
    clock.set(NOON + 30 * MINUTE);
    assert_eq!(s.get(b"session"), None);
    assert_eq!(s.scan(b"", None), vec![(b"milk".to_vec(), b"2".to_vec())]);
    assert_eq!(s.scan(b"session", None), vec![]);
    assert_eq!(s.last_seq(), 2);
    assert_eq!(s.delete(b"session").unwrap(), 3);
}

// rule: S5 v1, S10 v1
#[test]
fn s10_a_batch_can_name_any_moment() {
    let clock = SimClock::at(NOON);
    let mut s = open_at(&SimDisk::new(), &clock);
    s.put(b"over", b"old").unwrap();
    let until = |key: &[u8], ends| Op::PutUntil { key: key.to_vec(), value: b"v".to_vec(), ends };
    let batch = vec![until(b"over", 0), until(b"now", NOON), until(b"soon", NOON + 1), until(b"never", u64::MAX)];
    assert_eq!(s.write(batch).unwrap(), 2);
    let keys = |s: &Store<SimDisk>| s.scan(b"", None).into_iter().map(|(k, _)| k).collect::<Vec<_>>();
    assert_eq!(keys(&s), [&b"never"[..], b"soon"]);
    clock.wait(1);
    assert_eq!(keys(&s), [b"never"]);
}

/// The value from before is still in the log, and must not come back from there.
// rule: S11 v1
#[test]
fn s11_the_last_write_counts() {
    let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
    let mut s = open_at(&disk, &clock);
    s.put(b"a", b"1").unwrap();
    s.put_ttl(b"a", b"2", 10).unwrap();
    s.put_ttl(b"b", b"1", 10).unwrap();
    s.put(b"b", b"2").unwrap();
    s.put_ttl(b"c", b"1", 10).unwrap();
    s.put_ttl(b"c", b"2", 3600).unwrap();
    s.put_ttl(b"d", b"1", 3600).unwrap();
    s.put_ttl(b"d", b"2", 10).unwrap();
    s.sync().unwrap();
    clock.wait(10_000);
    let check = |s: &Store<SimDisk>| {
        assert_eq!((s.get(b"a"), s.get(b"d")), (None, None));
        assert_eq!((s.get(b"b"), s.get(b"c")), (Some(&b"2"[..]), Some(&b"2"[..])));
    };
    check(&s);
    drop(s);
    let mut s = open_at(&disk, &clock);
    check(&s);
    s.compact().unwrap();
    check(&s);
    drop(s);
    let s = open_at(&disk, &clock);
    check(&s);
    clock.wait(60 * MINUTE);
    assert_eq!(s.scan(b"", None), vec![(b"b".to_vec(), b"2".to_vec())]);
}

// rule: S4 v1, S8 v1, S12 v1
#[test]
fn s12_ten_minutes_left_before_the_crash() {
    for compact in [false, true] {
        let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
        let mut s = open_at(&disk, &clock);
        s.put_ttl(b"session", b"anna", 1800).unwrap();
        s.sync().unwrap();
        clock.wait(20 * MINUTE);
        if compact {
            s.compact().unwrap();
        }
        drop(s);
        disk.crash_losing_all();
        let much_later = disk.fork();
        clock.wait(5 * MINUTE);
        let s = open_at(&disk, &clock);
        assert_eq!(s.get(b"session"), Some(&b"anna"[..]));
        clock.wait(5 * MINUTE - 1);
        assert_eq!(s.get(b"session"), Some(&b"anna"[..]));
        clock.wait(1);
        assert_eq!(s.get(b"session"), None);
        clock.wait(60 * MINUTE);
        assert_eq!(open_at(&much_later, &clock).get(b"session"), None);
    }
}

// rule: S13 v1
#[test]
fn s13_compaction_gives_the_room_back() {
    let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
    let mut s = open_at(&disk, &clock);
    s.put_ttl(b"session", b"anna-secret", 10).unwrap();
    s.put(b"milk", b"2").unwrap();
    clock.wait(9_999);
    s.compact().unwrap();
    assert!(holds(&disk, b"session") && holds(&disk, b"anna-secret"));
    clock.wait(1);
    s.compact().unwrap();
    assert!(!holds(&disk, b"session") && !holds(&disk, b"anna-secret"));
    assert_eq!((s.get(b"milk"), s.last_seq()), (Some(&b"2"[..]), 2));
    drop(s);
    disk.crash_losing_all();
    assert_eq!(open_at(&disk, &clock).last_seq(), 2);
}

/// The power goes at every moment of a compaction, while a key has ended.
// rule: S3 v1, S8 v1, S11 v1
#[test]
fn s11_a_crash_inside_a_compaction_brings_no_old_value_back() {
    for calls in 0..20 {
        let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
        let mut s = open_at(&disk, &clock);
        s.put(b"a", b"old").unwrap();
        s.put_ttl(b"a", b"new", 10).unwrap();
        s.put(b"milk", b"2").unwrap();
        s.sync().unwrap();
        clock.wait(10_000);
        disk.power_off_after(calls);
        let _ = s.compact();
        drop(s);
        disk.crash_losing_all();
        let s = open_at(&disk, &clock);
        assert_eq!((s.scan(b"", None), s.last_seq()), (vec![(b"milk".to_vec(), b"2".to_vec())], 3), "off after {calls} calls");
    }
}

// rule: S2 v1, S14 v1
#[test]
fn s14_a_time_that_cant_be_changes_nothing() {
    let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
    let mut s = open_at(&disk, &clock);
    s.put(b"milk", b"2").unwrap();
    for seconds in [0, MAX_TTL + 1, u64::MAX] {
        assert!(matches!(s.put_ttl(b"milk", b"3", seconds), Err(Error::Invalid(_))), "{seconds} seconds");
    }
    assert!(matches!(s.put_ttl(b"", b"3", 1), Err(Error::Invalid(_))));
    assert_eq!((s.get(b"milk"), s.last_seq()), (Some(&b"2"[..]), 1));
    assert_eq!(s.put_ttl(b"milk", b"3", MAX_TTL).unwrap(), 2);
    clock.wait(MAX_TTL * 1000 - 1);
    assert_eq!(s.get(b"milk"), Some(&b"3"[..]));
    clock.wait(1);
    assert_eq!(s.get(b"milk"), None);
}

// rule: S7 v1
#[test]
fn s7_put_ttl_is_poisoned_too() {
    let disk = SimDisk::new();
    let mut s = open(&disk);
    disk.error_after(0);
    assert!(matches!(s.put_ttl(b"a", b"1", 5), Err(Error::Io(_))));
    assert!(matches!(s.put_ttl(b"a", b"1", 5), Err(Error::Poisoned)));
    assert_eq!(s.get(b"a"), None);
}

/// The bytes come from the program before there were times, after `put milk 2` and `del eggs`.
// rule: S15 v1
#[test]
fn s15_old_files_are_read_and_written_as_before() {
    let bytes = |hex: &str| (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect::<Vec<u8>>();
    let wal = bytes("18000000d1f9ab2b0100000000000000010000000104006d696c6b0100000032130000004916d31e02000000000000000100000002040065676773");
    let snapshot = bytes("18000000f950b5730200000000000000010000000104006d696c6b01000000320c0000000206a2a7020000000000000000000000");
    let note = bytes("10000000b612962a02000000000000000200000000000000");
    let in_a_century = SimClock::at(NOON + 100 * 366 * 24 * 60 * MINUTE);

    let old_log = SimDisk::with_file("wal", wal.clone());
    let compacted = SimDisk::with_file("snapshot", snapshot.clone());
    compacted.set_file("wal", vec![]);
    compacted.set_file("wal.synced", note.clone());
    for disk in [old_log, compacted] {
        let s = open_at(&disk, &in_a_century);
        assert_eq!((s.get(b"milk"), s.scan(b"", None).len(), s.last_seq()), (Some(&b"2"[..]), 1, 2));
    }

    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put(b"milk", b"2").unwrap();
    s.delete(b"eggs").unwrap();
    s.sync().unwrap();
    assert_eq!(disk.file("wal"), Some(wal));
    s.compact().unwrap();
    assert_eq!((disk.file("snapshot"), disk.file("wal.synced")), (Some(snapshot), Some(note)));
}
