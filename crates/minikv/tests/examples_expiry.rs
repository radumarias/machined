//! Example tests for keys that go away by themselves, with a clock that the test moves.
use minikv::store::{Error, Store};
use std::time::Duration;
use testkit::{clock, SimDisk};

const MINUTE: u64 = 60_000;

fn open(disk: &SimDisk) -> Store<SimDisk> {
    Store::open_with_clock(disk.clone(), clock::now).unwrap()
}

fn minutes(n: u64) -> Duration {
    Duration::from_millis(n * MINUTE)
}

fn keys(s: &Store<SimDisk>) -> Vec<Vec<u8>> {
    s.scan(b"", None).into_iter().map(|(key, _)| key).collect()
}

#[test]
fn a_key_is_there_until_its_time_is_over() {
    clock::set(5);
    let mut s = open(&SimDisk::new());
    s.put(b"milk", b"2").unwrap();
    assert_eq!(s.put_for(b"session", b"anna", minutes(30)).unwrap(), 2);
    clock::advance(30 * MINUTE - 1);
    assert_eq!(s.get(b"session"), Some(&b"anna"[..]));
    assert_eq!(keys(&s), [&b"milk"[..], b"session"]);
    clock::advance(1);
    assert_eq!(s.get(b"session"), None);
    assert_eq!(keys(&s), [b"milk"]);
    assert_eq!(s.last_seq(), 2, "the end of a key is no write");
}

#[test]
fn a_crash_does_not_move_the_end() {
    clock::set(0);
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put_for(b"session", b"anna", minutes(30)).unwrap();
    s.sync().unwrap();
    clock::advance(20 * MINUTE);
    drop(s);
    disk.crash_losing_all();
    clock::advance(5 * MINUTE);
    let s = open(&disk);
    clock::advance(5 * MINUTE - 1);
    assert_eq!(s.get(b"session"), Some(&b"anna"[..]));
    clock::advance(1);
    assert_eq!(s.get(b"session"), None);
    drop(s);
    assert_eq!(open(&disk).get(b"session"), None);
}

#[test]
fn a_compaction_keeps_the_end_and_drops_what_has_ended() {
    clock::set(0);
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put_for(b"long", b"1", minutes(10)).unwrap();
    s.put_for(b"short", b"secret", minutes(1)).unwrap();
    clock::advance(MINUTE);
    s.compact().unwrap();
    let snapshot = disk.file("snapshot").unwrap();
    assert!(!snapshot.windows(6).any(|w| w == b"secret"), "an ended value is still on the disk");
    drop(s);
    disk.crash_losing_all();
    let s = open(&disk);
    assert_eq!((keys(&s), s.last_seq()), (vec![b"long".to_vec()], 2));
    clock::advance(9 * MINUTE);
    assert_eq!(s.get(b"long"), None);
}

/// Only the latest put counts, for the value as well as for the end.
#[test]
fn a_later_put_or_delete_replaces_the_end_too() {
    clock::set(0);
    let disk = SimDisk::new();
    let mut s = open(&disk);
    s.put_for(b"kept", b"1", minutes(1)).unwrap();
    s.put(b"kept", b"2").unwrap();
    s.put_for(b"longer", b"1", minutes(1)).unwrap();
    s.put_for(b"longer", b"2", minutes(3)).unwrap();
    s.put(b"ends", b"old").unwrap();
    s.put_for(b"ends", b"new", minutes(1)).unwrap();
    s.put_for(b"gone", b"1", minutes(9)).unwrap();
    s.delete(b"gone").unwrap();
    s.sync().unwrap();
    clock::advance(2 * MINUTE);
    let check = |s: &Store<SimDisk>| {
        assert_eq!(s.get(b"kept"), Some(&b"2"[..]));
        assert_eq!(s.get(b"longer"), Some(&b"2"[..]));
        assert_eq!(s.get(b"ends"), None, "the value before it came back");
        assert_eq!(s.get(b"gone"), None);
    };
    check(&s);
    check(&open(&disk));
    s.compact().unwrap();
    check(&s);
    check(&open(&disk));
}

#[test]
fn a_key_can_be_put_again_after_its_end() {
    clock::set(0);
    let mut s = open(&SimDisk::new());
    s.put_for(b"a", b"1", minutes(1)).unwrap();
    clock::advance(MINUTE);
    s.put(b"a", b"2").unwrap();
    assert_eq!(s.get(b"a"), Some(&b"2"[..]));
}

#[test]
fn a_very_long_time_does_not_wrap_around() {
    clock::set(1_800_000_000_000);
    let mut s = open(&SimDisk::new());
    s.put_for(b"a", b"1", Duration::from_secs(u64::MAX)).unwrap();
    assert_eq!(s.get(b"a"), Some(&b"1"[..]));
}

/// The end takes room of its own in the record.
#[test]
fn the_largest_value_that_ends_survives_a_compaction() {
    clock::set(0);
    let disk = SimDisk::new();
    let mut s = open(&disk);
    let room = (1 << 20) - 28; // seq, count, tag, two lengths, a key of one byte, the end
    assert!(matches!(s.put_for(b"k", &vec![7; room + 1], minutes(1)), Err(Error::Invalid(_))));
    s.put_for(b"k", &vec![7; room], minutes(1)).unwrap();
    s.compact().unwrap();
    assert_eq!(open(&disk).get(b"k").map(<[u8]>::len), Some(room));
}
