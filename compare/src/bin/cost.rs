//! What one operation costs, for the previous version or this one.
//!
//!     cost list
//!     cost <old|new> <case>          runs the case once; valgrind counts the work inside `measured`
//!     cost <old|new> <case> time     the best of 15 runs on this machine's clock
//!
//! Prints JSON: operations, disk syncs, bytes written, and for the cluster what was sent.

use compare::disk_for_both;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::rc::Rc;
use testkit::Rng;

/// Files in memory that count what is asked of them. No crashes, so that it costs little itself.
#[derive(Clone, Default)]
struct Counting(Rc<RefCell<Counts>>, u8);

#[derive(Default)]
struct Counts {
    files: BTreeMap<(u8, String), Vec<u8>>,
    syncs: u64,
    written: u64,
}

impl Counting {
    /// A folder of its own on the same disk.
    fn folder(&self, id: u8) -> Counting {
        Counting(self.0.clone(), id)
    }
    fn at(&self, name: &str) -> (u8, String) {
        (self.1, name.into())
    }
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.borrow().files.get(&self.at(name)).cloned())
    }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut c = self.0.borrow_mut();
        c.written += data.len() as u64;
        if let Some(file) = c.files.get_mut(&self.at(name)) {
            file.extend_from_slice(data);
        } else {
            c.files.insert(self.at(name), data.to_vec());
        }
        Ok(())
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        if let Some(file) = self.0.borrow_mut().files.get_mut(&self.at(name)) {
            file.truncate(len as usize);
        }
        Ok(())
    }
    fn sync(&mut self, _: &str) -> io::Result<()> {
        self.0.borrow_mut().syncs += 1;
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let mut c = self.0.borrow_mut();
        let file = c.files.remove(&self.at(from)).ok_or(io::ErrorKind::NotFound)?;
        c.files.insert(self.at(to), file);
        Ok(())
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.0.borrow_mut().files.remove(&self.at(name));
        Ok(())
    }
    fn sync_dir(&mut self) -> io::Result<()> {
        self.0.borrow_mut().syncs += 1;
        Ok(())
    }
    fn reset(&self) {
        let mut c = self.0.borrow_mut();
        (c.syncs, c.written) = (0, 0);
    }
}
disk_for_both!(Counting);

/// Valgrind counts only what runs in here. The name must stay as it is in the program.
#[no_mangle]
#[inline(never)]
fn measured(work: &mut dyn FnMut()) {
    work();
}

#[derive(Default)]
struct Cost {
    ops: u64,
    syncs: u64,
    written: u64,
    messages: u64,
    entries: u64,
    nanos: u128,
}

fn run(ops: u64, disk: &Counting, mut work: impl FnMut()) -> Cost {
    disk.reset();
    let start = std::time::Instant::now();
    measured(&mut work);
    let nanos = start.elapsed().as_nanos();
    let c = disk.0.borrow();
    Cost { ops, syncs: c.syncs, written: c.written, nanos, ..Cost::default() }
}

fn key(i: usize) -> Vec<u8> {
    format!("key{:06}", i * 7919 % 2000).into_bytes()
}

