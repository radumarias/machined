//! One seeded life of a cluster: elections, writes, lost, late and repeated messages,
//! cut links, power cuts in the middle of a step, and `send_new_only` switched at any moment.
//! The rules R1 to R4 and R8 are checked after every event, and the cluster must still work
//! once the trouble stops.

use crate::tla::Trace;
use crate::{Rng, SimDisk};
use minikv::raft::{Entry, Envelope, Msg, Node, NodeId, Role};
use minikv::store::Error;
use std::collections::BTreeMap;

macro_rules! ensure {
    ($cond:expr, $($why:tt)*) => { if !$cond { return Err(format!($($why)*)); } };
}

/// What a node has told others, and so may not forget.
#[derive(Default, Clone)]
struct Promises {
    term: u64,
    vote: Option<(u64, NodeId)>,
    /// (term, index) of the last acknowledged entry.
    acked: Option<(u64, u64)>,
}

struct Member {
    disk: SimDisk,
    node: Option<Node<SimDisk>>,
    promises: Promises,
    was_leader_in: u64,
    new_only: bool,
    /// The last entry sent to each node, in the term that comes first.
    sent: (u64, BTreeMap<NodeId, u64>),
}

pub struct Cluster {
    members: Vec<Member>,
    network: Vec<Envelope>,
    cut: Vec<(NodeId, NodeId)>,
    leaders: BTreeMap<u64, NodeId>,
    /// Every entry any node reported as committed, and the term of the node that first did.
    committed: Vec<(Entry, u64)>,
    next_value: u64,
    pub trace: Option<Trace>,
}

#[derive(Default, Debug)]
pub struct Stats {
    pub elections_won: usize,
    pub committed: usize,
    pub crashes: usize,
    pub events: usize,
}

impl Cluster {
    pub fn new(size: u8) -> Result<Self, String> {
        let mut c = Cluster {
            members: Vec::new(),
            network: Vec::new(),
            cut: Vec::new(),
            leaders: BTreeMap::new(),
            committed: Vec::new(),
            next_value: 0,
            trace: None,
        };
        for id in 0..size {
            let disk = SimDisk::new();
            let peers = (0..size).filter(|p| *p != id).collect();
            let node = Node::open(id, peers, disk.clone()).map_err(|e| format!("a new node does not open: {e:?}"))?;
            c.members.push(Member { disk, node: Some(node), promises: Promises::default(), was_leader_in: 0, new_only: false, sent: Default::default() });
        }
        Ok(c)
    }

    pub fn committed(&self) -> usize {
        self.committed.len()
    }

    fn peers(&self, id: NodeId) -> Vec<NodeId> {
        (0..self.members.len() as u8).filter(|p| *p != id).collect()
    }

    fn node(&self, id: NodeId) -> Option<&Node<SimDisk>> {
        self.members[id as usize].node.as_ref()
    }

    /// Runs one call on a node. If its disk failed, the node goes down.
    // rule: R7 v1
    fn act(
        &mut self,
        id: NodeId,
        event: &str,
        input: Option<&Envelope>,
        call: impl FnOnce(&mut Node<SimDisk>) -> Result<Vec<Envelope>, Error>,
    ) -> Result<(), String> {
        let Some(node) = self.members[id as usize].node.as_mut() else { return Ok(()) };
        match call(node) {
            Ok(out) => {
                if let Some(trace) = &mut self.trace {
                    trace.push(event, id, input, node, &out);
                }
                for env in &out {
                    ensure!(env.from == id, "node {id} sent a message as node {}", env.from);
                    ensure!((env.to as usize) < self.members.len() && env.to != id, "node {id} sent a message to node {}", env.to);
                    self.note_promise(id, env)?;
                    self.note_sent(id, env, event, input)?;
                }
                self.network.extend(out);
                self.check(id)
            }
            Err(Error::Io(_) | Error::Poisoned) => {
                // R7: a node whose disk failed may not go on as if nothing happened.
                let again = self.members[id as usize].node.as_mut().unwrap().campaign();
                let is_leader = self.node(id).unwrap().role() == Role::Leader;
                ensure!(matches!(again, Err(Error::Poisoned)) || is_leader, "R7: node {id} went on after a disk failure: {again:?}");
                self.members[id as usize].node = None;
                Ok(())
            }
            Err(e) => Err(format!("node {id}, {event}: unexpected {e:?}")),
        }
    }

