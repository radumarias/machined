//! Example tests for replication. Rules R1 to R8, on hand-written message exchanges.
use minikv::codec::{decode_frame, encode_frame, MAX_PAYLOAD};
use minikv::raft::{Entry, Envelope, Msg, Node, Role};
use minikv::store::Error;
use testkit::SimDisk;

fn node(id: u8, disk: &SimDisk) -> Node<SimDisk> {
    Node::open(id, (0..3).filter(|p| *p != id).collect(), disk.clone()).unwrap()
}

fn msg(from: u8, to: u8, msg: Msg) -> Envelope {
    Envelope { from, to, msg }
}

fn append(term: u64, prev: (u64, u64), terms: &[u64], commit: u64) -> Envelope {
    let entries = terms.iter().map(|t| Entry { term: *t, data: vec![*t as u8] }).collect();
    msg(0, 1, Msg::Append { term, prev_index: prev.0, prev_term: prev.1, entries, commit })
}

fn reply(out: Vec<Envelope>) -> Msg {
    assert_eq!(out.len(), 1, "{out:?}");
    out.into_iter().next().unwrap().msg
}

/// Delivers everything until nothing is left.
fn settle(nodes: &mut [Node<SimDisk>], mut mail: Vec<Envelope>) {
    while let Some(env) = mail.pop() {
        mail.extend(nodes[env.to as usize].step(env).unwrap());
    }
}

// rule: R5 v1
#[test]
fn an_election_and_a_write() {
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut nodes: Vec<_> = (0..3).map(|i| node(i, &disks[i as usize])).collect();
    let mail = nodes[0].campaign().unwrap();
    assert_eq!(mail.len(), 2);
    settle(&mut nodes, mail);
    assert_eq!(nodes[0].role(), Role::Leader);
    let (index, mail) = nodes[0].propose(b"x".to_vec()).unwrap();
    assert_eq!(index, 1);
    settle(&mut nodes, mail);
    assert_eq!(nodes[0].commit_index(), 1);
    let mail = nodes[0].heartbeat().unwrap();
    settle(&mut nodes, mail);
    assert!(nodes.iter().all(|n| n.commit_index() == 1 && n.entry(1).unwrap().data == b"x"));
    assert!(matches!(nodes[1].propose(b"y".to_vec()), Err(Error::Invalid(_))));
}

// rule: R5 v1
#[test]
fn a_lone_node_leads_and_commits() {
    let mut n = Node::open(0, vec![], SimDisk::new()).unwrap();
    assert!(n.campaign().unwrap().is_empty());
    assert_eq!((n.role(), n.term()), (Role::Leader, 1));
    n.propose(b"x".to_vec()).unwrap();
    assert_eq!(n.commit_index(), 1);
}

// rule: R1 v1, R4 v1
#[test]
fn r1_one_vote_per_term_even_after_a_restart() {
    let disk = SimDisk::new();
    let mut n = node(1, &disk);
    let ask = |from| msg(from, 1, Msg::RequestVote { term: 5, last_index: 0, last_term: 0 });
    assert_eq!(reply(n.step(ask(0)).unwrap()), Msg::Vote { term: 5, granted: true });
    assert_eq!(reply(n.step(ask(2)).unwrap()), Msg::Vote { term: 5, granted: false });
    drop(n);
    disk.crash_losing_all();
    let mut n = node(1, &disk);
    assert_eq!((n.term(), n.voted_for()), (5, Some(0)));
    assert_eq!(reply(n.step(ask(2)).unwrap()), Msg::Vote { term: 5, granted: false });
    assert_eq!(reply(n.step(ask(0)).unwrap()), Msg::Vote { term: 5, granted: true });
}

// rule: R3 v1
#[test]
fn r3_no_vote_for_a_shorter_log() {
    let mut n = node(1, &SimDisk::new());
    n.step(append(2, (0, 0), &[1, 2], 0)).unwrap();
    let ask = |last_index, last_term| msg(2, 1, Msg::RequestVote { term: 3, last_index, last_term });
    assert_eq!(reply(n.step(ask(5, 1)).unwrap()), Msg::Vote { term: 3, granted: false });
    assert_eq!(reply(n.step(ask(1, 2)).unwrap()), Msg::Vote { term: 3, granted: false });
    assert_eq!(reply(n.step(ask(2, 2)).unwrap()), Msg::Vote { term: 3, granted: true });
}

