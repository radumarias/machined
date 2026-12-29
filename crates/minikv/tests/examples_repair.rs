//! Example tests for `Store::repair`. Rules S16 to S21.
use minikv::codec::decode_frame;
use minikv::disk::Disk;
use minikv::store::{Error, SetAside, Store};
use std::io;
use testkit::{Rng, SimClock, SimDisk};

const FILES: [&str; 4] = ["wal", "wal.synced", "snapshot", "store.tmp"];
type Pairs = Vec<(Vec<u8>, Vec<u8>)>;

/// The writes `k1 v1`, `k2 v2` and so on, each in a run of its own, with a compaction after some of them.
fn store_with(writes: u64, compact_after: &[u64]) -> SimDisk {
    let disk = SimDisk::new();
    for i in 1..=writes {
        let mut s = Store::open(disk.clone()).unwrap();
        assert_eq!(s.put(format!("k{i}").as_bytes(), format!("v{i}").as_bytes()).unwrap(), i);
        s.sync().unwrap();
        if compact_after.contains(&i) {
            s.compact().unwrap();
        }
    }
    disk
}

fn first(writes: u64) -> Pairs {
    let mut pairs: Pairs = (1..=writes).map(|i| (format!("k{i}").into(), format!("v{i}").into())).collect();
    pairs.sort();
    pairs
}

fn files(disk: &SimDisk) -> Vec<(String, Vec<u8>)> {
    disk.file_names().into_iter().map(|name| (name.clone(), disk.file(&name).unwrap())).collect()
}

/// Where the frames of the log end. The first one ends at `ends[1]`.
fn frame_ends(disk: &SimDisk) -> Vec<usize> {
    let wal = disk.file("wal").unwrap();
    let mut ends = vec![0];
    while let Ok((_, used)) = decode_frame(&wal[*ends.last().unwrap()..]) {
        ends.push(ends.last().unwrap() + used);
    }
    ends
}

fn damage(disk: &SimDisk, name: &str, at: usize) {
    let mut bytes = disk.file(name).unwrap();
    bytes[at] ^= 0x20;
    disk.set_file(name, bytes);
}

fn add(disk: &SimDisk, name: &str, bytes: &[u8]) {
    disk.set_file(name, [&disk.file(name).unwrap(), bytes].concat());
}

fn delete(disk: &SimDisk, name: &str) {
    let mut disk = disk.clone();
    disk.remove(name).unwrap();
    disk.sync_dir().unwrap();
}

/// Damages the `n`th frame of the log, in the middle.
fn damage_frame(disk: &SimDisk, n: usize) {
    let ends = frame_ends(disk);
    damage(disk, "wal", (ends[n - 1] + ends[n]) / 2);
}

/// Ten writes, the seventh damaged.
fn the_brief() -> SimDisk {
    let disk = store_with(10, &[]);
    damage_frame(&disk, 7);
    assert!(matches!(Store::open(disk.fork()), Err(Error::Corrupt(_))));
    disk
}

/// Ten writes, `compact` after the fifth, and one more byte behind the snapshot.
fn one_byte_more() -> SimDisk {
    let disk = store_with(10, &[5]);
    add(&disk, "snapshot", b"x");
    assert!(matches!(Store::open(disk.fork()), Err(Error::Corrupt(_))));
    disk
}

/// Ten writes in one run, each synced, so the note has an entry for each.
fn one_run() -> SimDisk {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    for i in 1..=10 {
        s.put(format!("k{i}").as_bytes(), format!("v{i}").as_bytes()).unwrap();
        s.sync().unwrap();
    }
    disk
}

/// Repairs, and checks that exactly `kept` writes are there, now and after a power cut, and that writing goes on.
fn repaired(disk: &SimDisk, kept: u64) -> Option<SetAside> {
    let (s, aside) = Store::repair(disk.clone()).expect("S16: no store after repair");
    assert_eq!((s.last_seq(), s.scan(b"", None)), (kept, first(kept)), "S16");
    drop(s);
    let after = disk.fork();
    after.crash_losing_all();
    let mut s = Store::open(after.clone()).expect("S19: refused again after a power cut");
    assert_eq!((s.last_seq(), s.scan(b"", None)), (kept, first(kept)), "S19: after a power cut");
    assert_eq!(s.put(b"new", b"1").unwrap(), kept + 1, "S16: the next number");
    s.sync().unwrap();
    drop(s);
    after.crash_losing_all();
    assert_eq!(Store::open(after).unwrap().last_seq(), kept + 1, "S16: S4 goes on");
    aside
}

fn check_set_aside(before: &[(String, Vec<u8>)], disk: &SimDisk, n: u64) {
    for (name, bytes) in before {
        let aside = disk.file(&format!("{name}.damaged-{n}"));
        if FILES.contains(&name.as_str()) {
            assert_eq!(aside.as_ref(), Some(bytes), "S17: {name} as it was");
        } else {
            assert_eq!(aside, None, "S17: a copy of {name}");
            assert_eq!(disk.file(name).as_ref(), Some(bytes), "S17: {name} changed");
        }
    }
}

