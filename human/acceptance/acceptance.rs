//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person writes these tests. No person wrote or approved them.
//!
//! Hidden acceptance tests. The author agent never saw this file while it worked. Its
//! SHA-256 was committed first (`human/acceptance/COMMITMENT.md`) and the file itself only after
//! the code was finished, so the history shows that nobody adjusted it to the code.
//! Since then only `lead` has changed (decision 10), and the comments that name rules were added.

use minikv::codec::{decode_record, encode_frame, encode_record, Op, Record};
use minikv::raft::{Entry, Envelope, Msg, Node, Role};
use minikv::store::{Error, Store};
use testkit::{store_sim::check_recovered, to_ref, Rng, SimDisk};

fn put(k: &[u8], v: &[u8]) -> Op {
    Op::Put { key: k.to_vec(), value: v.to_vec() }
}

/// Runs a fixed day in the life of a store until the power goes. Returns what is synced.
fn day(disk: &SimDisk, model: &mut reference::Store) -> u64 {
    let mut synced = 0;
    let Ok(mut s) = Store::open(disk.clone()) else { return 0 };
    for i in 0..12u8 {
        let ops = vec![put(&[i % 5], &[i; 9]), put(b"shared", &[i]), Op::Delete { key: vec![(i + 1) % 5] }];
        model.write(ops.iter().map(to_ref).collect()).unwrap();
        if s.write(ops).is_err() {
            return synced;
        }
        if i % 3 == 2 {
            if s.sync().is_err() {
                return synced;
            }
            synced = s.last_seq();
        }
        if i % 5 == 4 {
            if s.compact().is_err() {
                return synced;
            }
            synced = s.last_seq();
        }
    }
    synced
}

// rule: S3 v1, S4 v1, S8 v1
#[test]
fn a1_power_loss_at_every_single_moment() {
    let whole = SimDisk::new();
    day(&whole, &mut reference::Store::new());
    for moment in 0..whole.changes_done() {
        for seed in 0..40 {
            let (disk, mut model) = (SimDisk::new(), reference::Store::new());
            disk.power_off_after(moment);
            let synced = day(&disk, &mut model);
            if seed == 0 { disk.crash_losing_all() } else { disk.crash(&mut Rng::new(seed)) }
            let s = Store::open(disk.clone()).unwrap_or_else(|e| panic!("moment {moment}, seed {seed}: {e:?}"));
            let p = check_recovered(&s, &mut model, synced).unwrap_or_else(|e| panic!("moment {moment}, seed {seed}: {e}"));
            drop(s);
            // What came back once must come back again.
            disk.crash_losing_all();
            let s = Store::open(disk).unwrap();
            check_recovered(&s, &mut model, p).unwrap_or_else(|e| panic!("moment {moment}, seed {seed}, second time: {e}"));
        }
    }
}

// rule: S3 v1
#[test]
fn a2_a_value_may_look_like_a_piece_of_the_log() {
    let inner = encode_frame(&encode_record(&Record { seq: 3, ops: vec![put(b"evil", b"1")] }).unwrap()).unwrap();
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"a", b"1").unwrap();
    s.sync().unwrap();
    s.put(b"copy", &[inner, vec![0; 50]].concat()).unwrap();
    drop(s);
    let wal = disk.file("wal").unwrap();
    // The last write was torn after the inner frame. That is an ordinary crash.
    disk.set_file("wal", wal[..wal.len() - 20].to_vec());
    let s = Store::open(disk).expect("S3: a torn last write is not damage");
    assert_eq!((s.last_seq(), s.get(b"evil"), s.get(b"a")), (1, None, Some(&b"1"[..])));
}

// rule: S8 v1
#[test]
fn a3_a_store_bigger_than_one_frame_can_be_compacted() {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    for i in 0..40u8 {
        s.put(&[i], &vec![i; 100_000]).unwrap();
    }
    s.compact().unwrap();
    s.put(b"after", b"x").unwrap();
    s.sync().unwrap();
    drop(s);
    disk.crash_losing_all();
    let s = Store::open(disk).unwrap();
    assert_eq!((s.last_seq(), s.scan(b"", None).len()), (41, 41));
    assert!((0..40u8).all(|i| s.get(&[i]) == Some(&vec![i; 100_000][..])));
}

