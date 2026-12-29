//! Property tests for the store, straight from rules S2 to S13.
use minikv::codec::{decode_frame, decode_record, Op};
use minikv::store::{Error, Store};
use proptest::collection::vec;
use proptest::prelude::*;
use testkit::{SimClock, SimDisk};

fn op() -> impl Strategy<Value = Op> {
    let key = vec(prop_oneof![Just(b'a'), Just(b'b'), any::<u8>()], 1..4);
    prop_oneof![
        3 => (key.clone(), vec(any::<u8>(), 0..30)).prop_map(|(key, value)| Op::Put { key, value }),
        1 => key.clone().prop_map(|key| Op::Delete { key }),
        1 => (key, vec(any::<u8>(), 0..30), moment()).prop_map(|(key, value, ends)| Op::PutUntil { key, value, ends }),
    ]
}

/// Over long ago or never, so that the computer's clock changes no test. Tests of times take `soon`.
fn moment() -> impl Strategy<Value = u64> {
    prop_oneof![0..10u64, u64::MAX - 10..=u64::MAX]
}

/// Writes in which most keys end between 0 and 100, for a clock that the test moves.
fn soon() -> impl Strategy<Value = Vec<Vec<Op>>> {
    let key = vec(prop_oneof![Just(b'a'), Just(b'b')], 1..3);
    let until = (key.clone(), vec(any::<u8>(), 0..5), 0..100u64).prop_map(|(key, value, ends)| Op::PutUntil { key, value, ends });
    vec(vec(prop_oneof![3 => until, 1 => (key, vec(any::<u8>(), 0..5)).prop_map(|(key, value)| Op::Put { key, value })], 1..4), 1..12)
}

fn batches() -> impl Strategy<Value = Vec<Vec<Op>>> {
    vec(vec(op(), 1..4), 1..12)
}