// rule: S16 v2, S17 v3, S20 v3
#[test]
fn s16_everything_before_the_damaged_write_is_kept() {
    let disk = the_brief();
    let before = files(&disk);
    let aside = repaired(&disk, 6).expect("S20: nothing said");
    assert_eq!((aside.number, aside.given_up), (1, Some(4)));
    check_set_aside(&before, &disk, 1);
}

// rule: S16 v2
#[test]
fn s16_damage_after_and_inside_a_compaction() {
    let disk = store_with(10, &[5]);
    damage_frame(&disk, 3);
    assert_eq!(repaired(&disk, 7).unwrap().given_up, Some(3));

    let disk = store_with(10, &[5]);
    let before = files(&disk);
    damage(&disk, "snapshot", before.iter().find(|f| f.0 == "snapshot").unwrap().1.len() / 2);
    let damaged = files(&disk);
    assert_eq!(repaired(&disk, 0).unwrap().given_up, Some(10));
    check_set_aside(&damaged, &disk, 1);
}

// rule: S16 v2, S20 v3
#[test]
fn s16_a_log_that_is_cut_or_missing() {
    let disk = store_with(10, &[]);
    let wal = disk.file("wal").unwrap();
    disk.set_file("wal", wal[..frame_ends(&disk)[6]].to_vec());
    assert_eq!(repaired(&disk, 6).unwrap().given_up, Some(4));

    for (compactions, kept) in [(&[][..], 0), (&[4], 4)] {
        let mut disk = store_with(10, compactions);
        disk.remove("wal").unwrap();
        disk.sync_dir().unwrap();
        let before = files(&disk);
        assert_eq!(repaired(&disk, kept).unwrap().given_up, Some(10 - kept));
        check_set_aside(&before, &disk, 1);
        assert_eq!(disk.file("wal.damaged-1"), None, "S17: a copy of a file that wasn't there");
    }
}

/// Criteria 1 to 3 of change 42. The writes in the snapshot can all be read, whatever stands behind it.
// rule: S16 v2, S17 v3, S20 v3
#[test]
fn s16_bytes_behind_the_snapshot_cost_no_write() {
    let whole = store_with(10, &[5]).file("snapshot").unwrap();
    for extra in [b"x".to_vec(), Rng::new(1).bytes(1000), whole.clone(), whole[..whole.len() / 2].to_vec()] {
        for (damaged_log, kept, given_up) in [(false, 10, None), (true, 7, Some(3))] {
            let disk = store_with(10, &[5]);
            add(&disk, "snapshot", &extra);
            if damaged_log {
                damage_frame(&disk, 3);
            }
            let before = files(&disk);
            let aside = repaired(&disk, kept).unwrap();
            assert_eq!((aside.number, aside.given_up), (1, given_up));
            check_set_aside(&before, &disk, 1);
            assert_eq!(disk.file("snapshot").unwrap(), whole, "S16: the extra bytes are still there");
        }
    }
    let disk = store_with(10, &[5]);
    disk.set_file("snapshot", whole[..whole.len() - 1].to_vec());
    assert_eq!(repaired(&disk, 0).unwrap().given_up, Some(10));
}

/// Without the note nothing says how much was synced, but every write in the log can still be read.
// rule: S16 v2, S20 v3
#[test]
fn s20_a_damaged_note_loses_nothing_and_says_that_it_cant_tell() {
    for compactions in [&[][..], &[4], &[10]] {
        let disk = store_with(10, compactions);
        disk.set_file("wal.synced", disk.file("wal.synced").unwrap().iter().map(|b| !b).collect());
        let aside = repaired(&disk, 10).unwrap();
        assert_eq!((aside.number, aside.given_up), (1, None));
    }
}

/// An older snapshot than the log goes on from: the writes in between are gone.
// rule: S16 v2
#[test]
fn s16_a_missing_or_older_snapshot() {
    let mut disk = store_with(10, &[4, 8]);
    let older = store_with(4, &[4]).file("snapshot").unwrap();
    let missing = disk.fork();
    disk.set_file("snapshot", older);
    assert_eq!(repaired(&disk, 4).unwrap().given_up, Some(6));
    disk = missing;
    disk.remove("snapshot").unwrap();
    disk.sync_dir().unwrap();
    assert_eq!(repaired(&disk, 0).unwrap().given_up, Some(10));
}

/// While a compaction is stopped halfway, the log and the snapshot both have the writes.
// rule: S16 v2, S17 v3
#[test]
fn s16_in_the_middle_of_a_compaction_one_good_file_is_enough() {
    let mut seen = 0;
    for calls in 0..20 {
        let disk = store_with(10, &[]);
        disk.power_off_after(calls);
        let _ = Store::open(disk.clone()).and_then(|mut s| s.compact());
        disk.crash_losing_all();
        if disk.file("snapshot").is_none() || disk.file("wal").unwrap().is_empty() {
            continue;
        }
        seen += 1;
        let (log, snapshot) = (disk.fork(), disk.fork());
        damage_frame(&log, 7);
        assert!(repaired(&log, 10).is_some());
        damage(&snapshot, "snapshot", 40);
        assert!(repaired(&snapshot, 10).is_some());
    }
    assert!(seen > 0, "no stop left both files, so this shows nothing");
}