    // rule: R4 v1
    fn note_promise(&mut self, id: NodeId, env: &Envelope) -> Result<(), String> {
        let p = &mut self.members[id as usize].promises;
        let term = match &env.msg {
            Msg::RequestVote { term, .. } | Msg::Vote { term, .. } | Msg::Append { term, .. } | Msg::AppendReply { term, .. } => *term,
        };
        ensure!(term >= p.term, "R4: node {id} sent term {term} after term {}", p.term);
        p.term = term;
        let vote = match env.msg {
            Msg::Vote { term, granted: true } => Some((term, env.to)),
            Msg::RequestVote { term, .. } => Some((term, id)),
            _ => None,
        };
        if let Some((term, to)) = vote {
            if let Some((t, before)) = p.vote {
                ensure!(t != term || before == to, "R4: node {id} voted for both {before} and {to} in term {term}");
            }
            p.vote = Some((term, to));
        }
        if let Msg::AppendReply { term, ok: true, match_index } = env.msg {
            p.acked = match p.acked {
                Some((t, i)) if t == term => Some((t, i.max(match_index))),
                _ => Some((term, match_index)),
            };
        }
        Ok(())
    }

    /// Every entry here is small, so what follows a refusal always carries all that is missing.
    // rule: R8 v1
    fn note_sent(&mut self, id: NodeId, env: &Envelope, event: &str, input: Option<&Envelope>) -> Result<(), String> {
        let Msg::Append { term, prev_index, entries, .. } = &env.msg else { return Ok(()) };
        let m = &mut self.members[id as usize];
        if m.sent.0 != *term {
            m.sent = (*term, BTreeMap::new());
        }
        let last = m.sent.1.entry(env.to).or_default();
        let again = !entries.is_empty() && prev_index < last;
        let refused = input.is_some_and(|i| i.from == env.to && matches!(i.msg, Msg::AppendReply { ok: false, .. }));
        ensure!(
            !again || !m.new_only || refused || event == "heartbeat",
            "R8: node {id} sent entry {} to node {} again, on {event}",
            prev_index + 1,
            env.to
        );
        *last = (*last).max(prev_index + entries.len() as u64);
        Ok(())
    }

    /// Switches a node that is up. The model knows nothing of it, so the trace doesn't either.
    pub fn send_new_only(&mut self, id: NodeId, on: bool) {
        let m = &mut self.members[id as usize];
        if let Some(node) = &mut m.node {
            node.send_new_only(on);
            m.new_only = on;
        }
    }

    pub fn campaign(&mut self, id: NodeId) -> Result<(), String> {
        self.act(id, "campaign", None, |n| n.campaign())
    }

    pub fn heartbeat(&mut self, id: NodeId) -> Result<(), String> {
        self.act(id, "heartbeat", None, |n| n.heartbeat())
    }

    pub fn propose(&mut self, id: NodeId) -> Result<(), String> {
        if self.node(id).is_none_or(|n| n.role() != Role::Leader) {
            return Ok(());
        }
        self.next_value += 1;
        let data = self.next_value.to_le_bytes().to_vec();
        self.act(id, "propose", None, |n| n.propose(data).map(|(_, out)| out))
    }

    /// Delivers message `i`. It stays in the network if `keep`, so that it can arrive again.
    pub fn deliver(&mut self, i: usize, keep: bool) -> Result<(), String> {
        let env = if keep { self.network[i].clone() } else { self.network.swap_remove(i) };
        if self.cut.contains(&(env.from, env.to)) || self.cut.contains(&(env.to, env.from)) {
            return Ok(());
        }
        self.act(env.to, "recv", Some(&env.clone()), |n| n.step(env))
    }