// rule: R2 v1, R6 v1
#[test]
fn r2_a_gap_is_refused_and_a_conflict_is_replaced() {
    let mut n = node(1, &SimDisk::new());
    assert_eq!(reply(n.step(append(1, (1, 1), &[1], 0)).unwrap()), Msg::AppendReply { term: 1, ok: false, match_index: 0 });
    n.step(append(1, (0, 0), &[1, 1, 1], 0)).unwrap();
    assert_eq!(reply(n.step(append(2, (1, 1), &[2], 0)).unwrap()), Msg::AppendReply { term: 2, ok: true, match_index: 2 });
    assert_eq!((n.last_index(), n.entry(2).unwrap().term), (2, 2));
}

// rule: R6 v1
#[test]
fn r6_an_old_append_removes_nothing() {
    let mut n = node(1, &SimDisk::new());
    n.step(append(1, (0, 0), &[1, 1, 1], 0)).unwrap();
    assert_eq!(reply(n.step(append(1, (0, 0), &[1], 0)).unwrap()), Msg::AppendReply { term: 1, ok: true, match_index: 1 });
    assert_eq!(n.last_index(), 3);
}

// rule: R6 v1
#[test]
fn r6_commit_covers_only_what_the_message_proved() {
    let mut n = node(1, &SimDisk::new());
    n.step(append(1, (0, 0), &[1, 1, 1], 0)).unwrap();
    // The new leader has only proved entry 1 so far; entries 2 and 3 may be wrong.
    n.step(append(2, (1, 1), &[], 3)).unwrap();
    assert_eq!(n.commit_index(), 1);
}

// rule: R4 v1
#[test]
fn r4_the_log_survives_a_crash() {
    let disk = SimDisk::new();
    let mut n = node(1, &disk);
    n.step(append(3, (0, 0), &[1, 3], 2)).unwrap();
    n.step(append(4, (1, 1), &[4], 1)).unwrap();
    drop(n);
    disk.crash_losing_all();
    let n = node(1, &disk);
    assert_eq!((n.term(), n.last_index(), n.commit_index(), n.role()), (4, 2, 0, Role::Follower));
    assert_eq!(n.entry(2).unwrap().term, 4);
}

// rule: R7 v1
#[test]
fn r7_a_disk_failure_stops_the_node() {
    let disk = SimDisk::new();
    let mut n = node(1, &disk);
    n.campaign().unwrap();
    disk.error_after(0);
    assert!(matches!(n.step(append(3, (0, 0), &[3], 0)), Err(Error::Io(_))));
    assert!(matches!(n.step(append(3, (0, 0), &[3], 0)), Err(Error::Poisoned)));
}

// rule: R4 v1
#[test]
fn r4_a_restart_does_not_trust_what_a_failed_sync_left() {
    for fail_after in 0..6 {
        let disk = SimDisk::new();
        let mut n = node(1, &disk);
        disk.error_after(fail_after);
        let _ = n.step(append(1, (0, 0), &[1], 0));
        // The process restarts, the machine stays up. The same message comes again.
        drop(n);
        disk.clear_fault();
        let mut n = node(1, &disk);
        assert_eq!(reply(n.step(append(1, (0, 0), &[1], 0)).unwrap()), Msg::AppendReply { term: 1, ok: true, match_index: 1 });
        drop(n);
        disk.crash_losing_all();
        assert_eq!(node(1, &disk).last_index(), 1, "failed at call {fail_after}: an acknowledged entry is gone");
    }
}

// rule: R5 v1
#[test]
fn r5_a_majority_does_not_commit_an_older_term() {
    let disk = SimDisk::new();
    let mut n = node(1, &disk);
    n.step(append(1, (0, 0), &[1], 0)).unwrap();
    n.campaign().unwrap();
    let term = n.term();
    n.step(msg(2, 1, Msg::Vote { term, granted: true })).unwrap();
    assert_eq!(n.role(), Role::Leader);
    n.step(msg(2, 1, Msg::AppendReply { term, ok: true, match_index: 1 })).unwrap();
    assert_eq!(n.commit_index(), 0, "entry 1 is from term 1, and this is term {term}");
    n.propose(b"mine".to_vec()).unwrap();
    n.step(msg(2, 1, Msg::AppendReply { term, ok: true, match_index: 2 })).unwrap();
    assert_eq!(n.commit_index(), 2);
}

