//! Property test for rule R8: a leader and two other nodes, entries of any size, a network that
//! loses, repeats and reorders, and `send_new_only` switched at any moment. The simulated clusters
//! in `testkit` have elections and crashes too, but only entries so small that all fit in one message.
use minikv::raft::{Envelope, Msg, Node, Role};
use proptest::collection::vec;
use proptest::prelude::*;
use testkit::SimDisk;

#[derive(Debug, Clone)]
enum Step {
    Propose(usize),
    Heartbeat,
    Switch(bool),
    /// Which message, whether it stays to arrive again.
    Deliver(usize, bool),
    Lose(usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => prop_oneof![4 => 0..50usize, 1 => 10_000..70_000usize].prop_map(Step::Propose),
        1 => Just(Step::Heartbeat),
        1 => any::<bool>().prop_map(Step::Switch),
        10 => (prop_oneof![3 => Just(0), 1 => any::<usize>()], prop::bool::weighted(0.1)).prop_map(|(i, keep)| Step::Deliver(i, keep)),
        2 => any::<usize>().prop_map(Step::Lose),
    ]
}

/// Three nodes. Node 0 leads.
struct Cluster {
    nodes: Vec<Node<SimDisk>>,
    mail: Vec<Envelope>,
    new_only: bool,
    /// The last entry that node 0 sent to each node.
    sent: [u64; 3],
}

impl Cluster {
    fn new() -> Self {
        let open = |id: u8| Node::open(id, (0..3).filter(|p| *p != id).collect(), SimDisk::new()).unwrap();
        let mut c = Cluster { nodes: (0..3).map(open).collect(), mail: vec![], new_only: false, sent: [0; 3] };
        c.mail = c.nodes[0].campaign().unwrap();
        while !c.mail.is_empty() {
            c.deliver(0, false).unwrap();
        }
        assert_eq!(c.nodes[0].role(), Role::Leader);
        c
    }

    /// R8 for what node 0 sent. `refused_by`: the node whose answer said that something is missing.
    fn send(&mut self, out: Vec<Envelope>, heartbeat: bool, refused_by: Option<u8>) -> Result<(), TestCaseError> {
        for env in &out {
            let Msg::Append { prev_index, entries, .. } = &env.msg else { continue };
            let (sent, end) = (&mut self.sent[env.to as usize], prev_index + entries.len() as u64);
            if refused_by == Some(env.to) {
                *sent = end;
                continue;
            }
            let again = !entries.is_empty() && prev_index < sent;
            prop_assert!(!again || heartbeat || !self.new_only, "R8: {} was sent up to {sent} and gets {} on again", env.to, prev_index + 1);
            *sent = end.max(*sent);
        }
        self.mail.extend(out);
        Ok(())
    }

    fn propose(&mut self, size: usize) -> Result<(), TestCaseError> {
        let (_, out) = self.nodes[0].propose(vec![7; size]).unwrap();
        self.send(out, false, None)
    }

    fn heartbeat(&mut self) -> Result<(), TestCaseError> {
        let out = self.nodes[0].heartbeat().unwrap();
        self.send(out, true, None)
    }

    fn deliver(&mut self, i: usize, keep: bool) -> Result<(), TestCaseError> {
        let env = if keep { self.mail[i].clone() } else { self.mail.remove(i) };
        let refused_by = matches!(env.msg, Msg::AppendReply { ok: false, .. }).then_some(env.from);
        if let Msg::AppendReply { ok: true, match_index, .. } = env.msg {
            // What it has confirmed is not missing, whatever it refused before.
            let sent = &mut self.sent[env.from as usize];
            *sent = match_index.max(*sent);
        }
        let to = env.to;
        let out = self.nodes[to as usize].step(env).unwrap();
        if to == 0 {
            return self.send(out, false, refused_by);
        }
        self.mail.extend(out);
        Ok(())
    }

    fn act(&mut self, step: Step) -> Result<(), TestCaseError> {
        let len = self.mail.len();
        match step {
            Step::Propose(size) => self.propose(size),
            Step::Heartbeat => self.heartbeat(),
            Step::Switch(on) => {
                self.new_only = on;
                self.nodes[0].send_new_only(on);
                Ok(())
            }
            Step::Deliver(i, keep) if len > 0 => self.deliver(i % len, keep),
            Step::Lose(i) if len > 0 => {
                self.mail.remove(i % len);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    // rule: R2 v1, R6 v1, R8 v1
    #[test]
    fn r8_nothing_is_sent_again_without_a_reason_and_nothing_stays_missing(steps in vec(step(), 1..120)) {
        let mut c = Cluster::new();
        for step in steps {
            c.act(step)?;
        }
        // The network works again. What was lost comes with one heartbeat and the answers to it.
        c.heartbeat()?;
        for _ in 0..5_000 {
            if !c.mail.is_empty() {
                c.deliver(0, false)?;
            }
        }
        prop_assert!(c.mail.is_empty(), "the messages never stop");
        let logs = c.nodes.iter().map(|n| (1..=n.last_index()).map(|i| n.entry(i).unwrap().clone()).collect::<Vec<_>>());
        let logs: Vec<_> = logs.collect();
        prop_assert!(logs[1] == logs[0] && logs[2] == logs[0], "{:?}", logs.iter().map(Vec::len).collect::<Vec<_>>());
        prop_assert_eq!(c.nodes[0].commit_index(), logs[0].len() as u64);
    }
}
