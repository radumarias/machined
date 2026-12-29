//! Differential tests: the rewrite and the reference get the same input and must agree.
//! The store, and the bytes on disk. No crashes and no faults here.
use minikv::codec::{self, Op, Record};
use minikv::store::{Error, Store};
use testkit::{store_sim::random_op, to_ref, Rng, SimDisk};

#[test]
fn the_same_bytes() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let ops: Vec<Op> = (0..rng.below(5)).map(|_| random_op(&mut rng)).collect();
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
            let prefix = &key[..rng.below(key.len() + 1)];
            let want = theirs.scan(b"", None).iter().filter(|(k, _)| k.starts_with(prefix)).count();
            assert_eq!(mine.count(prefix), want, "count {prefix:?}, {at}");
        }
    }
}
