//! `Store::repair` on damaged files, and with the power failing in the middle of it.
use minikv::disk::Disk;
use minikv::store::{Error, Repaired, Store};
use testkit::{Rng, SimDisk};

type Pairs = Vec<(Vec<u8>, Vec<u8>)>;

const FILES: [&str; 4] = ["wal", "wal.synced", "snapshot", "store.tmp"];

/// A store after 10 writes, some of the same key, some deletes. Also the pairs after each write.
fn ten_writes(compact_after: Option<u64>) -> (SimDisk, Vec<Pairs>) {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    let mut states = vec![vec![]];
    for i in 1..=10u8 {
        if i % 4 == 0 { s.delete(&[b'k', i - 1]).unwrap() } else { s.put(&[b'k', i % 7], &[i; 3]).unwrap() };
        s.sync().unwrap();
        states.push(s.scan(b"", None));
        if compact_after == Some(u64::from(i)) {
            s.compact().unwrap();
        }
    }
    (disk, states)
}

/// Where each frame of the log starts, and the end.
fn frame_starts(wal: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    while let Ok((_, used)) = minikv::codec::decode_frame(&wal[*starts.last().unwrap()..]) {
        starts.push(starts.last().unwrap() + used);
    }
    starts
}

fn files(disk: &SimDisk) -> Vec<(String, Vec<u8>)> {
    disk.file_names().into_iter().map(|name| (name.clone(), disk.file(&name).unwrap())).collect()
}

fn is_corrupt(disk: &SimDisk) -> bool {
    match Store::open(disk.fork()) {
        Ok(_) => false,
        Err(Error::Corrupt(_)) => true,
        Err(e) => panic!("{e:?}"),
    }
}

/// Every file in `before` has a copy of its own.
fn check_copies(before: &[(String, Vec<u8>)], disk: &SimDisk, at: &str) {
    for (name, content) in before {
        let prefix = format!("{name}.before-repair-");
        let kept = files(disk).iter().any(|(copy, there)| copy.starts_with(&prefix) && there == content);
        assert!(kept, "{at}: no copy of {name}");
    }
}

/// Repairs a damaged store and checks all that was promised.
fn check_repair(disk: &SimDisk, states: &[Pairs], expected: u64, at: &str) -> Repaired {
    let before = files(disk);
    let done = Store::repair(disk.clone()).unwrap_or_else(|e| panic!("{at}: {e:?}"));
    assert_eq!(done.last_seq, expected, "{at}");
    assert!(done.damage.is_some(), "{at}");
    check_copies(&before, disk, at);

    disk.crash_losing_all();
    let after = files(disk);
    let again = Store::repair(disk.clone()).unwrap();
    assert!(again.damage.is_none() && again.copies.is_empty(), "{at}: {again:?}");
    assert_eq!((again.last_seq, files(disk)), (expected, after), "{at}: the second repair changed something");

    let mut s = Store::open(disk.clone()).unwrap_or_else(|e| panic!("{at}: {e:?}"));
    assert_eq!((s.last_seq(), &s.scan(b"", None)), (expected, &states[expected as usize]), "{at}");
    assert_eq!(s.put(b"new", b"1").unwrap(), expected + 1, "{at}");
    s.compact().unwrap();
    s.put(b"new", b"2").unwrap();
    s.sync().unwrap();
    drop(s);
    disk.crash_losing_all();
    assert_eq!(Store::open(disk.clone()).unwrap().get(b"new"), Some(&b"2"[..]), "{at}");
    check_copies(&before, disk, at);
    done
}

/// The log before a snapshot is replaced by it. A power cut in between leaves both.
fn stopped_in_compact() -> (SimDisk, Vec<Pairs>) {
    let (disk, states) = ten_writes(None);
    let stopped = |calls| {
        let disk = disk.fork();
        disk.power_off_after(calls);
        assert!(Store::open(disk.clone()).unwrap().compact().is_err());
        disk.crash_losing_all();
        disk
    };
    let disk = (0..20).map(stopped).find(|disk| disk.file("snapshot").is_some()).unwrap();
    assert!(!disk.file("wal").unwrap().is_empty());
    (disk, states)
}

#[test]
fn any_changed_byte_in_the_log_costs_only_the_writes_from_there_on() {
    for compacted in [0, 4] {
        let (disk, states) = ten_writes(Some(compacted));
        let wal = disk.file("wal").unwrap();
        let starts = frame_starts(&wal);
        for at in 0..wal.len() {
            let disk = disk.fork();
            let mut bytes = wal.clone();
            bytes[at] ^= 0x10;
            disk.set_file("wal", bytes);
            let whole = starts.iter().filter(|start| **start <= at).count() as u64 - 1;
            check_repair(&disk, &states, compacted + whole, &format!("compacted after {compacted}, byte {at}"));
        }
    }
}