/// Node 0, which leads term 1, with a log of `entries` entries that nobody confirmed.
fn leader(entries: usize) -> Node<SimDisk> {
    let mut n = node(0, &SimDisk::new());
    n.step(msg(1, 0, Msg::Append { term: 1, prev_index: 0, prev_term: 0, entries: vec![Entry { term: 1, data: vec![1] }; entries], commit: 0 })).unwrap();
    n.campaign().unwrap();
    n.step(msg(1, 0, Msg::Vote { term: n.term(), granted: true })).unwrap();
    assert_eq!(n.role(), Role::Leader);
    n
}

/// The entries that go to node 1, as (index before the first one, how many). One pair for each message.
fn to_1(out: &[Envelope]) -> Vec<(u64, usize)> {
    let entries = |e: &Envelope| match &e.msg {
        Msg::Append { prev_index, entries, .. } => (*prev_index, entries.len()),
        other => panic!("{other:?}"),
    };
    out.iter().filter(|e| e.to == 1).map(entries).collect()
}

fn propose(n: &mut Node<SimDisk>) -> Vec<Envelope> {
    n.propose(b"x".to_vec()).unwrap().1
}

fn answer(n: &mut Node<SimDisk>, ok: bool, match_index: u64) -> Vec<Envelope> {
    n.step(msg(1, 0, Msg::AppendReply { term: n.term(), ok, match_index })).unwrap()
}

// rule: R8 v2
#[test]
fn r8_each_entry_goes_out_once_and_again_with_a_heartbeat() {
    let mut n = leader(0);
    for i in 0..3 {
        let out = propose(&mut n);
        assert_eq!(out.len(), 2, "one message for each node");
        for e in &out {
            assert!(matches!(&e.msg, Msg::Append { prev_index, entries, .. } if *prev_index == i && entries.len() == 1), "R8: {e:?}");
        }
    }
    for e in n.heartbeat().unwrap() {
        assert!(matches!(&e.msg, Msg::Append { prev_index: 0, entries, .. } if entries.len() == 3), "R8: {e:?}");
    }
    assert_eq!(to_1(&propose(&mut n)), [(3, 1)], "R8: a heartbeat changes nothing for the next entry");
}

// rule: R8 v2
#[test]
fn r8_a_new_leader_sends_only_the_new_entry_from_the_start() {
    // The entries of an earlier leader don't go out by themselves either.
    for older in [0, 5] {
        let mut n = leader(older as usize);
        assert_eq!([1, 2, 3].map(|_| to_1(&propose(&mut n))), [0, 1, 2].map(|i| [(older + i, 1)]), "after {older} older ones");
    }
}

// rule: R6 v1, R8 v2
#[test]
fn r8_a_yes_to_an_early_entry_does_not_send_the_later_ones_again() {
    let mut n = leader(0);
    (0..3).for_each(|_| drop(propose(&mut n)));
    let again = to_1(&answer(&mut n, true, 1));
    assert!(again.iter().all(|(_, entries)| *entries == 0), "R8: entries 2 and 3 may still be on their way: {again:?}");
    assert_eq!(n.commit_index(), 1);
    assert_eq!(to_1(&n.heartbeat().unwrap()), [(1, 2)]);
}

// rule: R6 v1, R8 v2
#[test]
fn r8_a_no_brings_what_is_missing_at_once() {
    let mut n = leader(0);
    (0..3).for_each(|_| drop(propose(&mut n)));
    answer(&mut n, true, 1);
    // Entry 2 got lost, so node 1 can't take entry 3.
    assert_eq!(to_1(&answer(&mut n, false, 0)), [(1, 2)]);
    assert_eq!(to_1(&propose(&mut n)), [(3, 1)]);
    answer(&mut n, true, 4);
    // All of it has arrived. A late copy of that no means nothing any more.
    assert_eq!(to_1(&answer(&mut n, false, 0)), []);
}