// rule: S6 v1
#[test]
fn a4_a_damaged_snapshot_is_reported() {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"a", b"something long enough to hit").unwrap();
    s.compact().unwrap();
    drop(s);
    for name in disk.file_names() {
        let data = disk.file(&name).unwrap();
        for at in 0..data.len() {
            let hurt = disk.fork();
            let mut bytes = data.clone();
            bytes[at] ^= 0x10;
            hurt.set_file(&name, bytes);
            match Store::open(hurt) {
                Err(Error::Corrupt(_)) => {}
                Err(e) => panic!("{name}, byte {at}: {e:?}"),
                Ok(s) => assert_eq!(s.get(b"a"), Some(&b"something long enough to hit"[..]), "{name}, byte {at}: silent loss"),
            }
        }
    }
}

// rule: S1 v1
#[test]
fn a5_keys_are_bytes_in_byte_order() {
    let mut s = Store::open(SimDisk::new()).unwrap();
    for k in [&[0xFF][..], &[0], &[0, 0], &[0x7F, 0xFF], &[0x80], "ă".as_bytes()] {
        s.put(k, b"").unwrap();
    }
    let keys: Vec<_> = s.scan(b"", None).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, [&[0][..], &[0, 0], &[0x7F, 0xFF], &[0x80], "ă".as_bytes(), &[0xFF]]);
    assert_eq!(s.scan(&[0, 0], Some(&[0x80])).len(), 2);
    assert_eq!(s.get(&[0xFF]), Some(&b""[..]));
}

fn cluster(disks: &[SimDisk]) -> Vec<Node<SimDisk>> {
    let n = disks.len() as u8;
    (0..n).map(|id| Node::open(id, (0..n).filter(|p| *p != id).collect(), disks[id as usize].clone()).unwrap()).collect()
}

/// Delivers all mail except to or from the nodes that are cut off.
fn settle(nodes: &mut [Node<SimDisk>], mut mail: Vec<Envelope>, cut: &[u8]) {
    while !mail.is_empty() {
        let env = mail.remove(0);
        if !cut.contains(&env.to) && !cut.contains(&env.from) {
            mail.extend(nodes[env.to as usize].step(env).unwrap());
        }
    }
}

fn lead(nodes: &mut [Node<SimDisk>], id: usize, cut: &[u8]) {
    // A node that still leads an old term learns that it is over from the answers to a
    // heartbeat (decision 10). This line is the only change since the tests were opened.
    let mail = nodes[id].heartbeat().unwrap();
    settle(nodes, mail, cut);
    while nodes[id].role() != Role::Leader {
        let mail = nodes[id].campaign().unwrap();
        settle(nodes, mail, cut);
    }
}

// rule: R5 v1
#[test]
fn a6_an_old_entry_on_a_majority_is_not_yet_committed() {
    // The case in figure 8 of the Raft paper, with three nodes.
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut n = cluster(&disks);
    lead(&mut n, 0, &[]);
    let (_, mail) = n[0].propose(b"old".to_vec()).unwrap();
    settle(&mut n, mail, &[1, 2]);
    lead(&mut n, 1, &[0]);
    let (_, mail) = n[1].propose(b"new".to_vec()).unwrap();
    settle(&mut n, mail, &[0, 2]);
    lead(&mut n, 0, &[1]);
    for _ in 0..4 {
        let mail = n[0].heartbeat().unwrap();
        settle(&mut n, mail, &[1]);
    }
    assert_eq!(n[2].entry(1).map(|e| &e.data[..]), Some(&b"old"[..]), "the old entry is on two of three nodes");
    assert_eq!(n[0].commit_index(), 0, "R5: and node 1 can still replace it");
    lead(&mut n, 1, &[0]);
    let (_, mail) = n[1].propose(b"newer".to_vec()).unwrap();
    settle(&mut n, mail, &[]);
    for _ in 0..4 {
        let mail = n[1].heartbeat().unwrap();
        settle(&mut n, mail, &[]);
    }
    for node in &n {
        assert_eq!((node.commit_index(), &node.entry(1).unwrap().data[..]), (2, &b"new"[..]));
    }
}