#[test]
fn a_log_that_was_cut_short_or_is_gone() {
    for compacted in [0, 4] {
        let (disk, states) = ten_writes(Some(compacted));
        let wal = disk.file("wal").unwrap();
        let starts = frame_starts(&wal);
        for len in 0..wal.len() {
            let disk = disk.fork();
            disk.set_file("wal", wal[..len].to_vec());
            let whole = starts.iter().filter(|start| **start <= len).count() as u64 - 1;
            check_repair(&disk, &states, compacted + whole, &format!("compacted after {compacted}, cut to {len}"));
        }
        let mut gone = disk.fork();
        gone.remove("wal").unwrap();
        check_repair(&gone, &states, compacted, "no log");
    }
}

/// The writes are all there. Only the note about them is not.
#[test]
fn a_damaged_note_costs_no_write() {
    for compacted in [0, 4, 10] {
        let (disk, states) = ten_writes(Some(compacted));
        for junk in [&b""[..], b"junk", &[0; 48]] {
            let disk = disk.fork();
            disk.set_file("wal.synced", junk.to_vec());
            check_repair(&disk, &states, 10, &format!("compacted after {compacted}, note {junk:?}"));
        }
    }
    let (mut disk, states) = ten_writes(Some(4));
    disk.remove("wal.synced").unwrap();
    check_repair(&disk, &states, 10, "no note");
}

/// Nobody can say which of the writes in a snapshot are lost, and those after it build on them.
#[test]
fn without_a_whole_snapshot_the_store_starts_again() {
    let (disk, states) = ten_writes(Some(4));
    let snapshot = disk.file("snapshot").unwrap();
    for at in 0..snapshot.len() {
        let disk = disk.fork();
        let mut bytes = snapshot.clone();
        bytes[at] ^= 0x10;
        disk.set_file("snapshot", bytes);
        check_repair(&disk, &states, 0, &format!("byte {at}"));
    }
    for len in 0..snapshot.len() {
        let disk = disk.fork();
        disk.set_file("snapshot", snapshot[..len].to_vec());
        check_repair(&disk, &states, 0, &format!("cut to {len}"));
    }
    let mut gone = disk.fork();
    gone.remove("snapshot").unwrap();
    check_repair(&gone, &states, 0, "no snapshot");
}

#[test]
fn a_whole_snapshot_with_something_after_it_is_used() {
    let (disk, states) = ten_writes(Some(4));
    let mut snapshot = disk.file("snapshot").unwrap();
    snapshot.extend(b"junk");
    disk.set_file("snapshot", snapshot);
    check_repair(&disk, &states, 10, "junk after the snapshot");
}

#[test]
fn an_older_snapshot_is_as_far_as_it_goes() {
    let (disk, _) = ten_writes(Some(4));
    let old = disk.file("snapshot").unwrap();
    let (disk, states) = ten_writes(Some(8));
    disk.set_file("snapshot", old);
    check_repair(&disk, &states, 4, "old snapshot");
}

/// Then the log and the snapshot hold the same writes, and one of them is enough.
#[test]
fn damage_in_the_middle_of_a_compaction_costs_nothing() {
    let (disk, states) = stopped_in_compact();
    for name in ["wal", "snapshot"] {
        let whole = disk.file(name).unwrap();
        for at in 0..whole.len() {
            let disk = disk.fork();
            let mut bytes = whole.clone();
            bytes[at] ^= 0x10;
            disk.set_file(name, bytes);
            check_repair(&disk, &states, 10, &format!("{name}, byte {at}"));
        }
    }
}

#[test]
fn a_store_that_is_fine_is_left_alone() {
    let (torn, _) = ten_writes(None);
    let mut wal = torn.file("wal").unwrap();
    wal.extend([9, 0, 0, 0, 1, 2]);
    torn.set_file("wal", wal);
    let stores = [
        ("new", SimDisk::new(), 0),
        ("ten writes", ten_writes(None).0, 10),
        ("compacted", ten_writes(Some(4)).0, 10),
        ("just compacted", ten_writes(Some(10)).0, 10),
        ("a write was cut short by a crash", torn, 10),
        ("a compaction was", stopped_in_compact().0, 10),
    ];
    for (what, disk, last) in stores {
        assert!(!is_corrupt(&disk), "{what}");
        let before = files(&disk);
        let done = Store::repair(disk.clone()).unwrap();
        assert_eq!((done.last_seq, files(&disk)), (last, before), "{what}");
        assert!(done.damage.is_none() && done.copies.is_empty(), "{what}");
    }
}

/// An earlier repair, or the user, has the first names. Nothing there is replaced.
#[test]
fn copies_never_replace_older_ones() {
    let (disk, _) = ten_writes(None);
    disk.set_file("snapshot.before-repair-2", b"the user's".to_vec());
    for (round, number) in [1, 2, 3].into_iter().zip(["1", "2", "3"]) {
        let mut s = Store::open(disk.clone()).unwrap();
        s.put(b"a", &[round]).unwrap();
        s.sync().unwrap();
        drop(s);
        disk.set_file("wal", vec![round; 5]);
        let done = Store::repair(disk.clone()).unwrap();
        assert_eq!(done.copies, [format!("wal.before-repair-{number}"), format!("wal.synced.before-repair-{number}")]);
    }
    for round in 1..=3u8 {
        assert_eq!(disk.file(&format!("wal.before-repair-{round}")).unwrap(), [round; 5]);
    }
    assert_eq!(disk.file("snapshot.before-repair-2").unwrap(), b"the user's");
}

