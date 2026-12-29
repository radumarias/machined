//! S9, S2: a log made of any bytes, some of them valid frames, opens or is refused.
//! What opened must accept a write, sync it and find it again.
#![no_main]
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::{codec::encode_frame, raft::Node, store::Store};
use testkit::{SimClock, SimDisk};

#[derive(Arbitrary, Debug)]
enum Part {
    Raw(Vec<u8>),
    Framed(Vec<u8>),
    Write { seq: u8, key: u8, value: Vec<u8> },
    WriteUntil { seq: u8, key: u8, value: Vec<u8>, ends: u64 },
}

// rule: S2 v1, S9 v1, S12 v1, R7 v1
fuzz_target!(|parts: Vec<Part>| {
    let mut log = Vec::new();
    for part in &parts {
        match part {
            Part::Raw(bytes) => log.extend(bytes),
            Part::Framed(bytes) => log.extend(encode_frame(bytes).unwrap()),
            Part::Write { seq, key, value } => {
                let ops = [reference::Op::Put(vec![*key], value.clone())];
                log.extend(reference::encode_frame(&reference::encode_record(*seq as u64, &ops)));
            }
            Part::WriteUntil { seq, key, value, ends } => {
                let ops = [reference::Op::PutUntil(vec![*key], value.clone(), *ends)];
                log.extend(reference::encode_frame(&reference::encode_record(*seq as u64, &ops)));
            }
        }
    }
    let _ = Node::open(1, vec![0, 2], SimDisk::with_file("raft", log.clone()));
    let disk = SimDisk::with_file("wal", log);
    // It stands still, or a key could end between two looks at the store.
    let clock = SimClock::at(u64::MAX / 2);
    let Ok(mut store) = Store::open_with_clock(disk.clone(), clock.for_store()) else { return };
    let before = store.last_seq();
    assert_eq!(store.put(b"new", b"value").unwrap(), before + 1);
    store.sync().unwrap();
    let state = store.scan(b"", None);
    drop(store);
    disk.crash_losing_all();
    let store = Store::open_with_clock(disk, clock.for_store()).unwrap();
    assert_eq!((store.scan(b"", None), store.last_seq()), (state, before + 1));
});