/// The login has ten minutes left, wherever it is written and whatever `repair` had to do.
// rule: S12 v1, S16 v2
#[test]
fn s12_repair_keeps_the_moment_at_which_a_key_ends() {
    const NOON: u64 = 4_000_000_000_000;
    for (compacted, damaged) in [(false, "wal"), (true, "wal"), (false, "wal.synced"), (true, "wal.synced")] {
        let (disk, clock) = (SimDisk::new(), SimClock::at(NOON));
        let mut s = Store::open_with_clock(disk.clone(), clock.for_store()).unwrap();
        s.put_ttl(b"session", b"anna", 1800).unwrap();
        s.put(b"milk", b"2").unwrap();
        if compacted {
            s.compact().unwrap();
        }
        s.put_ttl(b"code", b"1234", 60).unwrap();
        s.put(b"eggs", b"12").unwrap();
        s.sync().unwrap();
        drop(s);
        match damaged {
            "wal" => damage_frame(&disk, frame_ends(&disk).len() - 1),
            _ => disk.set_file(damaged, b"?".to_vec()),
        }
        let kept = if damaged == "wal" { 3 } else { 4 };
        let (s, aside) = Store::repair(disk.clone()).unwrap();
        assert_eq!((s.last_seq(), aside.is_some()), (kept, true));
        drop(s);
        disk.crash_losing_all();
        let there = |seconds: u64, key: &[u8]| {
            let clock = SimClock::at(NOON + seconds * 1000 - 1);
            let before = Store::open_with_clock(disk.fork(), clock.for_store()).unwrap().get(key).is_some();
            clock.wait(1);
            (before, Store::open_with_clock(disk.fork(), clock.for_store()).unwrap().get(key).is_some())
        };
        let what = format!("{damaged} damaged, compacted: {compacted}");
        assert_eq!(there(60, b"code"), (true, false), "S12: {what}");
        assert_eq!(there(1800, b"session"), (true, false), "S12: {what}");
        assert_eq!(there(1800, b"milk"), (true, true), "S12: {what}");
    }
}

/// Damage after the last sync looks like a torn write, and `open` cuts it off without a word.
// rule: S17 v3, S18 v3, S20 v3
#[test]
fn s18_what_open_would_cut_off_is_set_aside_first() {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    for i in 1..=10 {
        s.put(format!("k{i}").as_bytes(), format!("v{i}").as_bytes()).unwrap();
    }
    drop(s);
    damage_frame(&disk, 7);
    assert_eq!(Store::open(disk.fork()).unwrap().last_seq(), 6);
    let before = files(&disk);
    let aside = repaired(&disk, 6).expect("S18: writes 7 to 10 cut off without a copy");
    assert_eq!((aside.number, aside.given_up), (1, None));
    check_set_aside(&before, &disk, 1);
}

// rule: S18 v3, S20 v3
#[test]
fn s18_a_good_store_stays_as_it_is() {
    for compactions in [&[][..], &[4], &[10]] {
        let disk = store_with(10, compactions);
        let before = files(&disk);
        assert!(repaired(&disk, 10).is_none());
        assert_eq!(files(&disk), before, "S18: a file changed");
    }
    let disk = the_brief();
    repaired(&disk, 6);
    let before = files(&disk);
    assert!(repaired(&disk, 6).is_none(), "S18: repaired twice");
    assert_eq!(files(&disk), before, "S18: a file changed");
}

/// Criterion 4 of change 42. `open` takes these stores, because the last whole entry is enough for it.
// rule: S17 v3, S18 v3, S20 v3
#[test]
fn s18_a_note_with_a_broken_entry_is_set_aside() {
    let len = one_run().file("wal.synced").unwrap().len();
    assert_eq!(len % 24, 0);
    let mut taken = 0;
    for at in 0..2 * len {
        let disk = one_run();
        if at < len {
            damage(&disk, "wal.synced", at);
        } else {
            disk.set_file("wal.synced", disk.file("wal.synced").unwrap()[..at - len].to_vec());
        }
        let opens = Store::open(disk.fork()).is_ok();
        taken += u32::from(opens);
        let before = files(&disk);
        let aside = repaired(&disk, 10);
        if at > len && at % 24 == 0 {
            assert!(aside.is_none(), "S18: whole entries, cut at {at}");
            continue;
        }
        let aside = aside.unwrap_or_else(|| panic!("S17: nothing set aside at {at}"));
        assert_eq!((aside.number, aside.given_up, aside.perhaps_power_cut), (1, None, opens), "S20: at {at}");
        check_set_aside(&before, &disk, 1);
        let after = files(&disk);
        assert!(repaired(&disk, 10).is_none());
        assert_eq!(files(&disk), after, "S18: a file changed at {at}");
    }
    assert!(taken > 300, "open refused nearly all of them, so this shows little");
}

