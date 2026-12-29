//! S1 to S5, S8: the fuzzer picks the calls and the moments of the crashes.
#![no_main]
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::{codec::Op, store::{Error, Store}};
use testkit::{store_sim::check_recovered, to_ref, Rng, SimDisk};

#[derive(Arbitrary, Debug)]
enum Call {
    Put(u8, Vec<u8>),
    Delete(u8),
    Batch(Vec<(u8, Option<u8>)>),
    Sync,
    Compact,
    Reopen,
    PowerOffAfter(u8),
    Crash(u64),
}

// rule: S1 v1, S2 v1, S3 v1, S4 v1, S5 v1, S8 v1
fuzz_target!(|calls: Vec<Call>| {
    let disk = SimDisk::new();
    let mut store = Store::open(disk.clone()).unwrap();
    let mut model = reference::Store::new();
    let (mut synced, mut down) = (0, false);
    for call in calls {
        let result = match call {
            Call::PowerOffAfter(n) if !down => {
                disk.power_off_after(n as u64 % 8);
                continue;
            }
            Call::Crash(seed) => {
                drop(store);
                disk.crash(&mut Rng::new(seed));
                store = Store::open(disk.clone()).unwrap();
                check_recovered(&store, &mut model, synced).unwrap();
                down = false;
                continue;
            }
            _ if down => continue,
            Call::Reopen => {
                disk.clear_fault();
                drop(store);
                store = Store::open(disk.clone()).unwrap();
                let all = model.last_seq();
                check_recovered(&store, &mut model, all).unwrap();
                continue;
            }
            Call::Sync => store.sync().map(|_| synced = model.last_seq()),
            Call::Compact => store.compact().map(|_| synced = model.last_seq()),
            Call::Put(..) | Call::Delete(_) | Call::Batch(_) => {
                let ops: Vec<Op> = match call {
                    Call::Put(k, value) => vec![Op::Put { key: vec![k], value }],
                    Call::Delete(k) => vec![Op::Delete { key: vec![k] }],
                    Call::Batch(list) => list
                        .into_iter()
                        .map(|(k, v)| match v {
                            Some(v) => Op::Put { key: vec![k], value: vec![v] },
                            None => Op::Delete { key: vec![k] },
                        })
                        .collect(),
                    _ => unreachable!(),
                };
                let want = model.write(ops.iter().map(to_ref).collect());
                match store.write(ops) {
                    Err(Error::Invalid(_)) => {
                        assert_eq!(want, None);
                        Ok(())
                    }
                    other => other.map(|seq| assert_eq!(Some(seq), want)),
                }
            }
            _ => continue,
        };
        match result {
            Ok(()) => assert_eq!(store.scan(b"", None), model.state_at(model.last_seq())),
            Err(Error::Io(_)) => down = true,
            Err(e) => panic!("unexpected {e:?}"),
        }
    }
});
