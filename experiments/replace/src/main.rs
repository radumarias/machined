//! Simulated clusters in which each node runs the older or the newer version: rule N7.
//!
//!     replace <lives>
//!
//! Messages get lost, repeated and reordered, and nodes crash. Every other restart brings the other
//! version, on the same files. On the older nodes `new-send` is switched at any moment. After each
//! step: one leader in a term, and what one node reported as committed is the same on every node.
//! In the end the trouble stops, and one more write must reach all.

use minikv::raft::{Entry, Envelope, Node, Role};
use minikv::raft as newer;
use minikv_prev::raft as older;
use std::collections::BTreeMap;
use std::io;
use testkit::{Rng, SimDisk};

/// The same disk for the older version, which has a `Disk` trait of its own.
struct OldDisk(SimDisk);

impl minikv_prev::disk::Disk for OldDisk {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> { minikv::disk::Disk::read(&self.0, name) }
    fn append(&mut self, name: &str, data: &[u8]) -> io::Result<()> { minikv::disk::Disk::append(&mut self.0, name, data) }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> { minikv::disk::Disk::truncate(&mut self.0, name, len) }
    fn sync(&mut self, name: &str) -> io::Result<()> { minikv::disk::Disk::sync(&mut self.0, name) }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> { minikv::disk::Disk::rename(&mut self.0, from, to) }
    fn remove(&mut self, name: &str) -> io::Result<()> { minikv::disk::Disk::remove(&mut self.0, name) }
    fn sync_dir(&mut self) -> io::Result<()> { minikv::disk::Disk::sync_dir(&mut self.0) }
}

/// The same message, as the other version has it.
macro_rules! convert {
    ($name:ident, $from:ident, $to:ident) => {
        fn $name(env: $from::Envelope) -> $to::Envelope {
            use $from::Msg as A;
            use $to::Msg as B;
            let msg = match env.msg {
                A::RequestVote { term, last_index, last_term } => B::RequestVote { term, last_index, last_term },
                A::Vote { term, granted } => B::Vote { term, granted },
                A::Append { term, prev_index, prev_term, entries, commit } => {
                    let entries = entries.into_iter().map(|e| $to::Entry { term: e.term, data: e.data }).collect();
                    B::Append { term, prev_index, prev_term, entries, commit }
                }
                A::AppendReply { term, ok, match_index } => B::AppendReply { term, ok, match_index },
            };
            $to::Envelope { from: env.from, to: env.to, msg }
        }
    };
}
convert!(to_new, older, newer);
convert!(to_old, newer, older);

enum Member {
    Old(older::Node<OldDisk>),
    New(Node<SimDisk>),
}

enum Call {
    Campaign,
    Heartbeat,
    Propose(Vec<u8>),
    Step(Envelope),
}