/// The power or one call of the disk fails at every step of a repair. Nothing is lost, the store
/// is either refused or right, and the next repair gets to the same end.
#[test]
fn a_repair_can_fail_at_any_moment() {
    type Damage = fn(&mut SimDisk);
    let cases: [(&str, Option<u64>, Damage); 6] = [
        ("log", None, |d| damage(d, "wal", 100)),
        ("log after a snapshot", Some(4), |d| damage(d, "wal", 60)),
        ("note", Some(4), |d| d.set_file("wal.synced", b"junk".to_vec())),
        ("snapshot", Some(4), |d| damage(d, "snapshot", 20)),
        ("no snapshot", Some(4), |d| d.remove("snapshot").and_then(|()| d.sync_dir()).unwrap()),
        ("all three", Some(4), |d| FILES[..3].iter().for_each(|f| damage(d, f, 5))),
    ];
    for (what, compact_after, make_damage) in cases {
        let (mut disk, states) = ten_writes(compact_after);
        make_damage(&mut disk);
        disk.set_file("store.tmp", b"left by a crash".to_vec());
        assert!(is_corrupt(&disk), "{what}");
        let before = files(&disk);
        let whole = disk.fork();
        let expected = Store::repair(whole.clone()).unwrap().last_seq;
        let steps = whole.changes_done() - disk.changes_done();
        assert!(steps > 20, "{what}: only {steps} steps");

        for (step, how) in (0..steps).flat_map(|step| (0..12).map(move |how| (step, how))) {
            let at = format!("{what}, step {step}, {how}");
            let disk = disk.fork();
            let mut rng = Rng::new(how);
            if how < 4 { disk.error_after(step) } else { disk.power_off_after(step) }
            assert!(matches!(Store::repair(disk.clone()), Err(Error::Io(_))), "{at}");
            match how {
                0 => disk.clear_fault(),
                1 | 4 => disk.crash_losing_all(),
                _ => disk.crash(&mut rng),
            }
            for (name, content) in &before {
                assert!(files(&disk).iter().any(|(_, there)| there == content), "{at}: {name} is gone");
            }
            if !is_corrupt(&disk) {
                let s = Store::open(disk.fork()).unwrap();
                assert_eq!((s.last_seq(), &s.scan(b"", None)), (expected, &states[expected as usize]), "{at}");
            }
            assert_eq!(Store::repair(disk.clone()).unwrap_or_else(|e| panic!("{at}: {e:?}")).last_seq, expected, "{at}");
            disk.crash_losing_all();
            check_copies(&before, &disk, &at);
            let s = Store::open(disk).unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_eq!((s.last_seq(), &s.scan(b"", None)), (expected, &states[expected as usize]), "{at}");
        }
    }
}

fn damage(disk: &SimDisk, name: &str, at: usize) {
    let mut bytes = disk.file(name).unwrap();
    bytes[at] ^= 0x10;
    disk.set_file(name, bytes);
}

/// Any damage to any of the files: a store that `open` refuses always gets a state that was there
/// once, and works again.
#[test]
fn random_damage_never_leaves_a_store_that_does_not_open() {
    let (mut repaired, mut some) = (0, 0);
    for seed in 0..4000 {
        let mut rng = Rng::new(seed);
        let (mut disk, states) = ten_writes([None, Some(4), Some(10)][rng.below(3)]);
        for _ in 0..1 + rng.below(3) {
            let name = FILES[rng.below(3)];
            let Some(mut bytes) = disk.file(name) else { continue };
            let at = rng.below(bytes.len() + 1);
            match rng.below(5) {
                0 => bytes.truncate(at),
                1 => drop(bytes.splice(at..at, [7; 5])),
                2 => bytes.extend(bytes.clone()),
                // Less than a frame: a snapshot can't tell that a whole one is gone.
                3 => drop(bytes.drain(at..(at + rng.below(30)).min(bytes.len()))),
                _ => bytes.iter_mut().skip(at).take(4).for_each(|b| *b ^= 0x81),
            }
            disk.set_file(name, bytes);
            if rng.percent(5) {
                disk.remove(name).unwrap();
            }
        }
        if !is_corrupt(&disk) {
            continue;
        }
        let expected = Store::repair(disk.fork()).unwrap_or_else(|e| panic!("seed {seed}: {e:?}")).last_seq;
        check_repair(&disk, &states, expected, &format!("seed {seed}"));
        repaired += 1;
        some += u64::from(expected > 0);
    }
    assert!(repaired > 2000 && some > 1000, "{repaired} repaired, {some} of them with writes");
}