/// Writes every batch, syncs, and returns the state after each write.
fn fill(disk: &SimDisk, batches: &[Vec<Op>]) -> Vec<Vec<(Vec<u8>, Vec<u8>)>> {
    let mut s = Store::open(disk.clone()).unwrap();
    let mut states = vec![s.scan(b"", None)];
    for b in batches {
        s.write(b.clone()).unwrap();
        states.push(s.scan(b"", None));
    }
    s.sync().unwrap();
    states
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(250))]

    // rule: S2 v1
    #[test]
    fn s2_the_log_holds_one_numbered_frame_per_write(batches in batches()) {
        let disk = SimDisk::new();
        fill(&disk, &batches);
        let wal = disk.file("wal").unwrap();
        let mut rest = &wal[..];
        for (i, ops) in batches.iter().enumerate() {
            let (payload, used) = decode_frame(rest).unwrap();
            let rec = decode_record(payload).unwrap();
            prop_assert_eq!((rec.seq, &rec.ops), (i as u64 + 1, ops));
            rest = &rest[used..];
        }
        prop_assert!(rest.is_empty());
    }

    /// A crash can cut the log only after what was synced (decision 1). A cut there leaves
    /// the state after some whole write, and no synced one is missing.
    // rule: S3 v1, S4 v1, S5 v1
    #[test]
    fn s3_s5_a_log_cut_after_the_sync_is_a_whole_number_of_writes(synced in batches(), later in batches(), cut in any::<prop::sample::Index>()) {
        let disk = SimDisk::new();
        let mut states = fill(&disk, &synced);
        let safe = disk.file("wal").unwrap().len();
        let mut s = Store::open(disk.clone()).unwrap();
        for ops in &later {
            s.write(ops.clone()).unwrap();
            states.push(s.scan(b"", None));
        }
        drop(s);
        let wal = disk.file("wal").unwrap();
        let cut = safe + cut.index(wal.len() - safe + 1);
        disk.set_file("wal", wal[..cut].to_vec());
        let s = Store::open(disk).unwrap();
        prop_assert!(s.last_seq() >= synced.len() as u64);
        prop_assert_eq!(&s.scan(b"", None), &states[s.last_seq() as usize]);
        prop_assert!(cut < wal.len() || s.last_seq() as usize == synced.len() + later.len());
    }

    /// A crash can't take away synced bytes, so a cut among them is damage (decision 1).
    // rule: S6 v1
    #[test]
    fn s6_a_log_cut_before_the_sync_is_reported(batches in batches(), cut in any::<prop::sample::Index>()) {
        let disk = SimDisk::new();
        fill(&disk, &batches);
        let wal = disk.file("wal").unwrap();
        disk.set_file("wal", wal[..cut.index(wal.len())].to_vec());
        prop_assert!(matches!(Store::open(disk), Err(Error::Corrupt(_))));
    }

    /// S6, as written: damage anywhere in the synced log is reported.
    // rule: S6 v1
    #[test]
    fn s6_any_damaged_byte_is_reported(batches in batches(), at in any::<prop::sample::Index>(), flip in 1..=255u8) {
        let disk = SimDisk::new();
        fill(&disk, &batches);
        let mut wal = disk.file("wal").unwrap();
        let at = at.index(wal.len());
        wal[at] ^= flip;
        disk.set_file("wal", wal);
        prop_assert!(matches!(Store::open(disk), Err(Error::Corrupt(_))), "byte {} changed and open said nothing", at);
    }

    // rule: S8 v1
    #[test]
    fn s8_compaction_changes_no_answer(before in batches(), after in batches()) {
        let (plain, compacted) = (SimDisk::new(), SimDisk::new());
        let (mut a, mut b) = (Store::open(plain.clone()).unwrap(), Store::open(compacted.clone()).unwrap());
        for ops in &before {
            a.write(ops.clone()).unwrap();
            b.write(ops.clone()).unwrap();
        }
        b.compact().unwrap();
        prop_assert_eq!(compacted.file("wal").unwrap_or_default(), Vec::<u8>::new());
        for ops in &after {
            prop_assert_eq!(a.write(ops.clone()).unwrap(), b.write(ops.clone()).unwrap());
        }
        b.sync().unwrap();
        compacted.crash_losing_all();
        let b = Store::open(compacted).unwrap();
        prop_assert_eq!((a.scan(b"", None), a.last_seq()), (b.scan(b"", None), b.last_seq()));
    }

    // rule: S9 v1
    #[test]
    fn s9_any_log_opens_or_is_refused(junk in vec(any::<u8>(), 0..200), valid in batches(), at in any::<prop::sample::Index>()) {
        let disk = SimDisk::new();
        fill(&disk, &valid);
        let mut wal = disk.file("wal").unwrap();
        let at = at.index(wal.len());
        wal.splice(at..at, junk);
        let _ = Store::open(SimDisk::with_file("wal", wal));
    }

    /// At every moment the state is the one of the reference, also after a power cut, and after a
    /// compaction and a power cut.
    // rule: S1 v1, S3 v1, S10 v1, S11 v1, S12 v1
    #[test]
    fn s10_s12_keys_end_at_their_moment_whatever_happened(batches in soon(), written in 0..100u64, compact in any::<bool>(), later in 0..110u64) {
        let (disk, clock) = (SimDisk::new(), SimClock::at(written));
        let mut model = reference::Store::at(written);
        let mut s = Store::open_with_clock(disk.clone(), clock.for_store()).unwrap();
        for ops in &batches {
            s.write(ops.clone()).unwrap();
            model.write(ops.iter().map(testkit::to_ref).collect());
            prop_assert_eq!(s.scan(b"", None), model.state_at(model.last_seq()));
        }
        if compact { s.compact().unwrap() } else { s.sync().unwrap() }
        drop(s);
        disk.crash_losing_all();
        clock.set(written + later);
        model.now = clock.now();
        let s = Store::open_with_clock(disk, clock.for_store()).unwrap();
        prop_assert_eq!((s.scan(b"", None), s.last_seq()), (model.state_at(model.last_seq()), model.last_seq()));
        for (key, _) in s.scan(b"", None) {
            prop_assert!(s.get(&key).is_some());
        }
    }

    /// With the clock set back, whatever is still in the files shows up again.
    // rule: S8 v1, S13 v1
    #[test]
    fn s13_after_a_compaction_ended_keys_are_in_no_file(batches in soon(), now in 0..110u64) {
        let (disk, clock) = (SimDisk::new(), SimClock::at(now));
        let mut s = Store::open_with_clock(disk.clone(), clock.for_store()).unwrap();
        for ops in &batches {
            s.write(ops.clone()).unwrap();
        }
        let (state, last) = (s.scan(b"", None), s.last_seq());
        s.compact().unwrap();
        clock.set(0);
        prop_assert_eq!(&s.scan(b"", None), &state);
        let s = Store::open_with_clock(disk, clock.for_store()).unwrap();
        prop_assert_eq!((s.scan(b"", None), s.last_seq()), (state, last));
    }
}