impl Member {
    fn open(id: u8, disk: &SimDisk, old: bool) -> Result<Self, String> {
        let peers = (0..3).filter(|p| *p != id).collect();
        if old {
            older::Node::open(id, peers, OldDisk(disk.clone())).map(Member::Old).map_err(|e| format!("the older version doesn't open: {e:?}"))
        } else {
            Node::open(id, peers, disk.clone()).map(Member::New).map_err(|e| format!("the newer version doesn't open: {e:?}"))
        }
    }
    fn act(&mut self, call: Call) -> Result<Vec<Envelope>, String> {
        let out = match self {
            Member::New(n) => match call {
                Call::Campaign => n.campaign(),
                Call::Heartbeat => n.heartbeat(),
                Call::Propose(data) => n.propose(data).map(|(_, out)| out),
                Call::Step(env) => n.step(env),
            }
            .map_err(|e| format!("{e:?}")),
            Member::Old(n) => match call {
                Call::Campaign => n.campaign(),
                Call::Heartbeat => n.heartbeat(),
                Call::Propose(data) => n.propose(data).map(|(_, out)| out),
                Call::Step(env) => n.step(to_old(env)),
            }
            .map(|out| out.into_iter().map(to_new).collect())
            .map_err(|e| format!("{e:?}")),
        };
        out.map_err(|e| format!("unexpected {e}"))
    }
    fn is_old(&self) -> bool {
        matches!(self, Member::Old(_))
    }
    fn leads(&self) -> bool {
        match self {
            Member::Old(n) => n.role() == older::Role::Leader,
            Member::New(n) => n.role() == Role::Leader,
        }
    }
    /// The term, and how far it has committed.
    fn at(&self) -> (u64, u64) {
        match self {
            Member::Old(n) => (n.term(), n.commit_index()),
            Member::New(n) => (n.term(), n.commit_index()),
        }
    }
    fn last(&self) -> u64 {
        match self {
            Member::Old(n) => n.last_index(),
            Member::New(n) => n.last_index(),
        }
    }
    fn entry(&self, index: u64) -> Option<Entry> {
        match self {
            Member::Old(n) => n.entry(index).map(|e| Entry { term: e.term, data: e.data.clone() }),
            Member::New(n) => n.entry(index).cloned(),
        }
    }
}

#[derive(Default)]
struct Seen {
    replaced: u64,
    committed: u64,
    old_to_new: u64,
    new_to_old: u64,
    old_led: u64,
    new_led: u64,
}

struct Cluster {
    disks: Vec<SimDisk>,
    members: Vec<Member>,
    mail: Vec<Envelope>,
    leaders: BTreeMap<u64, u8>,
    committed: Vec<Entry>,
    seen: Seen,
}

impl Cluster {
    fn act(&mut self, id: u8, call: Call) -> Result<(), String> {
        let out = self.members[id as usize].act(call).map_err(|e| format!("node {id}: {e}"))?;
        self.mail.extend(out);
        self.check(id)
    }

    fn propose(&mut self, id: u8, rng: &mut Rng) -> Result<(), String> {
        if !self.members[id as usize].leads() {
            return Ok(());
        }
        // Now and then so large that not everything fits in one message.
        let size = if rng.percent(5) { 30_000 } else { rng.below(20) };
        self.act(id, Call::Propose(rng.bytes(size)))
    }

    fn deliver(&mut self, i: usize, keep: bool) -> Result<(), String> {
        let env = if keep { self.mail[i].clone() } else { self.mail.remove(i) };
        match (self.members[env.from as usize].is_old(), self.members[env.to as usize].is_old()) {
            (true, false) => self.seen.old_to_new += 1,
            (false, true) => self.seen.new_to_old += 1,
            _ => {}
        }
        self.act(env.to, Call::Step(env))
    }

    fn check(&mut self, id: u8) -> Result<(), String> {
        let m = &self.members[id as usize];
        let (term, commit) = m.at();
        if m.leads() && !self.leaders.contains_key(&term) {
            *if m.is_old() { &mut self.seen.old_led } else { &mut self.seen.new_led } += 1;
        }
        if m.leads() && *self.leaders.entry(term).or_insert(id) != id {
            return Err(format!("R1: two nodes lead term {term}"));
        }
        for i in 1..=commit {
            let entry = m.entry(i).ok_or(format!("node {id} has no entry {i}, and it is committed"))?;
            match self.committed.get(i as usize - 1) {
                Some(known) if *known != entry => return Err(format!("R3: node {id} has another entry {i} than the one that was committed")),
                Some(_) => {}
                None => self.committed.push(entry),
            }
        }
        Ok(())
    }

    fn restart(&mut self, id: u8, rng: &mut Rng) -> Result<(), String> {
        let old = self.members[id as usize].is_old();
        let next = if rng.percent(50) { !old } else { old };
        self.seen.replaced += u64::from(next != old);
        self.disks[id as usize].crash(rng);
        self.members[id as usize] = Member::open(id, &self.disks[id as usize], next)?;
        self.check(id)
    }