    /// Stops a node, most often by cutting its power, and starts it again.
    // rule: R4 v1
    pub fn restart(&mut self, id: NodeId, rng: Option<&mut Rng>) -> Result<(), String> {
        let peers = self.peers(id);
        let m = &mut self.members[id as usize];
        m.node = None;
        match rng {
            Some(rng) => {
                // Sometimes only the process restarts. The files then still hold what a failed
                // sync left in memory, and nobody can see that it isn't safe (decision 5).
                if !m.disk.is_off() && rng.percent(30) {
                    m.disk.clear_fault()
                } else {
                    m.disk.crash(rng)
                }
            }
            None => m.disk.crash_losing_all(),
        }
        let node = Node::open(id, peers, m.disk.clone()).map_err(|e| format!("node {id} does not restart: {e:?}"))?;
        let p = &m.promises;
        ensure!(node.commit_index() == 0 && node.role() == Role::Follower, "R4: node {id} restarted as {:?}", node.role());
        ensure!(node.term() >= p.term, "R4: node {id} forgot term {}, it is at {}", p.term, node.term());
        if let Some((term, to)) = p.vote {
            ensure!(node.term() > term || node.voted_for() == Some(to), "R4: node {id} forgot its vote for {to} in term {term}");
        }
        if let Some((term, index)) = p.acked {
            ensure!(node.term() > term || node.last_index() >= index, "R4: node {id} forgot entry {index}, which it acknowledged");
        }
        if let Some(trace) = &mut self.trace {
            trace.push("crash", id, None, &node, &[]);
        }
        m.node = Some(node);
        m.new_only = false;
        self.check(id)
    }

    // rule: R1 v1, R2 v1, R3 v1
    fn check(&mut self, id: NodeId) -> Result<(), String> {
        let node = self.members[id as usize].node.as_ref().unwrap();
        let term = node.term();
        // R3: what was committed stays.
        ensure!(node.commit_index() <= node.last_index(), "node {id} committed {} of {} entries", node.commit_index(), node.last_index());
        for i in 1..=node.commit_index() {
            let entry = node.entry(i).ok_or_else(|| format!("node {id} has no entry {i}"))?;
            match self.committed.get(i as usize - 1) {
                Some((known, _)) => ensure!(known == entry, "R3: committed entry {i} was {known:?}, node {id} has {entry:?}"),
                None => self.committed.push((entry.clone(), term)),
            }
        }
        // R1, and the other half of R3: a new leader has everything committed before its term.
        let won = node.role() == Role::Leader && self.members[id as usize].was_leader_in != term;
        if won {
            if let Some(other) = self.leaders.insert(term, id) {
                ensure!(other == id, "R1: nodes {other} and {id} both lead term {term}");
            }
            for (i, (entry, since)) in self.committed.iter().enumerate() {
                ensure!(*since >= term || node.entry(i as u64 + 1) == Some(entry), "R3: node {id} leads term {term} without committed entry {}", i + 1);
            }
        }
        // R2: logs that agree at one index agree on everything before it.
        for other in self.members.iter().filter_map(|m| m.node.as_ref()) {
            let mut same = false;
            for i in (1..=node.last_index().min(other.last_index())).rev() {
                let (a, b) = (node.entry(i).unwrap(), other.entry(i).unwrap());
                same |= a.term == b.term;
                ensure!(!same || a == b, "R2: node {id} and another differ at index {i} below a match");
            }
        }
        if won {
            self.members[id as usize].was_leader_in = term;
        }
        Ok(())
    }