/// Entry 1 got lost, and node 1 refuses each of the five that came after it.
// rule: R8 v2
#[test]
fn r8_one_gap_is_filled_once() {
    let mut n = leader(0);
    (0..6).for_each(|_| drop(propose(&mut n)));
    let sent: Vec<_> = (0..5).flat_map(|_| to_1(&answer(&mut n, false, 0))).collect();
    assert_eq!(sent, [(0, 6)]);
    // The next gap is another one.
    answer(&mut n, true, 6);
    (0..2).for_each(|_| drop(propose(&mut n)));
    assert_eq!(to_1(&answer(&mut n, false, 0)), [(6, 2)]);
}

// rule: R8 v2
#[test]
fn r8_a_node_that_lacks_older_entries_gets_them() {
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut nodes = vec![leader(20), node(1, &disks[1]), node(2, &disks[2])];
    let first = propose(&mut nodes[0]);
    let second = propose(&mut nodes[0]);
    settle(&mut nodes, [second, first].concat());
    assert!(nodes.iter().all(|n| n.last_index() == 22), "{:?}", nodes.iter().map(Node::last_index).collect::<Vec<_>>());
    assert_eq!(nodes[0].commit_index(), 22);
}

/// More than one message holds was sent to a node that was down. It is back, nobody writes, and the
/// heartbeat can't carry all of it. The rest may not wait for one heartbeat after the other.
// rule: R8 v2, N3 v1
#[test]
fn r8_one_heartbeat_is_enough_for_a_node_that_is_far_behind() {
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut nodes = vec![leader(0), node(1, &disks[1]), node(2, &disks[2])];
    (0..100).for_each(|i| drop(nodes[0].propose(vec![i; 10_000]).unwrap()));
    let mail = nodes[0].heartbeat().unwrap();
    settle(&mut nodes, mail);
    assert!(nodes.iter().all(|n| n.last_index() == 100), "{:?}", nodes.iter().map(Node::last_index).collect::<Vec<_>>());
}

// rule: R8 v2
#[test]
fn r8_a_restart_changes_nothing() {
    let disk = SimDisk::new();
    let elect = |n: &mut Node<SimDisk>| {
        n.campaign().unwrap();
        n.step(msg(1, 0, Msg::Vote { term: n.term(), granted: true })).unwrap();
    };
    let mut n = node(0, &disk);
    elect(&mut n);
    assert_eq!([1, 2].map(|_| to_1(&propose(&mut n))), [[(0, 1)], [(1, 1)]]);
    drop(n);
    let mut n = node(0, &disk);
    elect(&mut n);
    assert_eq!([1, 2].map(|_| to_1(&propose(&mut n))), [[(2, 1)], [(3, 1)]]);
}

/// Until change 18 a leader sent everything unconfirmed again with each new entry, and nodes with the program
/// from before still do. Here the answers are late, so each message holds all entries so far.
// rule: N7 v1, R6 v1
#[test]
fn n7_an_older_leader_that_sends_everything_again_changes_nothing_twice() {
    let disk = SimDisk::new();
    let mut n = node(1, &disk);
    let mut sizes = vec![];
    // The third message overtakes the second.
    for (sent, has) in [(1, 1), (3, 3), (2, 3), (4, 4), (4, 4)] {
        let yes = Msg::AppendReply { term: 1, ok: true, match_index: sent as u64 };
        assert_eq!(reply(n.step(append(1, (0, 0), &vec![1; sent], 0)).unwrap()), yes);
        assert_eq!(n.last_index(), has);
        sizes.push(disk.file("raft").unwrap().len());
    }
    assert!(sizes[1] == sizes[2] && sizes[3] == sizes[4], "it wrote entries that it had: {sizes:?}");
    // The node with the new program leads now. The older one that led answers as ever.
    n.campaign().unwrap();
    n.step(msg(0, 1, Msg::Vote { term: 2, granted: true })).unwrap();
    for i in 4..6 {
        for e in propose(&mut n) {
            assert!(matches!(&e.msg, Msg::Append { prev_index, entries, .. } if *prev_index == i && entries.len() == 1), "R8: {e:?}");
        }
    }
    n.step(msg(0, 1, Msg::AppendReply { term: 2, ok: true, match_index: 6 })).unwrap();
    assert_eq!(n.commit_index(), 6);
}