macro_rules! version {
    ($name:ident, $krate:ident) => {
        mod $name {
            use super::*;
            use std::hint::black_box;
            use $krate::raft::{Envelope, Msg, Node, Role};
            use $krate::store::Store;

            /// A store with 2,000 keys, all in the log.
            fn filled() -> (Counting, Store<Counting>) {
                let disk = Counting::default();
                let mut store = Store::open(disk.clone()).unwrap();
                let mut rng = Rng::new(1);
                for i in 0..2000 {
                    store.put(&key(i), &rng.bytes(64)).unwrap();
                }
                store.sync().unwrap();
                (disk, store)
            }

            fn count(sent: &[Envelope], cost: &mut Cost) {
                cost.messages += sent.len() as u64;
                for e in sent {
                    if let Msg::Append { entries, .. } = &e.msg {
                        cost.entries += entries.len() as u64;
                    }
                }
            }

            /// 200 proposals on a cluster of three, with a network that is `delay` proposals behind.
            fn cluster(delay: usize) -> Cost {
                let disk = Counting::default();
                let ids = [0u8, 1, 2];
                // One counter for all three, because a follower's syncs cost as much as the leader's.
                let folder = |id| disk.folder(id);
                let mut nodes: Vec<_> =
                    ids.iter().map(|&id| Node::open(id, ids.iter().copied().filter(|&p| p != id).collect(), folder(id)).unwrap()).collect();
                let mut waiting: std::collections::VecDeque<Vec<Envelope>> = [nodes[0].campaign().unwrap()].into();
                let deliver = |nodes: &mut Vec<Node<Counting>>, waiting: &mut std::collections::VecDeque<Vec<Envelope>>, cost: &mut Cost| {
                    let mut next = vec![];
                    for e in waiting.pop_front().unwrap_or_default() {
                        next.extend(nodes[e.to as usize].step(e).unwrap());
                    }
                    count(&next, cost);
                    waiting.push_back(next);
                };
                for _ in 0..6 {
                    deliver(&mut nodes, &mut waiting, &mut Cost::default());
                }
                assert!(nodes[0].role() == Role::Leader);
                waiting = vec![vec![]; delay].into();
                let mut sent = Cost::default();
                let mut cost = run(200, &disk, || {
                    for i in 0..200usize {
                        let (_, out) = nodes[0].propose(vec![i as u8; 64]).unwrap();
                        count(&out, &mut sent);
                        deliver(&mut nodes, &mut waiting, &mut sent);
                        waiting.back_mut().unwrap().extend(out);
                    }
                    while nodes[0].commit_index() < 200 {
                        let beat = nodes[0].heartbeat().unwrap();
                        waiting.back_mut().unwrap().extend(beat);
                        for _ in 0..=delay {
                            deliver(&mut nodes, &mut waiting, &mut sent);
                        }
                    }
                });
                (cost.messages, cost.entries) = (sent.messages, sent.entries);
                cost
            }

            pub fn case(name: &str) -> Option<Cost> {
                let (disk, mut store) = filled();
                let value = vec![7u8; 64];
                // Made before, so that only the store's own work is counted.
                let keys: Vec<Vec<u8>> = (0..2000).map(key).collect();
                Some(match name {
                    "write and sync" => run(500, &disk, || {
                        for i in 0..500 {
                            store.put(&keys[i], &value).unwrap();
                            store.sync().unwrap();
                        }
                    }),
                    "write 100, sync once" => run(1000, &disk, || {
                        for i in 0..1000 {
                            store.put(&keys[i], &value).unwrap();
                            if i % 100 == 99 {
                                store.sync().unwrap();
                            }
                        }
                    }),
                    "read" => run(2000, &disk, || {
                        for i in 0..2000 {
                            black_box(store.get(&keys[i]));
                        }
                    }),
                    "scan 100 keys" => run(20, &disk, || {
                        for _ in 0..20 {
                            assert_eq!(black_box(store.scan(b"key000100", Some(b"key000200"))).len(), 100);
                        }
                    }),
                    "open 2,000 writes" => run(1, &disk, || {
                        black_box(Store::open(disk.clone()).unwrap());
                    }),
                    "compact 2,000 keys" => run(1, &disk, || store.compact().unwrap()),
                    "replicate, fast network" => cluster(1),
                    "replicate, slow network" => cluster(40),
                    _ => return None,
                })
            }
        }
    };
}
version!(old, minikv_prev);
version!(new, minikv);

const CASES: [&str; 8] = [
    "write and sync",
    "write 100, sync once",
    "read",
    "scan 100 keys",
    "open 2,000 writes",
    "compact 2,000 keys",
    "replicate, fast network",
    "replicate, slow network",
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (version, name, runs) = match args[..] {
        ["list"] => return CASES.iter().for_each(|c| println!("{c}")),
        [version, name] => (version, name, 1),
        [version, name, "time"] => (version, name, 15),
        _ => panic!("cost list | cost <old|new> <case> [time]"),
    };
    let case = || if version == "old" { old::case(name) } else { new::case(name) }.expect("a known case");
    let c = (0..runs).map(|_| case()).min_by_key(|c| c.nanos).unwrap();
    println!(
        r#"{{"ops":{},"syncs":{},"written":{},"messages":{},"entries":{},"nanos":{}}}"#,
        c.ops, c.syncs, c.written, c.messages, c.entries, c.nanos
    );
}