// rule: R3 v1, S3 v1
#[test]
fn a7_stores_fed_by_the_replicated_log_agree() {
    let disks: Vec<SimDisk> = (0..5).map(|_| SimDisk::new()).collect();
    let store_disks: Vec<SimDisk> = (0..5).map(|_| SimDisk::new()).collect();
    let mut n = cluster(&disks);
    let mut rng = Rng::new(7);
    let mut seq = 0;
    for round in 0..12 {
        let leader = rng.below(5);
        let cut = [((leader + 1 + rng.below(4)) % 5) as u8];
        lead(&mut n, leader, &cut);
        for _ in 0..8 {
            seq += 1;
            let ops = (0..1 + rng.below(3)).map(|_| testkit::store_sim::random_op(&mut rng)).collect();
            let data = encode_record(&Record { seq, ops }).unwrap();
            let (_, mail) = n[leader].propose(data).unwrap();
            settle(&mut n, mail, &cut);
        }
        for _ in 0..100 {
            let mail = n[leader].heartbeat().unwrap();
            settle(&mut n, mail, &[]);
        }
        // Every store crashes, comes back and applies what it is missing.
        let mut states = Vec::new();
        for (node, disk) in n.iter().zip(&store_disks) {
            disk.crash(&mut rng);
            let mut s = Store::open(disk.clone()).unwrap();
            assert_eq!(node.commit_index(), n[leader].last_index(), "round {round}");
            for i in s.last_seq() + 1..=node.commit_index() {
                assert_eq!(s.write(decode_record(&node.entry(i).unwrap().data).unwrap().ops).unwrap(), i);
            }
            if rng.percent(50) {
                s.sync().unwrap();
            }
            states.push(s.scan(b"", None));
        }
        assert!(states.windows(2).all(|w| w[0] == w[1]), "round {round}: the stores differ");
        drop(n);
        disks.iter().for_each(SimDisk::crash_losing_all);
        n = cluster(&disks);
    }
}

// rule: R4 v1, R7 v1
#[test]
fn a8_a_new_node_catches_up_on_a_long_log() {
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut n = cluster(&disks);
    lead(&mut n, 0, &[2]);
    for i in 0..60u8 {
        let (_, mail) = n[0].propose(vec![i; 50_000]).unwrap();
        settle(&mut n, mail, &[2]);
    }
    assert!(matches!(n[0].propose(vec![0; 2 << 20]), Err(Error::Invalid(_))), "R7: too much data");
    assert_eq!(n[0].last_index(), 60);
    for _ in 0..130 {
        let mail = n[0].heartbeat().unwrap();
        settle(&mut n, mail, &[]);
    }
    assert_eq!(n[2].commit_index(), 60);
    drop(n);
    disks[2].crash_losing_all();
    assert_eq!(cluster(&disks)[2].entry(60), Some(&Entry { term: 1, data: vec![59; 50_000] }));
}

// rule: R5 v1, R6 v1
#[test]
fn a9_an_acknowledgement_from_an_old_term_counts_for_nothing() {
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut n = cluster(&disks);
    lead(&mut n, 0, &[]);
    n[0].propose(b"a".to_vec()).unwrap();
    n[0].step(Envelope { from: 1, to: 0, msg: Msg::Vote { term: 9, granted: false } }).unwrap();
    assert_eq!((n[0].role(), n[0].term()), (Role::Follower, 9));
    while n[0].role() != Role::Leader {
        let term = n[0].campaign().map(|_| n[0].term()).unwrap();
        n[0].step(Envelope { from: 1, to: 0, msg: Msg::Vote { term, granted: true } }).unwrap();
    }
    n[0].propose(b"b".to_vec()).unwrap();
    n[0].step(Envelope { from: 2, to: 0, msg: Msg::AppendReply { term: 1, ok: true, match_index: 2 } }).unwrap();
    assert_eq!(n[0].commit_index(), 0);
}