/// Only if the note is all that was broken. With other damage beside it, or none in it, a power cut explains nothing.
// rule: S20 v3
#[test]
fn s20_it_says_when_it_may_only_have_been_a_power_cut() {
    let note = |disk: &SimDisk| damage(disk, "wal.synced", 5);
    let cut_off = |disk: &SimDisk| add(disk, "wal", &[7; 9]);
    let behind = |disk: &SimDisk| add(disk, "snapshot", b"x");
    let write = |disk: &SimDisk| damage_frame(disk, 3);
    let cant_tell = "files were set aside with the number 1, and minikv can't tell whether writes are missing";
    let power_cut = format!("{cant_tell}; it may only have been a power cut");
    let given_up = "files were set aside with the number 1, and at least 3 writes were given up";
    type Case<'a> = (&'a [&'a dyn Fn(&SimDisk)], u64, &'a str);
    let cases: [Case; 7] = [
        (&[&note], 10, &power_cut),
        (&[&cut_off], 10, cant_tell),
        (&[&note, &cut_off], 10, cant_tell),
        (&[&behind], 10, cant_tell),
        (&[&note, &behind], 10, cant_tell),
        (&[&write], 7, given_up),
        (&[&note, &write], 7, given_up),
    ];
    for (which, (changes, kept, line)) in cases.into_iter().enumerate() {
        // One run after a compaction, so the note has more than one entry.
        let disk = store_with(5, &[5]);
        let mut s = Store::open(disk.clone()).unwrap();
        for i in 6..=10 {
            s.put(format!("k{i}").as_bytes(), format!("v{i}").as_bytes()).unwrap();
            s.sync().unwrap();
        }
        drop(s);
        changes.iter().for_each(|change| change(&disk));
        let aside = repaired(&disk, kept).unwrap();
        assert_eq!((aside.to_string().as_str(), aside.perhaps_power_cut), (line, line == power_cut), "S20: case {which}");
    }
}

/// What a stopped program left half done is no damage.
// rule: S18 v3
#[test]
fn s18_unsynced_writes_and_a_stopped_compaction_are_tidied_as_open_does() {
    let disk = store_with(3, &[]);
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"k4", b"v4").unwrap();
    drop(s);
    let (opened, before) = (disk.fork(), disk.file_names());
    assert!(repaired(&disk, 4).is_none());
    drop(Store::open(opened.clone()).unwrap());
    assert_eq!(files(&disk), files(&opened));
    assert_eq!(disk.file_names(), before);

    for calls in 0..20 {
        let disk = store_with(3, &[]);
        disk.power_off_after(calls);
        let _ = Store::open(disk.clone()).and_then(|mut s| s.compact());
        disk.crash_losing_all();
        let opened = disk.fork();
        assert!(repaired(&disk, 3).is_none(), "S18: stopped after {calls} calls");
        drop(Store::open(opened.clone()).unwrap());
        assert_eq!(files(&disk), files(&opened));
    }
}

// rule: S17 v3
#[test]
fn s17_each_repair_gets_the_next_number_and_copies_no_copy() {
    let disk = the_brief();
    for name in ["lock", "raft", "raft.synced", "store.tmp"] {
        disk.set_file(name, name.into());
    }
    let before = files(&disk);
    assert_eq!(repaired(&disk, 6).unwrap().number, 1);
    check_set_aside(&before, &disk, 1);

    damage_frame(&disk, 3);
    let before = files(&disk);
    let aside = repaired(&disk, 2).unwrap();
    assert_eq!((aside.number, aside.given_up), (2, Some(4)));
    check_set_aside(&before, &disk, 2);

    // One file with a number is enough for the number to be taken.
    let disk = the_brief();
    disk.set_file("snapshot.damaged-1", b"earlier".to_vec());
    assert_eq!(repaired(&disk, 6).unwrap().number, 2);
    assert_eq!(disk.file("snapshot.damaged-1").unwrap(), b"earlier");
}

/// Criterion 6 of change 42. A set counts only if it is what the store has now, in every byte and every file.
// rule: S17 v3, S20 v3
#[test]
fn s17_an_earlier_set_is_used_only_if_it_is_the_same() {
    let made = || {
        let disk = one_byte_more();
        damage_frame(&disk, 3);
        let before = files(&disk);
        assert_eq!(repaired(&disk, 7).unwrap().number, 1);
        (disk, before)
    };
    let put_back = |disk: &SimDisk, name: &str| disk.set_file(name, disk.file(&format!("{name}.damaged-1")).unwrap());
    type Change<'a> = (&'a dyn Fn(&SimDisk), u64);
    let all_back = |disk: &SimDisk| ["wal", "wal.synced", "snapshot"].iter().for_each(|name| put_back(disk, name));
    let others: [Change; 6] = [
        (&|disk| damage_frame(disk, 1), 5),
        (&|disk| put_back(disk, "wal"), 7),
        (&|disk| { put_back(disk, "wal"); delete(disk, "snapshot") }, 0),
        (&|disk| { all_back(disk); disk.set_file("store.tmp", vec![]) }, 7),
        (&|disk| { all_back(disk); delete(disk, "wal.synced.damaged-1") }, 7),
        (&|disk| { all_back(disk); disk.set_file("store.tmp.damaged-1", vec![]) }, 7),
    ];
    for (which, (change, kept)) in others.into_iter().enumerate() {
        let (disk, _) = made();
        change(&disk);
        let before = files(&disk);
        assert_eq!(repaired(&disk, kept).unwrap().number, 2, "S17: change {which}");
        check_set_aside(&before, &disk, 2);
        for (name, bytes) in before.iter().filter(|f| f.0.contains(".damaged-1")) {
            assert_eq!(disk.file(name).as_ref(), Some(bytes), "S17: change {which}: {name} changed");
        }
    }

    let (disk, before) = made();
    all_back(&disk);
    let names = disk.file_names();
    let aside = repaired(&disk, 7).unwrap();
    assert_eq!((aside.number, aside.given_up), (1, Some(3)), "S17: the same files, so the same set");
    assert_eq!(disk.file_names(), names);
    check_set_aside(&before, &disk, 1);
}