    fn deliver_all(&mut self) -> Result<(), String> {
        for _ in 0..10_000 {
            if self.mail.is_empty() {
                return Ok(());
            }
            self.deliver(0, false)?;
        }
        Err("the messages never stop".into())
    }

    /// The trouble stops: one more write reaches every node.
    fn heal(&mut self, rng: &mut Rng) -> Result<(), String> {
        self.mail.clear();
        for round in 0..20 {
            let id = round % 3;
            self.act(id, Call::Campaign)?;
            self.deliver_all()?;
            // A node that still leads an older term learns from the answers that the others moved on.
            self.act(id, Call::Heartbeat)?;
            self.deliver_all()?;
            if !self.members[id as usize].leads() {
                continue;
            }
            self.propose(id, rng)?;
            let target = self.members[id as usize].last();
            for _ in 0..3 {
                self.deliver_all()?;
                self.act(id, Call::Heartbeat)?;
            }
            self.deliver_all()?;
            let behind = self.members.iter().any(|m| m.at().1 < target);
            return if behind { Err(format!("a healthy cluster didn't commit entry {target} on every node")) } else { Ok(()) };
        }
        Err("a healthy cluster elects no leader".into())
    }
}

fn life(seed: u64) -> Result<Seen, String> {
    let mut rng = Rng::new(seed ^ 0x0A11_0007);
    let disks: Vec<_> = (0..3).map(|_| SimDisk::new()).collect();
    // From old to new, from new to old, and begun in the middle.
    let members = (0..3).map(|id| Member::open(id, &disks[id as usize], match seed % 3 { 0 => true, 1 => false, _ => id == 0 })).collect::<Result<_, _>>()?;
    let mut c = Cluster { disks, members, mail: vec![], leaders: BTreeMap::new(), committed: vec![], seen: Seen::default() };
    for step in 0..400 {
        let id = rng.below(3) as u8;
        let result = match rng.below(100) {
            0..=59 if !c.mail.is_empty() => {
                let n = c.mail.len();
                let i = if rng.percent(70) { rng.below(n.min(3)) } else { rng.below(n) };
                match rng.below(100) {
                    0..=7 => Ok(drop(c.mail.remove(i))),
                    more => c.deliver(i, more <= 17),
                }
            }
            0..=62 => c.act(id, Call::Campaign),
            63..=79 => (0..3).try_for_each(|id| c.propose(id, &mut rng)),
            80..=89 => c.act(id, Call::Heartbeat),
            90..=95 => {
                if let Member::Old(n) = &mut c.members[id as usize] {
                    n.send_new_only(rng.percent(50));
                }
                Ok(())
            }
            _ => c.restart(id, &mut rng),
        };
        result.map_err(|e| format!("step {step}: {e}"))?;
        c.mail.truncate(60);
    }
    c.heal(&mut rng).map_err(|e| format!("in the end: {e}"))?;
    c.seen.committed = c.committed.len() as u64;
    Ok(c.seen)
}

fn main() {
    let lives: u64 = std::env::args().nth(1).map_or(20_000, |s| s.parse().expect("a number"));
    let mut all = Seen::default();
    for seed in 0..lives {
        match life(seed) {
            Ok(s) => {
                all.replaced += s.replaced;
                all.committed += s.committed;
                all.old_to_new += s.old_to_new;
                all.new_to_old += s.new_to_old;
                all.old_led += s.old_led;
                all.new_led += s.new_led;
            }
            Err(why) => {
                println!("FAILED with seed {seed}: {why}");
                std::process::exit(1);
            }
        }
    }
    println!(
        r#"{{"lives":{lives},"failed":0,"replaced":{},"committed":{},"messages_old_to_new":{},"messages_new_to_old":{},"elections_won_by_old":{},"elections_won_by_new":{}}}"#,
        all.replaced, all.committed, all.old_to_new, all.new_to_old, all.old_led, all.new_led
    );
}
