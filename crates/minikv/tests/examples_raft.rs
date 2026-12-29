//! Example tests for replication. Rules R1 to R8, on hand-written message exchanges.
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

// rule: R8 v1
#[test]
fn r8_each_entry_goes_out_once_and_again_with_a_heartbeat() {
    let mut n = leader(0);
    n.send_new_only(true);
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

// rule: R8 v1
#[test]
fn r8_a_new_node_sends_all_that_is_not_confirmed() {
    let mut n = leader(0);
    assert_eq!([1, 2, 3].map(|_| to_1(&propose(&mut n))), [[(0, 1)], [(0, 2)], [(0, 3)]]);
    n.send_new_only(true);
    n.send_new_only(false);
    assert_eq!(to_1(&propose(&mut n)), [(0, 4)]);
    // All of it goes out with the next entry anyway, so an old no is no reason to send it now.
    answer(&mut n, true, 1);
    assert_eq!(to_1(&answer(&mut n, false, 0)), []);
}

// rule: R8 v1
#[test]
fn r8_it_may_be_switched_between_two_entries() {
    let mut n = leader(0);
    propose(&mut n);
    propose(&mut n);
    n.send_new_only(true);
    assert_eq!(to_1(&propose(&mut n)), [(2, 1)], "R8: entries 1 and 2 were sent before the switch");
    n.send_new_only(false);
    assert_eq!(to_1(&propose(&mut n)), [(0, 4)]);
    n.send_new_only(true);
    assert_eq!(to_1(&propose(&mut n)), [(4, 1)]);
}

// rule: R6 v1, R8 v1
#[test]
fn r8_a_yes_to_an_early_entry_does_not_send_the_later_ones_again() {
    let mut n = leader(0);
    n.send_new_only(true);
    (0..3).for_each(|_| drop(propose(&mut n)));
    let again = to_1(&answer(&mut n, true, 1));
    assert!(again.iter().all(|(_, entries)| *entries == 0), "R8: entries 2 and 3 may still be on their way: {again:?}");
    assert_eq!(n.commit_index(), 1);
    assert_eq!(to_1(&n.heartbeat().unwrap()), [(1, 2)]);
}

// rule: R6 v1, R8 v1
#[test]
fn r8_a_no_brings_what_is_missing_at_once() {
    let mut n = leader(0);
    n.send_new_only(true);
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
// rule: R8 v1
#[test]
fn r8_one_gap_is_filled_once() {
    let mut n = leader(0);
    n.send_new_only(true);
    (0..6).for_each(|_| drop(propose(&mut n)));
    let sent: Vec<_> = (0..5).flat_map(|_| to_1(&answer(&mut n, false, 0))).collect();
    assert_eq!(sent, [(0, 6)]);
    // The next gap is another one.
    answer(&mut n, true, 6);
    (0..2).for_each(|_| drop(propose(&mut n)));
    assert_eq!(to_1(&answer(&mut n, false, 0)), [(6, 2)]);
}

// rule: R8 v1
#[test]
fn r8_a_node_that_lacks_older_entries_gets_them() {
    let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
    let mut nodes = vec![leader(20), node(1, &disks[1]), node(2, &disks[2])];
    nodes[0].send_new_only(true);
    let first = propose(&mut nodes[0]);
    let second = propose(&mut nodes[0]);
    settle(&mut nodes, [second, first].concat());
    assert!(nodes.iter().all(|n| n.last_index() == 22), "{:?}", nodes.iter().map(Node::last_index).collect::<Vec<_>>());
    assert_eq!(nodes[0].commit_index(), 22);
}

/// More than one message holds was sent to a node that was down. It is back, nobody writes, and the
/// heartbeat can't carry all of it. The rest may not wait for one heartbeat after the other.
// rule: R8 v1, N3 v1
#[test]
fn r8_one_heartbeat_is_enough_for_a_node_that_is_far_behind() {
    for new_only in [false, true] {
        let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
        let mut nodes = vec![leader(0), node(1, &disks[1]), node(2, &disks[2])];
        nodes[0].send_new_only(new_only);
        (0..100).for_each(|i| drop(nodes[0].propose(vec![i; 10_000]).unwrap()));
        let mail = nodes[0].heartbeat().unwrap();
        settle(&mut nodes, mail);
        assert!(nodes.iter().all(|n| n.last_index() == 100), "{:?}", nodes.iter().map(Node::last_index).collect::<Vec<_>>());
    }
}

// rule: R8 v1
#[test]
fn r8_a_restart_goes_back_to_the_old_way() {
    let disk = SimDisk::new();
    let mut n = Node::open(0, vec![1], disk.clone()).unwrap();
    n.send_new_only(true);
    drop(n);
    let mut n = Node::open(0, vec![1], disk).unwrap();
    n.campaign().unwrap();
    n.step(msg(1, 0, Msg::Vote { term: n.term(), granted: true })).unwrap();
    assert_eq!([1, 2].map(|_| to_1(&propose(&mut n))), [[(0, 1)], [(0, 2)]]);
}