/// Neither the newest set nor one without a gap before it: any earlier one.
// rule: S17 v3, S20 v3
#[test]
fn s17_any_earlier_set_counts() {
    for deleted in [None, Some(1), Some(3)] {
        let disk = store_with(10, &[]);
        let good = files(&disk);
        let mut second = vec![];
        for n in 1..=3 {
            good.iter().for_each(|(name, bytes)| disk.set_file(name, bytes.clone()));
            damage_frame(&disk, n);
            if n == 2 {
                second = files(&disk).into_iter().filter(|f| FILES.contains(&f.0.as_str())).collect();
            }
            assert_eq!(repaired(&disk, n as u64 - 1).unwrap().number, n as u64);
        }
        if let Some(n) = deleted {
            for name in ["wal", "wal.synced"] {
                delete(&disk, &format!("{name}.damaged-{n}"));
            }
        }
        second.iter().for_each(|(name, bytes)| disk.set_file(name, bytes.clone()));
        let names = disk.file_names();
        assert_eq!(repaired(&disk, 1).unwrap().number, 2, "S17: without set {deleted:?}");
        assert_eq!(disk.file_names(), names, "S17: without set {deleted:?}");
    }
}

// rule: S21 v2
#[test]
fn s21_without_a_store_there_is_nothing_to_repair() {
    for name in [None, Some("raft"), Some("store.tmp"), Some("wal.damaged-1"), Some("lock")] {
        let disk = SimDisk::new();
        if let Some(name) = name {
            disk.set_file(name, b"something".to_vec());
        }
        let before = files(&disk);
        assert!(matches!(Store::repair(disk.clone()), Err(Error::Invalid(_))), "S21: with {name:?}");
        assert_eq!((files(&disk), disk.changes_done()), (before, 0), "S21: something changed");
    }
    for name in ["wal", "wal.synced", "snapshot"] {
        repaired(&SimDisk::with_file(name, b"x".to_vec()), 0);
    }
}

/// Every kind of store that needs a repair, with the number of writes that are left.
fn damaged_stores() -> Vec<(SimDisk, u64)> {
    let (snapshot, note, after) = (store_with(10, &[5]), store_with(10, &[5]), store_with(10, &[5]));
    damage(&snapshot, "snapshot", 40);
    note.set_file("wal.synced", b"?".to_vec());
    damage_frame(&after, 3);
    let mut no_log = store_with(10, &[5]);
    no_log.remove("wal").unwrap();
    no_log.sync_dir().unwrap();
    let mut no_snapshot = store_with(10, &[5]);
    no_snapshot.remove("snapshot").unwrap();
    no_snapshot.sync_dir().unwrap();
    let torn = store_with(10, &[]);
    torn.set_file("wal", [torn.file("wal").unwrap(), vec![7; 9]].concat());
    let with_tmp = the_brief();
    with_tmp.set_file("store.tmp", b"half a file".to_vec());
    let more_and_after = one_byte_more();
    damage_frame(&more_and_after, 3);
    let more_and_note = one_byte_more();
    more_and_note.set_file("wal.synced", b"?".to_vec());
    let one_entry = one_run();
    damage(&one_entry, "wal.synced", 5);
    let half_an_entry = one_run();
    half_an_entry.set_file("wal.synced", half_an_entry.file("wal.synced").unwrap()[..230].to_vec());
    vec![
        (the_brief(), 6), (snapshot, 0), (note, 10), (after, 7), (no_log, 5), (no_snapshot, 0), (torn, 10), (with_tmp, 6),
        (one_byte_more(), 10), (more_and_after, 7), (more_and_note, 10), (one_entry, 10), (half_an_entry, 10),
    ]
}

fn is_whole_somewhere(disk: &SimDisk, name: &str, bytes: &[u8]) -> bool {
    let is = |name: &str| disk.file(name).as_deref() == Some(bytes);
    is(name) || (1..5).any(|n| is(&format!("{name}.damaged-{n}")))
}

/// Stops at every disk call in turn. Then the machine is off, or only the program, or a call failed.
// rule: S16 v2, S17 v3, S19 v1, S21 v2
#[test]
fn s19_a_repair_can_be_stopped_at_any_call_and_run_again() {
    for (which, (damaged, kept)) in damaged_stores().into_iter().enumerate() {
        let before = files(&damaged);
        for calls in 0.. {
            let mut finished = false;
            for how in 0..6u64 {
                let disk = damaged.fork();
                if how == 0 { disk.error_after(calls) } else { disk.power_off_after(calls) }
                finished |= Store::repair(disk.clone()).is_ok();
                let what = format!("S19: store {which}, stopped after {calls} calls, way {how}");
                match how {
                    0 => disk.clear_fault(),
                    1 => disk.crash_losing_all(),
                    _ => disk.crash(&mut Rng::new(how * 1000 + calls)),
                }
                for (name, bytes) in &before {
                    assert!(is_whole_somewhere(&disk, name, bytes), "{what}: {name} is gone");
                }
                for (name, bytes) in files(&disk) {
                    if let Some((old, _)) = name.split_once(".damaged-") {
                        assert!(before.iter().any(|f| f.0 == old && f.1 == bytes), "{what}: {name} is not whole");
                    }
                }
                match Store::open(disk.fork()) {
                    Ok(s) => assert_eq!((s.last_seq(), s.scan(b"", None)), (kept, first(kept)), "{what}"),
                    Err(Error::Corrupt(_)) => {}
                    Err(e) => panic!("{what}: {e:?}"),
                }
                repaired(&disk, kept);
                for (name, bytes) in &before {
                    assert!(is_whole_somewhere(&disk, name, bytes), "{what}: {name} is gone after the second repair");
                }
            }
            if finished {
                break;
            }
        }
    }
}