    /// The trouble stops: one more write must reach every node.
    pub fn heal_and_commit(&mut self) -> Result<(), String> {
        self.cut.clear();
        self.network.clear();
        for id in 0..self.members.len() as u8 {
            self.members[id as usize].disk.clear_fault();
            if self.node(id).is_none() {
                self.restart(id, None)?;
            }
        }
        for round in 0..20 {
            let id = (round % self.members.len()) as u8;
            self.campaign(id)?;
            self.deliver_all()?;
            // A node that still leads an old term ignores `campaign`. Its next heartbeat
            // tells it that the others moved on (decision 2).
            self.heartbeat(id)?;
            self.deliver_all()?;
            if self.node(id).unwrap().role() != Role::Leader {
                continue;
            }
            self.propose(id)?;
            let target = self.node(id).unwrap().last_index();
            for _ in 0..target + 3 {
                self.deliver_all()?;
                self.heartbeat(id)?;
            }
            self.deliver_all()?;
            let behind = self.members.iter().any(|m| m.node.as_ref().unwrap().commit_index() < target);
            ensure!(!behind, "stuck: a healthy cluster did not commit entry {target} on every node");
            return Ok(());
        }
        Err("stuck: a healthy cluster elects no leader".into())
    }

    fn deliver_all(&mut self) -> Result<(), String> {
        for _ in 0..10_000 {
            if self.network.is_empty() {
                return Ok(());
            }
            self.deliver(0, false)?;
        }
        Err("stuck: the messages never stop".into())
    }
}

/// `clean` leaves out disk faults in the middle of a step, as the TLA+ model does.
pub fn run(seed: u64, steps: usize, clean: bool, trace: bool) -> Result<(Stats, Option<Trace>), String> {
    let mut rng = Rng::new(seed ^ 0x5EED_C105);
    let size = if clean || rng.percent(80) { 3 } else { 5 };
    let mut c = Cluster::new(size)?;
    c.trace = trace.then(Trace::default);
    let mut stats = Stats::default();
    let any = |rng: &mut Rng| rng.below(size as usize) as u8;
    // Of its own, so that a seed draws the same trouble as before there was a switch.
    let mut switches = Rng::new(seed ^ 0xF1A6_0008);
    for step in 0..steps {
        if switches.percent(10) {
            c.send_new_only(any(&mut switches), switches.percent(60));
        }
        let result = match rng.below(100) {
            0..=59 if !c.network.is_empty() => {
                // Mostly in order, sometimes late, sometimes twice, sometimes never.
                let n = c.network.len();
                let i = if rng.percent(70) { rng.below(n.min(3)) } else { rng.below(n) };
                match rng.below(100) {
                    0..=7 => {
                        c.network.remove(i);
                        Ok(())
                    }
                    8..=17 => c.deliver(i, true),
                    _ => c.deliver(i, false),
                }
            }
            0..=67 => c.campaign(any(&mut rng)),
            68..=81 => (0..size).try_for_each(|id| if rng.percent(60) { c.propose(id) } else { Ok(()) }),
            82..=89 => (0..size).try_for_each(|id| c.heartbeat(id)),
            90..=92 => {
                c.cut = if c.cut.is_empty() { vec![(any(&mut rng), any(&mut rng)), (any(&mut rng), any(&mut rng))] } else { vec![] };
                Ok(())
            }
            93..=95 if !clean => {
                let disk = &c.members[any(&mut rng) as usize].disk;
                if rng.percent(70) {
                    disk.power_off_after(rng.below(5) as u64)
                } else {
                    disk.error_after(rng.below(5) as u64)
                }
                Ok(())
            }
            _ => {
                stats.crashes += 1;
                let id = any(&mut rng);
                c.restart(id, (!clean).then_some(&mut rng))
            }
        };
        result.map_err(|why| format!("seed {seed}, step {step}: {why}"))?;
        c.network.truncate(60);
        stats.events += 1;
    }
    let trace = c.trace.take();
    c.heal_and_commit().map_err(|why| format!("seed {seed}, after healing: {why}"))?;
    stats.elections_won = c.leaders.len();
    stats.committed = c.committed();
    Ok((stats, trace))
}
