//! Differential tests: the rewrite and the reference get the same input and must agree.
//! Rule S1 for the store, C1 to C5 for the bytes on disk. No crashes and no faults here.
use minikv::codec::{self, Op, Record};
use minikv::store::{Error, Store};
use testkit::{store_sim::{random_op, random_op_at}, to_ref, Rng, SimClock, SimDisk};

// rule: C1 v1
#[test]
fn the_same_bytes() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let ops: Vec<Op> = (0..rng.below(5)).map(|_| random_op_at(&mut rng, 1_000_000)).collect();
        let theirs: Vec<_> = ops.iter().map(to_ref).collect();
        let len = rng.below(200);
        let data = rng.bytes(len);
        assert_eq!(codec::crc32(&data), reference::crc32(&data), "crc32, seed {seed}");
        assert_eq!(codec::encode_frame(&data).unwrap(), reference::encode_frame(&data), "frame, seed {seed}");
        let seq = rng.draw();
        let mine = codec::encode_record(&Record { seq, ops: ops.clone() }).unwrap();
        assert_eq!(mine, reference::encode_record(seq, &theirs), "record, seed {seed}");
        assert_eq!(codec::decode_record(&reference::encode_record(seq, &theirs)), Ok(Record { seq, ops }), "decode, seed {seed}");
    }
}

// rule: S1 v1, S2 v1, S5 v1
#[test]
fn the_same_answers() {
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let disk = SimDisk::new();
        let (mut mine, mut theirs) = (Store::open(disk.clone()).unwrap(), reference::Store::new());
        for step in 0..60 {
            let at = format!("seed {seed}, step {step}");
            match rng.below(20) {
                0 => mine.compact().unwrap(),
                1 => mine.sync().unwrap(),
                2 => {
                    drop(mine);
                    mine = Store::open(disk.clone()).unwrap();
                }
                _ => {
                    let mut ops: Vec<Op> = (0..1 + rng.below(3)).map(|_| random_op(&mut rng)).collect();
                    match rng.below(40) {
                        0 => ops.clear(),
                        1 => ops.push(Op::Delete { key: vec![] }),
                        2 => ops.push(Op::Put { key: vec![1; codec::MAX_KEY + rng.below(2)], value: vec![] }),
                        3 => ops = vec![Op::Put { key: vec![1], value: vec![0; codec::MAX_PAYLOAD - 20 - rng.below(3)] }],
                        _ => {}
                    }
                    let expected = theirs.write(ops.iter().map(to_ref).collect());
                    match (mine.write(ops), expected) {
                        (Ok(seq), Some(want)) => assert_eq!(seq, want, "{at}"),
                        (Err(Error::Invalid(_)), None) => {}
                        (got, want) => panic!("{at}: got {got:?}, the reference says {want:?}"),
                    }
                }
            }
            assert_eq!(mine.last_seq(), theirs.last_seq(), "{at}");
            let key = vec![b'a' + rng.below(6) as u8; 1 + rng.below(3)];
            let to = vec![b'a' + rng.below(7) as u8; rng.below(3)];
            let to = rng.percent(70).then_some(&to[..]);
            assert_eq!(mine.get(&key).map(<[u8]>::to_vec), theirs.get(&key), "get {key:?}, {at}");
            assert_eq!(mine.scan(&key, to), theirs.scan(&key, to), "scan {key:?}..{to:?}, {at}");
        }
    }
}

// rule: S1 v1, S2 v1, S8 v1, S10 v1, S11 v1, S12 v1
#[test]
fn the_same_answers_while_time_passes() {
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let (disk, clock) = (SimDisk::new(), SimClock::at(1_800_000_000_000));
        let open = || Store::open_with_clock(disk.clone(), clock.for_store()).unwrap();
        let (mut mine, mut theirs) = (open(), reference::Store::at(clock.now()));
        for step in 0..60 {
            let at = format!("seed {seed}, step {step}");
            let key = vec![b'a' + rng.below(6) as u8; 1 + rng.below(3)];
            match rng.below(20) {
                0 => mine.compact().unwrap(),
                1 => {
                    drop(mine);
                    mine = open();
                }
                2..=7 => {
                    clock.wait(rng.below(1500) as u64);
                    theirs.now = clock.now();
                }
                8..=10 => {
                    let seconds = 1 + rng.below(4) as u64;
                    let same = reference::Op::PutUntil(key.clone(), vec![step], clock.now() + 1000 * seconds);
                    assert_eq!(mine.put_ttl(&key, &[step], seconds).ok(), theirs.write(vec![same]), "{at}");
                }
                _ => {
                    let ops: Vec<Op> = (0..1 + rng.below(3)).map(|_| random_op_at(&mut rng, clock.now())).collect();
                    assert_eq!(mine.write(ops.clone()).ok(), theirs.write(ops.iter().map(to_ref).collect()), "{at}");
                }
            }
            assert_eq!(mine.last_seq(), theirs.last_seq(), "{at}");
            let to = vec![b'a' + rng.below(7) as u8; rng.below(3)];
            let to = rng.percent(70).then_some(&to[..]);
            assert_eq!(mine.get(&key).map(<[u8]>::to_vec), theirs.get(&key), "get {key:?}, {at}");
            assert_eq!(mine.scan(&key, to), theirs.scan(&key, to), "scan {key:?}..{to:?}, {at}");
        }
    }
}