/// Criterion 5 of change 42, for every kind of damage. A try that failed leaves nothing half done, uses no name of
/// the store for it, and if it got as far as the copies, the next one takes them.
// rule: S16 v2, S17 v3, S19 v1, S20 v3
#[test]
fn s17_a_second_try_uses_the_copies_of_the_first() {
    let (mut used, mut anew) = (0, 0);
    for (which, (damaged, kept)) in damaged_stores().into_iter().enumerate() {
        let before = files(&damaged);
        for calls in 0.. {
            let disk = damaged.fork();
            disk.error_after(calls);
            if Store::repair(disk.clone()).is_ok() {
                break;
            }
            let what = format!("store {which}, call {calls} failed");
            for name in disk.file_names() {
                let new_tmp = name == "store.tmp" && before.iter().all(|f| f.0 != name);
                assert!(!name.ends_with(".unfinished") && !new_tmp, "S19: {what}: {name} is left");
            }
            // Where the log was missing, the first new file of the store can be there already.
            let now: Vec<_> = files(&disk).into_iter().filter(|f| FILES.contains(&f.0.as_str())).collect();
            let same = now == before;
            let copied = before.iter().all(|(name, _)| disk.file(&format!("{name}.damaged-1")).is_some());
            if same && copied {
                used += 1;
                let again = disk.fork();
                again.error_after(0);
                let e = Store::repair(again).unwrap_err().to_string();
                assert!(e.contains("set aside with the number 1") && e.contains("run repair again"), "S20: {what}: {e}");
                assert_eq!(repaired(&disk, kept).unwrap().number, 1, "S17: {what}");
                assert!(disk.file_names().iter().all(|name| !name.ends_with(".damaged-2")), "S17: {what}");
                check_set_aside(&before, &disk, 1);
            } else {
                anew += 1;
                repaired(&disk, kept);
            }
        }
    }
    assert!(used >= 40 && anew >= 40, "{used}, {anew}");
}

/// Also while it runs: whatever is not whole says so in its name, and none of it is a file of the store.
// rule: S17 v3, S19 v1
#[test]
fn s17_repair_writes_under_names_that_say_unfinished() {
    let mut seen = 0;
    for (which, (damaged, _)) in damaged_stores().into_iter().enumerate() {
        let before = damaged.file_names();
        for calls in 0.. {
            let disk = damaged.fork();
            disk.power_off_after(calls);
            if Store::repair(disk.clone()).is_ok() {
                assert!(!disk.file_names().contains(&"store.tmp".into()), "S17: store {which}: a repaired store needs none");
                break;
            }
            for name in disk.file_names().iter().filter(|name| !before.contains(name)) {
                let fine = name.contains(".damaged-") || name.ends_with(".unfinished") || ["wal", "wal.synced"].contains(&name.as_str());
                assert!(fine, "S17: store {which}, stopped after {calls} calls: {name}");
                seen += u32::from(name.ends_with(".unfinished"));
            }
        }
    }
    assert!(seen > 0);
}

/// Then `repair` does what `open` does. A failed one leaves nothing half done either.
// rule: S18 v3, S19 v1
#[test]
fn s19_a_failed_repair_of_a_good_store_leaves_no_half_written_file() {
    let disk = store_with(3, &[]);
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"k4", b"v4").unwrap();
    drop(s);
    let before = disk.file_names();
    let mut failed = 0;
    for room in 0.. {
        let disk = disk.fork();
        if Store::repair(Small { disk: disk.clone(), room }).is_ok() {
            break;
        }
        failed += 1;
        assert_eq!(disk.file_names(), before, "S19: with room for {room} bytes");
        repaired(&disk, 4);
    }
    for calls in 0.. {
        let disk = disk.fork();
        disk.error_after(calls);
        if Store::repair(disk.clone()).is_ok() {
            break;
        }
        failed += 1;
        assert_eq!(disk.file_names(), before, "S19: call {calls} failed");
        repaired(&disk, 4);
    }
    assert!(failed > 10, "{failed}");
}

