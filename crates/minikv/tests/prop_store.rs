//! Property tests for the store, straight from rules S2 to S9.
use minikv::codec::{decode_frame, decode_record, Op};
use minikv::store::{Error, Store};
use proptest::collection::vec;
use proptest::prelude::*;
use testkit::SimDisk;

fn op() -> impl Strategy<Value = Op> {
    let key = vec(prop_oneof![Just(b'a'), Just(b'b'), any::<u8>()], 1..4);
    prop_oneof![
        3 => (key.clone(), vec(any::<u8>(), 0..30)).prop_map(|(key, value)| Op::Put { key, value }),
        1 => key.prop_map(|key| Op::Delete { key }),
    ]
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

    /// Cutting the log at any byte leaves the state after some whole write.
    #[test]
    fn s3_s5_a_cut_log_is_a_whole_number_of_writes(batches in batches(), cut in any::<prop::sample::Index>()) {
        let disk = SimDisk::new();
        let states = fill(&disk, &batches);
        let wal = disk.file("wal").unwrap();
        let cut = cut.index(wal.len() + 1);
        disk.set_file("wal", wal[..cut].to_vec());
        let s = Store::open(disk).unwrap();
        prop_assert_eq!(&s.scan(b"", None), &states[s.last_seq() as usize]);
        prop_assert!(cut < wal.len() || s.last_seq() == batches.len() as u64);
    }

    /// S6, as written: damage anywhere in the synced log is reported.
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

    #[test]
    fn s9_any_log_opens_or_is_refused(junk in vec(any::<u8>(), 0..200), valid in batches(), at in any::<prop::sample::Index>()) {
        let disk = SimDisk::new();
        fill(&disk, &valid);
        let mut wal = disk.file("wal").unwrap();
        let at = at.index(wal.len());
        wal.splice(at..at, junk);
        let _ = Store::open(SimDisk::with_file("wal", wal));
    }
}