/// Node 0 of `size` nodes, in its first election.
fn candidate(size: u8) -> Node<SimDisk> {
    let mut n = Node::open(0, (1..size).collect(), SimDisk::new()).unwrap();
    n.campaign().unwrap();
    n
}

/// Half of the nodes are not a majority: the other half could elect someone too.
// rule: R1 v1
#[test]
fn r1_only_more_than_half_of_the_votes_make_a_leader() {
    for size in 1..=7 {
        let mut n = candidate(size);
        for votes in 1..=size {
            if votes > 1 {
                n.step(msg(votes - 1, 0, Msg::Vote { term: 1, granted: true })).unwrap();
            }
            assert_eq!(n.role() == Role::Leader, votes > size - votes, "R1: {votes} of {size} votes");
        }
    }
}

// rule: R5 v1
#[test]
fn r5_only_more_than_half_of_the_nodes_commit_an_entry() {
    for size in 1..=7 {
        let mut n = candidate(size);
        (1..size).for_each(|id| drop(n.step(msg(id, 0, Msg::Vote { term: 1, granted: true })).unwrap()));
        propose(&mut n);
        for have in 1..=size {
            if have > 1 {
                n.step(msg(have - 1, 0, Msg::AppendReply { term: 1, ok: true, match_index: 1 })).unwrap();
            }
            assert_eq!(n.commit_index() == 1, have > size - have, "R5: {have} of {size} nodes have the entry");
        }
    }
}

/// A no is no vote. Otherwise a candidate that may not lead would keep out one that may.
// rule: R1 v1, R3 v1
#[test]
fn r3_a_no_leaves_the_vote_free() {
    let mut n = node(1, &SimDisk::new());
    n.step(append(2, (0, 0), &[1, 2], 0)).unwrap();
    let ask = |from, term, last_index, last_term| msg(from, 1, Msg::RequestVote { term, last_index, last_term });
    for (why, no) in [("an old term", ask(2, 1, 9, 9)), ("a log that is behind", ask(2, 3, 5, 1))] {
        assert!(matches!(reply(n.step(no).unwrap()), Msg::Vote { granted: false, .. }), "R3: {why}");
        assert_eq!(n.voted_for(), None, "it said no because of {why}");
    }
    assert_eq!(reply(n.step(ask(0, 3, 2, 2)).unwrap()), Msg::Vote { term: 3, granted: true });
}

/// Each number of bytes from what fits with today's layout to one more than a frame holds. Where in between the limit
/// is depends on the layout, which is the author's choice.
fn around_the_limit() -> impl Iterator<Item = Vec<u8>> {
    (MAX_PAYLOAD - 40..=MAX_PAYLOAD + 1).map(|size| vec![7; size])
}

// rule: R7 v1
#[test]
fn r7_data_that_does_not_fit_in_a_frame_is_refused_and_changes_nothing() {
    let (mut taken, mut refused) = (0, 0);
    for data in around_the_limit() {
        let (size, disk) = (data.len(), SimDisk::new());
        let mut n = Node::open(0, vec![], disk.clone()).unwrap();
        n.campaign().unwrap();
        let before = disk.file("raft");
        match n.propose(data.clone()) {
            Ok(_) => {
                taken += 1;
                drop(n);
                let n = Node::open(0, vec![], disk).unwrap();
                assert!(n.entry(1).is_some_and(|e| e.data == data), "R4: {size} bytes were taken and are not there");
            }
            Err(Error::Invalid(_)) => {
                refused += 1;
                assert!(n.last_index() == 0 && disk.file("raft") == before, "R7: {size} bytes were refused and changed something");
                assert_eq!(n.propose(b"x".to_vec()).unwrap().0, 1);
            }
            Err(e) => panic!("R7: {size} bytes: {e:?}"),
        }
    }
    assert!(taken > 0 && refused > 0, "{taken} taken, {refused} refused");
}