/// The next command after a repair that failed may be `put` and not `repair`. If the store takes it, its
/// `ok` holds like any other, also when only the last call of the repair had failed.
// rule: S4 v1, S19 v1
#[test]
fn s19_a_write_after_a_repair_that_failed_is_durable() {
    let mut taken = 0;
    for (which, (damaged, kept)) in damaged_stores().into_iter().enumerate() {
        for calls in 0.. {
            let disk = damaged.fork();
            disk.error_after(calls);
            if Store::repair(disk.clone()).is_ok() {
                break;
            }
            disk.clear_fault();
            let Ok(mut s) = Store::open(disk.clone()) else { continue };
            taken += 1;
            let what = format!("store {which}, call {calls} failed");
            assert_eq!(s.put(b"new", b"1").unwrap(), kept + 1, "S16: {what}");
            s.sync().unwrap();
            drop(s);
            let mut expected = first(kept);
            expected.push((b"new".to_vec(), b"1".to_vec()));
            let after = |disk: SimDisk| {
                let s = Store::open(disk).unwrap_or_else(|e| panic!("S4: {what}: {e:?}"));
                assert_eq!((s.last_seq(), s.scan(b"", None)), (kept + 1, expected.clone()), "S4: {what}");
            };
            let harshest = disk.fork();
            harshest.crash_losing_all();
            after(harshest);
            for seed in 0..20 {
                let disk = disk.fork();
                disk.crash(&mut Rng::new(seed));
                after(disk);
            }
        }
    }
    assert!(taken >= 8, "only {taken} stores took the write, so this shows little");
}

/// Whoever sees only the error has to learn that there are new files, and what to do. Also when the disk is
/// gone after that and can't be asked any more. While some copies are missing, it would say too much.
// rule: S20 v3
#[test]
fn s20_an_error_after_files_were_set_aside_says_so() {
    let (mut before, mut after) = (0, 0);
    let broken_entry = one_run();
    damage(&broken_entry, "wal.synced", 5);
    let stores = [
        (the_brief(), "at least 4 writes were given up"),
        (damaged_stores().remove(2).0, "can't tell whether writes are missing"),
        (broken_entry, "can't tell whether writes are missing; it may only have been a power cut"),
    ];
    for ((store, words), power_off) in stores.iter().flat_map(|s| [(s, false), (s, true)]) {
        for calls in 0.. {
            let disk = store.fork();
            if power_off { disk.power_off_after(calls) } else { disk.error_after(calls) }
            let message = match Store::repair(disk.clone()) {
                Ok(_) => break,
                Err(Error::Io(e)) => e.to_string(),
                Err(e) => panic!("{e:?}"),
            };
            let what = format!("S20: call {calls} failed, power off: {power_off}: {message}");
            assert!(message.contains("simulated"), "the cause is gone: {what}");
            let says = |words: &str| message.contains(words);
            if store.file_names().iter().all(|name| disk.file(&format!("{name}.damaged-1")).is_some()) {
                assert!(says("set aside with the number 1") && says(&format!("{words}; run repair again")), "{what}");
                after += 1;
            } else {
                assert!(!says("set aside"), "{what}");
                before += 1;
            }
        }
    }
    assert!(before > 0 && after > 0);
}

/// Some copies have their names and the next one doesn't get its own. They stay, so the error speaks of them.
// rule: S20 v3
#[test]
fn s20_an_error_says_that_some_copies_stay() {
    let mut some = 0;
    for (store, _) in damaged_stores() {
        for calls in 0.. {
            let disk = store.fork();
            disk.error_after(calls);
            let Err(e) = Store::repair(disk.clone()) else { break };
            let (e, copies) = (e.to_string(), disk.file_names().iter().filter(|name| name.contains(".damaged-1")).count());
            some += u32::from(copies > 0 && copies < store.file_names().len());
            assert_eq!(e.contains("with the number 1"), copies > 0, "S20: {copies} copies: {e}");
            assert_eq!(e.contains("run repair again"), copies > 0, "S20: {copies} copies: {e}");
        }
    }
    assert!(some >= 10, "{some}");
}

/// A disk with one file that can't be read.
struct Unreadable(SimDisk, &'static str);

impl Disk for Unreadable {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        if name == self.1 { Err(io::Error::other("simulated bad sector")) } else { self.0.read(name) }
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        self.0.append(name, data)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.0.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.0.sync(name)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.0.rename(from, to)
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.0.remove(name)
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        self.0.sync_dir()
    }
}

// rule: S17 v3, S20 v3
#[test]
fn s17_a_file_that_cant_be_read_is_named_and_nothing_changes() {
    for name in ["wal", "wal.synced", "snapshot", "store.tmp", "wal.damaged-1"] {
        let disk = one_byte_more();
        disk.set_file("store.tmp", b"half".to_vec());
        disk.set_file("wal.damaged-1", b"earlier".to_vec());
        let before = (files(&disk), disk.changes_done());
        let Err(Error::Io(e)) = Store::repair(Unreadable(disk.clone(), name)) else { panic!("{name}: no error") };
        let words: Vec<_> = e.to_string().split([' ', ':', ';']).map(String::from).collect();
        assert!(words.iter().any(|word| word == name), "{name} is not in: {e}");
        assert!(e.to_string().contains("simulated bad sector"), "the cause is gone: {e}");
        assert_eq!((files(&disk), disk.changes_done()), before, "S17: {name}");
    }
}

// rule: S18 v3
#[test]
fn s18_a_good_store_whose_names_cant_be_made_durable_is_an_error() {
    let disk = store_with(10, &[]);
    let before = files(&disk);
    disk.error_after(0);
    assert!(matches!(Store::repair(disk.clone()), Err(Error::Io(_))));
    assert_eq!(files(&disk), before);
}

/// A disk with room for so many bytes. As on a real one, a write that doesn't fit leaves a part.
struct Small {
    disk: SimDisk,
    room: usize,
}

impl Small {
    fn used(&self) -> usize {
        files(&self.disk).iter().map(|(_, bytes)| bytes.len()).sum()
    }
}

impl Disk for Small {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.disk.read(name)
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let fits = data.len().min(self.room.saturating_sub(self.used()));
        self.disk.append(name, &data[..fits])?;
        if fits < data.len() { Err(io::ErrorKind::StorageFull.into()) } else { Ok(()) }
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.disk.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.disk.sync(name)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.disk.rename(from, to)
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.disk.remove(name)
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        self.disk.sync_dir()
    }
}

/// However small the disk is: a try that fails before every file has its copy uses up nothing, and later ones
/// don't make it worse. With room for the copies there is one set of them.
// rule: S17 v3, S19 v1
#[test]
fn s19_tries_on_a_full_disk_dont_fill_it_up() {
    let store = store_with(10, &[5]);
    damage_frame(&store, 3);
    let before = files(&store);
    let size: usize = before.iter().map(|(_, bytes)| bytes.len()).sum();
    let (mut without_copies, mut with_copies) = (0, 0);
    for room in size..3 * size {
        let disk = store.fork();
        let small = || Store::repair(Small { disk: disk.clone(), room });
        let Err(e) = small() else { break };
        assert!(matches!(e, Error::Io(_)), "{e:?}");
        let after_one = files(&disk);
        let copies = after_one.iter().filter(|(name, _)| name.contains(".damaged-")).count();
        if copies == 0 {
            assert_eq!(after_one, before, "S19: with room for {room} bytes something is left");
            without_copies += 1;
        } else {
            assert_eq!(copies, before.len(), "S19: with room for {room} bytes only some files have a copy");
            with_copies += 1;
        }
        for _ in 0..3 {
            assert!(small().is_err());
        }
        assert_eq!(files(&disk).len(), after_one.len(), "S19: with room for {room} bytes: {:?}", disk.file_names());
        repaired(&disk, 7);
    }
    assert!(without_copies > 0 && with_copies > 0, "{without_copies}, {with_copies}");
}

/// Where the first try fails for want of room, the second one gets by with what the first one needed.
// rule: S17 v3
#[test]
fn s17_a_second_try_needs_no_more_room_than_the_first() {
    for (which, (store, kept)) in damaged_stores().into_iter().enumerate() {
        let repair = |disk: &SimDisk, room| Store::repair(Small { disk: disk.clone(), room }).map(drop);
        let enough = (0..).find(|room| repair(&store.fork(), *room).is_ok()).unwrap();
        for room in 0..enough {
            let disk = store.fork();
            assert!(repair(&disk, room).is_err());
            repair(&disk, enough).unwrap_or_else(|e| panic!("S17: store {which}, {room} bytes and then {enough}: {e}"));
            assert!(disk.file_names().iter().all(|name| !name.ends_with(".damaged-2")), "S17: store {which}, room {room}");
            repaired(&disk, kept);
        }
    }
}

/// Not only a full disk: whatever fails before the first copy has its name, nothing is left for the next try.
// rule: S19 v1
#[test]
fn s19_a_failed_copy_is_cleared_away() {
    let disk = the_brief();
    let before = files(&disk);
    let mut failed = 0;
    for call in 0.. {
        disk.error_after(call);
        assert!(matches!(Store::repair(disk.clone()), Err(Error::Io(_))));
        if disk.file_names().iter().any(|name| name.contains(".damaged-")) {
            break;
        }
        failed += 1;
        assert_eq!(files(&disk), before, "S19: call {call}");
    }
    assert!(failed >= 4, "only {failed} calls before the first copy had its name");
    repaired(&disk, 6);

    // A power cut leaves them. The next repair doesn't need them, also if there are more files now than it has.
    let disk = the_brief();
    for name in FILES {
        disk.set_file(&format!("{name}.unfinished"), b"half".to_vec());
    }
    repaired(&disk, 6);
    assert!(disk.file_names().iter().all(|name| !name.contains(".unfinished")), "{:?}", disk.file_names());
}

/// No program writes such a log, but every write in it can be read.
// rule: S16 v2
#[test]
fn s16_a_write_that_is_there_twice_hides_none_after_it() {
    let disk = store_with(4, &[]);
    let (wal, ends) = (disk.file("wal").unwrap(), frame_ends(&disk));
    disk.set_file("wal", [&wal[..ends[2]], &wal[ends[1]..]].concat());
    assert!(matches!(Store::open(disk.fork()), Err(Error::Corrupt(_))));
    assert!(repaired(&disk, 4).is_some());
}

/// A sync that failed says nothing about what is on the disk. A repair after it may not trust the old files.
// rule: S19 v1
#[test]
fn s19_after_a_failed_sync_the_repair_is_durable() {
    let disk = store_with(6, &[]);
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"k7", b"v7").unwrap();
    disk.error_after(0);
    assert!(s.sync().is_err());
    drop(s);
    disk.clear_fault();
    let mut wal = disk.clone();
    wal.append("wal", &[1, 2, 3]).unwrap();
    assert!(repaired(&disk, 7).is_some());
}