/// The same for an entry that comes from another node.
// rule: R7 v1
#[test]
fn r7_an_entry_that_does_not_fit_in_a_frame_does_not_stop_a_node() {
    let (mut taken, mut refused) = (0, 0);
    for data in around_the_limit() {
        let (size, mut n) = (data.len(), node(1, &SimDisk::new()));
        let entries = vec![Entry { term: 1, data }];
        match n.step(msg(0, 1, Msg::Append { term: 1, prev_index: 0, prev_term: 0, entries, commit: 0 })) {
            Ok(_) if n.last_index() == 1 => taken += 1,
            // An error or silence: both are fine, as long as the node goes on.
            result @ (Ok(_) | Err(Error::Invalid(_))) => {
                refused += 1;
                let says_yes = result.is_ok_and(|out| format!("{out:?}").contains("ok: true"));
                assert!(!says_yes, "R4: {size} bytes: it says that it has the entry, and doesn't");
                assert_eq!(n.last_index(), 0, "R7: {size} bytes were refused and are there");
                assert_eq!(reply(n.step(append(1, (0, 0), &[1], 0)).unwrap()), Msg::AppendReply { term: 1, ok: true, match_index: 1 });
            }
            Err(e) => panic!("R7: {size} bytes: {e:?}"),
        }
    }
    assert!(taken > 0 && refused > 0, "{taken} taken, {refused} refused");
}

/// The files of a node that took three entries, one at a time.
fn three_entries() -> SimDisk {
    let disk = SimDisk::new();
    let mut n = node(1, &disk);
    for (prev, data) in [b"one", b"two", b"six"].into_iter().enumerate() {
        let (prev, entries) = (prev as u64, vec![Entry { term: 1, data: data.to_vec() }]);
        n.step(msg(0, 1, Msg::Append { term: 1, prev_index: prev, prev_term: prev.min(1), entries, commit: 0 })).unwrap();
    }
    assert_eq!(n.last_index(), 3);
    disk
}

/// The records in a file, without their frames.
fn records(file: &[u8]) -> Vec<Vec<u8>> {
    let (mut rest, mut records) = (file, Vec::new());
    while !rest.is_empty() {
        let (record, used) = decode_frame(rest).unwrap();
        records.push(record.to_vec());
        rest = &rest[used..];
    }
    records
}

fn frames(records: &[Vec<u8>]) -> Vec<u8> {
    records.iter().flat_map(|r| encode_frame(r).unwrap()).collect()
}

/// One record was written over another one. Each checksum is right, and still entry 2 is gone (S6).
// rule: R7 v1
#[test]
fn r7_an_entry_that_is_missing_between_others_is_reported() {
    let disk = three_entries();
    let mut records = records(&disk.file("raft").unwrap());
    let last = records.len() - 1;
    assert_eq!(records[last - 1].len(), records[last].len());
    records[last - 1] = records[last].clone();
    disk.set_file("raft", frames(&records));
    assert!(matches!(Node::open(1, vec![0, 2], disk), Err(Error::Corrupt(_))), "R7: entry 2 is silently gone");
}

/// Changed bytes seldom have a right checksum, so tests that change bytes hardly ever get this far (S9).
/// Tried are every cut, every value of every single byte, and the largest number at every place.
// rule: R7 v1
#[test]
fn r7_a_changed_record_with_a_right_checksum_does_not_make_open_panic() {
    let disk = three_entries();
    for name in ["raft", "raft.synced"] {
        let whole = records(&disk.file(name).unwrap());
        let open_with = |i: usize, record: Vec<u8>| {
            let (changed, mut records) = (disk.fork(), whole.clone());
            records[i] = record;
            changed.set_file(name, frames(&records));
            let _ = Node::open(1, vec![0, 2], changed);
        };
        for (i, record) in whole.iter().enumerate() {
            for at in 0..record.len() {
                open_with(i, record[..at].to_vec());
                let mut largest = record.clone();
                largest.iter_mut().skip(at).take(8).for_each(|b| *b = 0xff);
                open_with(i, largest);
                for byte in 0..=255 {
                    let mut record = record.clone();
                    record[at] = byte;
                    open_with(i, record);
                }
            }
        }
    }
}
