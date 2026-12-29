//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person checks these tests against the criteria. No person did.
//!
//! Hidden tests for change 7, flags. An agent wrote them from the contract and from
//! `human/changes/0007-flags.md`, before the code existed and without seeing any of it.
//! "Criterion 3" in a comment is number 3 on that page. "Added" means that no criterion asks for
//! this case, but the contract implies it.

use minikv::flags::{Flag, Flags, Unknown};
use minikv::raft::{Entry, Envelope, Msg, Node, Role};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{sleep, JoinHandle};
use std::time::{Duration, Instant};
use testkit::{Rng, SimDisk};

// ---------- The switches alone ----------

// Added: the calls behind the lines.
// rule: F1 v1, F5 v1
#[test]
fn f1_new_switches_are_all_off() {
    let mut flags = Flags::new();
    assert_eq!(flags.list(), [("new-send", false)]);
    assert!(!flags.is_on(Flag::NewSend));
    flags.switch("new-send", true).unwrap();
    assert_eq!(flags.list(), [("new-send", true)], "F5");
    assert!(flags.is_on(Flag::NewSend));
}

// Added: nothing is shared behind the back of two nodes in one process, and the second time is fine too.
// rule: F2 v1
#[test]
fn f2_switches_of_two_nodes_are_independent() {
    let (mut a, mut b) = (Flags::new(), Flags::new());
    for _ in 0..2 {
        a.switch("new-send", true).unwrap();
        assert_eq!((a.is_on(Flag::NewSend), b.is_on(Flag::NewSend)), (true, false));
    }
    b.switch("new-send", true).unwrap();
    for _ in 0..2 {
        a.switch("new-send", false).unwrap();
        assert_eq!((a.is_on(Flag::NewSend), b.is_on(Flag::NewSend)), (false, true));
    }
    assert!(!Flags::new().is_on(Flag::NewSend));
}

// Added: almost the right name is still a wrong name.
// rule: F7 v1
#[test]
fn f7_an_unknown_name_changes_no_switch() {
    let mut flags = Flags::new();
    for on in [true, false] {
        flags.switch("new-send", on).unwrap();
        for name in ["new-sned", "", "new-sen", "new-sendx", "NEW-SEND", "NewSend", "new_send", "new"] {
            for to in [true, false] {
                assert!(matches!(flags.switch(name, to), Err(Unknown { .. })), "{name:?} is no flag");
                assert_eq!(flags.list(), [("new-send", on)], "after {name:?}");
            }
        }
    }
}

// ---------- Replication without a network ----------

type Sim = Node<SimDisk>;

fn open(id: u8, disk: SimDisk) -> Sim {
    Node::open(id, (0..3).filter(|p| *p != id).collect(), disk).unwrap()
}

/// Node 0 becomes the leader with the vote of node 1. Everything else it sends gets lost.
fn elect(n: &mut Sim) {
    n.campaign().unwrap();
    let term = n.term();
    n.step(Envelope { from: 1, to: 0, msg: Msg::Vote { term, granted: true } }).unwrap();
    assert_eq!(n.role(), Role::Leader);
}

/// The entries that travel to node `to`, by index. One list for each `Append`, and each must name
/// the entry before its first one.
fn carried(mail: &[Envelope], to: u8) -> Vec<Vec<u64>> {
    let mut all = Vec::new();
    for env in mail.iter().filter(|e| e.to == to) {
        if let Msg::Append { prev_index, entries, .. } = &env.msg {
            let indexes: Vec<u64> = (prev_index + 1..).take(entries.len()).collect();
            for (index, entry) in indexes.iter().zip(entries) {
                assert_eq!(entry.data, [*index as u8], "the entry at {index} is another one");
            }
            all.push(indexes);
        }
    }
    all
}

/// Proposes entry number `index`. Its data is that number.
fn propose(n: &mut Sim, index: u8) -> Vec<Envelope> {
    let (at, mail) = n.propose(vec![index]).unwrap();
    assert_eq!(at, index as u64);
    mail
}

fn confirm(n: &mut Sim, from: u8, match_index: u64) -> Vec<Envelope> {
    let term = n.term();
    n.step(Envelope { from, to: 0, msg: Msg::AppendReply { term, ok: true, match_index } }).unwrap()
}

fn assert_carried(mail: &[Envelope], want: &[u64], when: &str) {
    for to in [1, 2] {
        assert_eq!(carried(mail, to), [want], "{when}, to node {to}");
    }
}

// Criterion 9.
// rule: R8 v1
#[test]
fn r8_three_proposals_in_a_row_send_each_entry_once() {
    let mut n = open(0, SimDisk::new());
    elect(&mut n);
    n.send_new_only(true);
    for i in 1..=3 {
        assert_carried(&propose(&mut n, i), &[i as u64], "new way");
    }
    assert_carried(&n.heartbeat().unwrap(), &[1, 2, 3], "the heartbeat");

    let mut n = open(0, SimDisk::new());
    elect(&mut n);
    n.send_new_only(false);
    assert_carried(&propose(&mut n, 1), &[1], "old way");
    assert_carried(&propose(&mut n, 2), &[1, 2], "old way");
    assert_carried(&propose(&mut n, 3), &[1, 2, 3], "old way");
}

// Added: "and in a new node". Also one that is opened again from the files of a node that had it on.
// rule: R8 v1, F1 v1
#[test]
fn r8_a_new_node_sends_the_old_way() {
    let mut before = open(0, SimDisk::new());
    before.send_new_only(true);
    for mut n in [open(0, SimDisk::new()), open(0, before.into_disk())] {
        elect(&mut n);
        assert_carried(&propose(&mut n, 1), &[1], "nobody switched");
        assert_carried(&propose(&mut n, 2), &[1, 2], "nobody switched");
        assert_carried(&propose(&mut n, 3), &[1, 2, 3], "nobody switched");
        n.send_new_only(true);
        assert_carried(&propose(&mut n, 4), &[4], "switched now");
    }
}

// Added: it may be switched before the node leads, between two proposals, and back again.
// rule: F3 v1, R8 v1
#[test]
fn f3_a_switch_counts_from_the_next_proposal() {
    let mut n = open(0, SimDisk::new());
    n.send_new_only(true);
    elect(&mut n);
    assert_carried(&propose(&mut n, 1), &[1], "on since before the election");
    assert_carried(&propose(&mut n, 2), &[2], "on");
    n.send_new_only(false);
    assert_carried(&propose(&mut n, 3), &[1, 2, 3], "off again");
    n.send_new_only(true);
    assert_carried(&propose(&mut n, 4), &[4], "on again");
    assert_carried(&n.heartbeat().unwrap(), &[1, 2, 3, 4], "the heartbeat");
    assert_carried(&propose(&mut n, 5), &[5], "after a heartbeat");
}

// Added: an answer that says "these fit" doesn't show that anything is missing.
// rule: R8 v1
#[test]
fn r8_a_good_answer_brings_no_entry_a_second_time() {
    let mut n = open(0, SimDisk::new());
    elect(&mut n);
    n.send_new_only(true);
    (1..=3).for_each(|i| drop(propose(&mut n, i)));
    for index in 1..=3 {
        let mail = confirm(&mut n, 1, index);
        for to in [1, 2] {
            assert_eq!(carried(&mail, to).concat(), [0u64; 0], "node 1 has {index}, and node {to} gets entries again");
        }
    }
    assert_eq!(n.commit_index(), 3);
    assert_carried(&propose(&mut n, 4), &[4], "node 1 answered, node 2 didn't");
    let mail = n.heartbeat().unwrap();
    assert_eq!((carried(&mail, 1), carried(&mail, 2)), (vec![vec![4]], vec![vec![1, 2, 3, 4]]), "what each hasn't confirmed");
}

/// Delivers all mail in order, and all mail that comes from it. What `lost` picks doesn't arrive.
fn deliver(nodes: &mut [Sim], mail: Vec<Envelope>, mut lost: impl FnMut(&Envelope) -> bool) {
    let mut mail = std::collections::VecDeque::from(mail);
    while let Some(env) = mail.pop_front() {
        if !lost(&env) {
            mail.extend(nodes[env.to as usize].step(env).unwrap());
        }
    }
}

// Added: the entry in the middle gets lost, and nobody sends it by itself again.
// rule: R8 v1, R3 v1
#[test]
fn r8_a_lost_entry_is_made_up_for() {
    for lost in 1..=3 {
        let mut nodes: Vec<Sim> = (0..3).map(|id| open(id, SimDisk::new())).collect();
        nodes[0].send_new_only(true);
        let mail = nodes[0].campaign().unwrap();
        deliver(&mut nodes, mail, |_| false);
        for i in 1..=3 {
            let mail = propose(&mut nodes[0], i);
            assert_carried(&mail, &[i as u64], "new way");
            deliver(&mut nodes, mail, |_| i == lost);
        }
        for _ in 0..10 {
            let mail = nodes[0].heartbeat().unwrap();
            deliver(&mut nodes, mail, |_| false);
        }
        for (id, n) in nodes.iter().enumerate() {
            assert_eq!((n.last_index(), n.commit_index()), (3, 3), "entry {lost} was lost, node {id}");
            assert!((1..=3).all(|i| n.entry(i).unwrap().data == [i as u8]), "entry {lost} was lost, node {id}");
        }
    }
}

/// What any node ever reported as committed.
struct Agreed {
    entries: Vec<Entry>,
    seen: [u64; 3],
}

impl Agreed {
    fn check(&mut self, nodes: &[Sim], seed: u64) {
        for (id, n) in nodes.iter().enumerate() {
            for index in self.seen[id] + 1..=n.commit_index() {
                let entry = n.entry(index).unwrap_or_else(|| panic!("seed {seed}: node {id} committed {index} and doesn't have it"));
                match self.entries.get(index as usize - 1) {
                    Some(known) => assert_eq!(known, entry, "seed {seed}: node {id} committed something else at {index}"),
                    None => self.entries.push(entry.clone()),
                }
            }
            self.seen[id] = n.commit_index();
        }
    }
}

// Added: three nodes, each switched at random moments, on a bad network, with crashes. R1 to R7 hold either way.
// rule: R8 v1, R3 v1, R2 v1, F6 v1
#[test]
fn r8_switching_at_any_moment_keeps_what_was_agreed() {
    let mut agreed_in_all = 0;
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
        let mut nodes: Vec<Sim> = (0..3).map(|id| open(id, disks[id as usize].clone())).collect();
        let mut agreed = Agreed { entries: Vec::new(), seen: [0; 3] };
        let mut mail: Vec<Envelope> = Vec::new();
        for step in 0..500u32 {
            let id = rng.below(3);
            match rng.below(100) {
                0..=1 => mail.extend(nodes[id].campaign().unwrap()),
                2..=9 => mail.extend(nodes[id].heartbeat().unwrap()),
                10..=29 if nodes[id].role() == Role::Leader => mail.extend(nodes[id].propose(step.to_le_bytes().to_vec()).unwrap().1),
                30..=39 => nodes[id].send_new_only(rng.percent(50)),
                40 => {
                    disks[id].crash(&mut rng);
                    nodes[id] = open(id as u8, disks[id].clone());
                    agreed.seen[id] = 0;
                }
                _ if !mail.is_empty() => {
                    // Any message, so they overtake each other. Some get lost, some arrive twice.
                    let at = rng.below(mail.len());
                    let env = if rng.percent(10) { mail[at].clone() } else { mail.remove(at) };
                    if !rng.percent(10) {
                        mail.extend(nodes[env.to as usize].step(env).unwrap());
                    }
                }
                _ => {}
            }
            agreed.check(&nodes, seed);
        }
        // The network is fine again. The switches stay as they are.
        let last = |nodes: &[Sim]| nodes.iter().map(|n| n.term()).max().unwrap();
        for round in 0.. {
            assert!(round < 50, "seed {seed}: nobody could lead");
            for id in 0..3 {
                let mail = nodes[id].heartbeat().unwrap();
                deliver(&mut nodes, mail, |_| false);
            }
            if nodes.iter().any(|n| n.role() == Role::Leader && n.term() == last(&nodes)) {
                break;
            }
            let mail = nodes[round % 3].campaign().unwrap();
            deliver(&mut nodes, mail, |_| false);
        }
        let leader = (0..3).find(|id| nodes[*id].role() == Role::Leader && nodes[*id].term() == last(&nodes)).unwrap();
        let (end, mail) = nodes[leader].propose(b"end".to_vec()).unwrap();
        deliver(&mut nodes, mail, |_| false);
        for _ in 0..200 {
            let mail = nodes[leader].heartbeat().unwrap();
            deliver(&mut nodes, mail, |_| false);
        }
        agreed.check(&nodes, seed);
        for (id, n) in nodes.iter().enumerate() {
            assert_eq!((n.last_index(), n.commit_index()), (end, end), "seed {seed}: node {id} doesn't follow leader {leader}");
            assert!((1..=end).all(|i| n.entry(i) == agreed.entries.get(i as usize - 1)), "seed {seed}: node {id} has another log");
        }
        // Everybody has confirmed everything. From here on, each new entry travels alone.
        nodes[leader].send_new_only(true);
        for index in end + 1..=end + 2 {
            for env in nodes[leader].propose(b"more".to_vec()).unwrap().1 {
                assert!(matches!(&env.msg, Msg::Append { prev_index, entries, .. } if (*prev_index, entries.len()) == (index - 1, 1)), "seed {seed}: {env:?}");
            }
        }
        agreed_in_all += end;
    }
    assert!(agreed_in_all > 4_000, "only {agreed_in_all} entries, so this shows little");
}

// ---------- Real nodes ----------

const SECOND: Duration = Duration::from_secs(1);
const FIRST: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(5);

/// The tests with real processes run one after the other, so that they don't slow each other down.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Cluster {
    dir: PathBuf,
    addrs: Vec<String>,
    nodes: Mutex<Vec<Option<Child>>>,
    _turn: MutexGuard<'static, ()>,
}

impl Cluster {
    /// Three new nodes that all answer.
    fn start(name: &str) -> Self {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("minikv-flags-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Take free ports, all at once so that they differ, then let the nodes have them.
        let held: Vec<TcpListener> = (0..3).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
        let addrs = held.iter().map(|l| l.local_addr().unwrap().to_string()).collect();
        drop(held);
        let c = Cluster { dir, addrs, nodes: Mutex::new(vec![None, None, None]), _turn: turn };
        (0..3).for_each(|id| c.up(id));
        (0..3).for_each(|id| c.answers(id));
        c
    }
    fn folder(&self, id: usize) -> PathBuf {
        self.dir.join(id.to_string())
    }
    fn up(&self, id: usize) {
        let stderr = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join(format!("{id}.err"))).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_minikv"))
            .args([self.folder(id).to_str().unwrap(), "node", &id.to_string(), &self.addrs.join(",")])
            .stdin(Stdio::null())
            .stderr(stderr)
            .spawn()
            .unwrap();
        self.nodes.lock().unwrap()[id] = Some(child);
    }
    /// `kill -9`
    fn kill(&self, id: usize) {
        let mut child = self.nodes.lock().unwrap()[id].take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
    /// Waits until a node that was just started listens.
    fn answers(&self, id: usize) {
        let start = Instant::now();
        while self.ask(id, "status").is_none() {
            assert!(start.elapsed() < FIRST, "node {id} doesn't answer");
            sleep(Duration::from_millis(5));
        }
    }
    /// The nodes that still run in the process they were started in.
    fn running(&self) -> usize {
        self.nodes.lock().unwrap().iter_mut().flatten().filter_map(|c| c.try_wait().unwrap().is_none().then_some(())).count()
    }
    /// One question on a new connection. `None` if the node is down or doesn't answer.
    fn ask(&self, id: usize, line: &str) -> Option<String> {
        Client::connect(&self.addrs[id])?.ask(line)
    }
    /// The same, for the lines `flag` and `flags`: there must be an answer within a second.
    fn ask_at_once(&self, id: usize, line: &str) -> String {
        let start = Instant::now();
        let answer = self.ask(id, line).unwrap_or_else(|| panic!("node {id} doesn't answer {line:?}"));
        assert!(start.elapsed() < SECOND, "F4: node {id} took {:?} for {line:?}", start.elapsed());
        answer
    }
    fn expect(&self, id: usize, line: &str, answer: &str) {
        assert_eq!(self.ask_at_once(id, line), answer, "{line:?} to node {id}");
    }
    fn status(&self, id: usize) -> Option<(String, Vec<u64>)> {
        let answer = self.ask(id, "status")?;
        let mut words = answer.split(' ');
        Some((words.next()?.into(), words.map(|w| w.parse().unwrap()).collect()))
    }
    /// Until node `id` has all these keys. A look that starts in time must find them.
    fn has(&self, id: usize, want: &BTreeMap<String, String>, since: Instant, within: Duration) {
        loop {
            let in_time = since.elapsed() < within;
            let client = Client::connect(&self.addrs[id]);
            let missing = client.map(|mut c| want.iter().find(|(k, v)| c.ask(&format!("get {k}")) != Some(format!("value {v}"))));
            match missing {
                Some(None) => return,
                _ => assert!(in_time, "node {id} doesn't have {missing:?} after {within:?}"),
            }
            sleep(Duration::from_millis(20));
        }
    }
    /// The lines on stderr of node `id` that name the flag, each as `on`, `off` or `?`.
    fn record(&self, id: usize) -> Vec<&'static str> {
        let all = std::fs::read(self.dir.join(format!("{id}.err"))).unwrap();
        let mut found = Vec::new();
        for line in String::from_utf8_lossy(&all).lines().filter(|l| l.contains("new-send")) {
            let rest = line.replace("new-send", " ");
            let has = |word| rest.split(|c: char| !c.is_alphanumeric()).any(|w| w == word);
            found.push(match (has("on"), has("off")) {
                (true, false) => "on",
                (false, true) => "off",
                _ => "?",
            });
        }
        found
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        for child in self.nodes.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().flatten() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A client that keeps its connection.
struct Client(BufReader<TcpStream>);

impl Client {
    fn connect(addr: &str) -> Option<Self> {
        let conn = TcpStream::connect(addr).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
        Some(Client(BufReader::new(conn)))
    }
    fn ask(&mut self, line: &str) -> Option<String> {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut answer = String::new();
        self.0.read_line(&mut answer).ok()?;
        answer.ends_with('\n').then(|| answer.trim_end().to_string())
    }
}

/// A client that writes, and goes to the next node when one doesn't take it.
struct Writer<'a> {
    c: &'a Cluster,
    at: usize,
    conn: Option<Client>,
}

impl<'a> Writer<'a> {
    fn new(c: &'a Cluster) -> Self {
        Writer { c, at: 0, conn: None }
    }
    /// Sends the line until it gets `ok`. Returns the node that said it.
    fn write(&mut self, line: &str, within: Duration) -> usize {
        let start = Instant::now();
        loop {
            if self.conn.is_none() {
                self.conn = Client::connect(&self.c.addrs[self.at]);
            }
            if self.conn.as_mut().and_then(|conn| conn.ask(line)).is_some_and(|a| a.starts_with("ok ")) {
                return self.at;
            }
            assert!(start.elapsed() < within, "N3: nobody took {line:.20} within {within:?}");
            self.conn = None;
            self.at = (self.at + 1) % 3;
            sleep(Duration::from_millis(10));
        }
    }
}

// Criterion 1.
// rule: F1 v1, F5 v1
#[test]
fn f1_every_flag_is_off_at_the_start() {
    let c = Cluster::start("start");
    (0..3).for_each(|id| c.expect(id, "flags", "new-send=off"));
}

// Criterion 2.
// rule: F2 v1, F5 v1
#[test]
fn f2_only_the_node_that_was_asked_switches() {
    let c = Cluster::start("one");
    c.expect(2, "flag new-send on", "ok");
    c.expect(2, "flags", "new-send=on");
    c.expect(0, "flags", "new-send=off");
    c.expect(1, "flags", "new-send=off");
    // Added: it stays that way, also after the nodes talked and wrote, and going back is as local as going on.
    Writer::new(&c).write("put a 1", FIRST);
    c.expect(0, "flag new-send on", "ok");
    c.expect(2, "flag new-send off", "ok");
    sleep(Duration::from_millis(300));
    for (id, state) in ["new-send=on", "new-send=off", "new-send=off"].into_iter().enumerate() {
        c.expect(id, "flags", state);
    }
}

// Criterion 3, the example from the brief.
// rule: F6 v1, F3 v1
#[test]
fn f6_a_thousand_writes_and_a_switch_in_the_middle() {
    let c = Cluster::start("brief");
    let mut writer = Writer::new(&c);
    let leader = writer.write("put start 0", FIRST);
    c.expect(leader, "flag new-send on", "ok");
    let mut want = BTreeMap::new();
    for i in 1..=1000 {
        writer.write(&format!("put k{i} {i}"), AGAIN);
        want.insert(format!("k{i}"), i.to_string());
        if i == 500 {
            (0..3).for_each(|id| c.expect(id, "flags", if id == leader { "new-send=on" } else { "new-send=off" }));
            c.expect(leader, "flag new-send off", "ok");
        }
    }
    let end = Instant::now();
    std::thread::scope(|s| (0..3).for_each(|id| drop(s.spawn({ let (c, want) = (&c, &want); move || c.has(id, want, end, AGAIN) }))));
    assert_eq!(c.running(), 3, "a node stopped");
    (0..3).for_each(|id| c.expect(id, "flags", "new-send=off"));
}

// Criterion 4.
// rule: F4 v1, F2 v1
#[test]
fn f4_off_within_a_second_without_a_majority() {
    let c = Cluster::start("alone");
    c.expect(2, "flag new-send on", "ok");
    c.kill(0);
    c.kill(1);
    c.expect(2, "flag new-send off", "ok");
    c.expect(2, "flags", "new-send=off");
    // Added: also later, when it asks for votes again and again and a write waits for an answer that can't come.
    let mut waits = Client::connect(&c.addrs[2]).unwrap();
    waits.0.get_mut().write_all(b"put a 1\n").unwrap();
    sleep(SECOND);
    for _ in 0..10 {
        for state in ["on", "off"] {
            c.expect(2, &format!("flag new-send {state}"), "ok");
            c.expect(2, "flags", &format!("new-send={state}"));
        }
        sleep(Duration::from_millis(40));
    }
}

// Criterion 5.
// rule: F1 v1, F6 v1
#[test]
fn f1_a_restart_switches_off_and_loses_nothing() {
    let c = Cluster::start("again");
    c.expect(2, "flag new-send on", "ok");
    Writer::new(&c).write("put milk 2", FIRST);
    c.expect(2, "flags", "new-send=on");
    c.kill(2);
    c.up(2);
    let start = Instant::now();
    c.answers(2);
    c.expect(2, "flags", "new-send=off");
    c.has(2, &BTreeMap::from([("milk".into(), "2".into())]), start, AGAIN);
    c.expect(2, "flags", "new-send=off");
}

// Criterion 6, and more mistakes of the same kind.
// rule: F7 v1
#[test]
fn f7_a_typing_mistake_switches_nothing() {
    let c = Cluster::start("typo");
    c.expect(2, "flag new-send on", "ok");
    for line in ["flag new-sned off", "flag new-send of", "flag new-send"] {
        c.expect(2, line, "error");
    }
    c.expect(2, "flags", "new-send=on");
    // Added.
    let wrong = ["flag", "flag off", "flag off new-send", "flag new-send OFF", "flag new-send 0", "flag NEW-SEND off", "flag new-send off now"];
    for line in wrong {
        c.expect(2, line, "error");
        c.expect(2, "flags", "new-send=on");
    }
    // Neither does one switch it on.
    for line in ["flag new-sned on", "flag new-send onn", "flag new-send on now", "flag on", "flag new-send true"] {
        c.expect(1, line, "error");
        c.expect(1, "flags", "new-send=off");
    }
}

// Added: one connection, many lines, and each answer is about this moment.
// rule: F5 v1, F3 v1
#[test]
fn f5_flags_shows_every_switch_at_once() {
    let c = Cluster::start("moment");
    Writer::new(&c).write("put a 1", FIRST);
    // One of the three leads, two follow. None of them may say `retry`.
    for (id, addr) in c.addrs.iter().enumerate() {
        let mut client = Client::connect(addr).unwrap();
        for state in ["on", "off", "off", "on", "on", "off"] {
            assert_eq!(client.ask(&format!("flag new-send {state}")).as_deref(), Some("ok"), "node {id}");
            assert_eq!(client.ask("flags"), Some(format!("new-send={state}")), "node {id}");
        }
    }
}

/// Every file under a folder with its content.
fn files(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, into);
        } else {
            into.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
}

// Added: "The states of the flags are only in memory." If a file knew, a restart could bring it back.
// rule: F1 v1
#[test]
fn f1_no_file_knows_about_a_switch() {
    let c = Cluster::start("files");
    let id = (Writer::new(&c).write("put a 1", FIRST) + 1) % 3;
    c.has(id, &BTreeMap::from([("a".into(), "1".into())]), Instant::now(), AGAIN);
    for _ in 0..10 {
        let look = || {
            let mut all = BTreeMap::new();
            files(&c.folder(id), &mut all);
            (c.status(id), all)
        };
        sleep(Duration::from_millis(500));
        let before = look();
        for state in ["on", "off", "on"] {
            c.expect(id, &format!("flag new-send {state}"), "ok");
        }
        sleep(Duration::from_millis(200));
        let after = look();
        // An election in between writes files too. Then this round shows nothing.
        if before.0 == after.0 {
            assert!(!before.1.is_empty());
            assert!(before.1 == after.1, "files before {:?}, after {:?}", before.1.keys(), after.1.keys());
            return;
        }
    }
    panic!("the cluster never stood still");
}

// Criterion 8, and what must not be on record.
// rule: F8 v1
#[test]
fn f8_each_change_is_one_line_on_stderr() {
    let c = Cluster::start("record");
    let on_record = |want: &[&str]| {
        let start = Instant::now();
        while c.record(2).len() < want.len() && start.elapsed() < SECOND {
            sleep(Duration::from_millis(10));
        }
        sleep(Duration::from_millis(100));
        assert_eq!(c.record(2), want);
    };
    // Added: off is what it was, a mistake is no change, and looking isn't either.
    for (line, answer) in [("flag new-send off", "ok"), ("flag new-send onn", "error"), ("flags", "new-send=off")] {
        c.expect(2, line, answer);
    }
    on_record(&[]);
    c.expect(2, "flag new-send on", "ok");
    c.expect(2, "flag new-send on", "ok");
    on_record(&["on"]);
    // Added: off as well, and a second time on is a change again.
    c.expect(2, "flag new-send off", "ok");
    c.expect(2, "flag new-send off", "ok");
    c.expect(2, "flag new-send on", "ok");
    on_record(&["on", "off", "on"]);
    assert_eq!((c.record(0), c.record(1)), (vec![], vec![]), "nobody switched these nodes");
}

/// Threads that keep a node busy until this is dropped.
struct Busy(Arc<AtomicBool>, Vec<JoinHandle<()>>);

impl Busy {
    fn new() -> Self {
        Busy(Arc::new(AtomicBool::new(false)), Vec::new())
    }
    fn add(&mut self, again: impl Fn(&AtomicBool) + Send + 'static) {
        let stop = self.0.clone();
        self.1.push(std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                again(&stop);
            }
        }));
    }
    /// Clients that together hold every place of node `id`, and each sends `get a` every 50 ms. There
    /// are more of them than places, and one that is closed comes back, so a free place doesn't stay free.
    fn hold_every_place(&mut self, c: &Cluster, id: usize) {
        for _ in 0..80 {
            let addr = c.addrs[id].clone();
            self.add(move |stop| {
                let mut client = Client::connect(&addr);
                while !stop.load(Ordering::SeqCst) && client.as_mut().is_some_and(|c| c.ask("get a").is_some()) {
                    sleep(Duration::from_millis(50));
                }
                sleep(Duration::from_millis(50));
            });
        }
        let start = Instant::now();
        while (0..5).any(|_| c.ask(id, "get a").is_some()) {
            assert!(start.elapsed() < FIRST, "N5: with 80 clients on it, node {id} still answers new ones");
            sleep(Duration::from_millis(20));
        }
    }
    /// Others that connect, say nothing, and connect again when they are closed.
    fn silent(&mut self, c: &Cluster, id: usize, how_many: usize) {
        for _ in 0..how_many {
            let addr = c.addrs[id].clone();
            self.add(move |stop| {
                if let Ok(mut conn) = TcpStream::connect(&addr) {
                    conn.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
                    let waits = |e: std::io::Error| matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut);
                    while !stop.load(Ordering::SeqCst) && conn.read(&mut [0]).is_err_and(waits) {}
                }
                sleep(Duration::from_millis(10));
            });
        }
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        self.1.drain(..).for_each(|t| drop(t.join()));
    }
}

/// Says the line on a new connection, and again whenever it is closed. The connection stays open here.
fn insist(c: &Cluster, id: usize, line: &str) -> (String, Client) {
    let start = Instant::now();
    loop {
        if let Some(mut client) = Client::connect(&c.addrs[id]) {
            if let Some(answer) = client.ask(line) {
                assert!(start.elapsed() < AGAIN, "F4: {line:?} got in only after {:?}", start.elapsed());
                return (answer, client);
            }
        }
        assert!(start.elapsed() < AGAIN, "F4: {line:?} was kept out for {:?}", start.elapsed());
        sleep(Duration::from_millis(20));
    }
}

/// Whether node `id` answers `get a` on a new connection. If not, it must close it.
fn takes_a_client(c: &Cluster, id: usize) -> bool {
    let mut conn = TcpStream::connect(&c.addrs[id]).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let _ = conn.write_all(b"get a\n");
    let mut first = [0];
    // An end or a reset, both are fine.
    match conn.read(&mut first) {
        Ok(n) => n > 0,
        Err(e) => {
            assert!(!matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut), "N5: neither answered nor closed");
            false
        }
    }
}

// Criterion 7.
// rule: F4 v1, N5 v2
#[test]
fn f4_a_full_node_lets_a_switch_in_and_nothing_else() {
    let c = Cluster::start("full");
    Writer::new(&c).write("put a 1", FIRST);
    let mut busy = Busy::new();
    busy.hold_every_place(&c, 2);
    assert_eq!(insist(&c, 2, "flag new-send on").0, "ok");
    // On a busy machine one of the clients can lose its place, and then this one may get it. Not often.
    let answered = (0..10).filter(|_| takes_a_client(&c, 2)).count();
    assert!(answered <= 2, "N5: a full node answered `get a` {answered} times out of 10");
    assert_eq!(insist(&c, 2, "flags").0, "new-send=on");
}

// Added: also a mistake gets its answer there. And the way in isn't used up: whoever used it keeps the
// connection open here, so the node has to close it, and does so after one answer.
// rule: N5 v2, F4 v1, F7 v1
#[test]
fn n5_a_full_node_answers_every_flag_line_again_and_again() {
    let c = Cluster::start("full-again");
    Writer::new(&c).write("put a 1", FIRST);
    let mut busy = Busy::new();
    busy.hold_every_place(&c, 2);
    let lines = [
        ("flag new-send on", "ok"),
        ("flag new-sned off", "error"),
        ("flag new-send", "error"),
        ("flags", "new-send=on"),
        ("flag new-send off", "ok"),
        ("flags", "new-send=off"),
    ];
    let (mut kept, mut second) = (Vec::new(), 0);
    for round in 0..5 {
        for (line, want) in lines {
            let (answer, mut client) = insist(&c, 2, line);
            assert_eq!(answer, want, "{line:?}, round {round}");
            second += usize::from(client.ask("flags").is_some());
            kept.push(client);
        }
    }
    // Only who got a place that one of the clients lost may go on. Not often, see above.
    assert!(second <= kept.len() / 5, "N5: {second} of {} connections went on after their answer", kept.len());
}

// Added: the way in is taken again and again by somebody who says nothing.
// rule: F4 v1, N5 v2
#[test]
fn f4_silent_connections_keep_nobody_out() {
    let c = Cluster::start("full-silent");
    Writer::new(&c).write("put a 1", FIRST);
    let mut busy = Busy::new();
    busy.hold_every_place(&c, 2);
    busy.silent(&c, 2, 40);
    for state in ["on", "off", "on"] {
        assert_eq!(insist(&c, 2, &format!("flag new-send {state}")).0, "ok");
        assert_eq!(insist(&c, 2, "flags").0, format!("new-send={state}"));
    }
}

// Added: with the flag on, a node that was away gets what it missed, and then it is needed for the majority.
// rule: F6 v1, R8 v1
#[test]
fn f6_a_node_that_was_away_catches_up_in_the_new_way() {
    let c = Cluster::start("away");
    let mut writer = Writer::new(&c);
    let leader = writer.write("put start 0", FIRST);
    c.expect(leader, "flag new-send on", "ok");
    let (back, third) = ((leader + 1) % 3, (leader + 2) % 3);
    c.kill(back);
    let mut want = BTreeMap::new();
    for i in 0..60 {
        // Some are so big that not all fit into one message.
        let value = if i % 6 == 0 { "x".repeat(30_000) } else { i.to_string() };
        writer.write(&format!("put k{i} {value}"), AGAIN);
        want.insert(format!("k{i}"), value);
    }
    c.up(back);
    c.answers(back);
    c.kill(third);
    let start = Instant::now();
    writer.write("put end 1", AGAIN);
    want.insert("end".into(), "1".into());
    c.has(back, &want, start, AGAIN);
}

// Added: every node is switched all the time while many write, and the leader is killed on the way.
// rule: F6 v1, F4 v1, F1 v1
#[test]
fn f6_switching_all_the_time_loses_nothing() {
    const WRITERS: usize = 4;
    const EACH: usize = 100;
    let c = Cluster::start("storm");
    let leader = Writer::new(&c).write("put start 0", FIRST);
    let (written, writing) = (AtomicUsize::new(0), AtomicUsize::new(WRITERS));
    let took = Mutex::new(Vec::new());
    let (c, written, writing, took) = (&c, &written, &writing, &took);
    std::thread::scope(|s| {
        for w in 0..WRITERS {
            s.spawn(move || {
                // Counts down also when this thread panics, so that the others end.
                struct Done<'a>(&'a AtomicUsize);
                impl Drop for Done<'_> {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let _done = Done(writing);
                let mut writer = Writer::new(c);
                for i in 0..EACH {
                    writer.write(&format!("put w{w}-{i} v{i}"), AGAIN);
                    writer.write(&format!("put shared {w}-{i}"), AGAIN);
                    written.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        for id in 0..3 {
            s.spawn(move || {
                for state in ["on", "off"].into_iter().cycle() {
                    if writing.load(Ordering::SeqCst) == 0 {
                        return;
                    }
                    let start = Instant::now();
                    match c.ask(id, &format!("flag new-send {state}")).as_deref() {
                        Some("ok") => took.lock().unwrap().push(start.elapsed()),
                        // Only this one is ever down.
                        None if id == leader => {}
                        other => panic!("node {id} answered {other:?}"),
                    }
                    sleep(Duration::from_millis(3 + 4 * id as u64));
                }
            });
        }
        while written.load(Ordering::SeqCst) < WRITERS * EACH / 3 && writing.load(Ordering::SeqCst) == WRITERS {
            sleep(Duration::from_millis(5));
        }
        c.kill(leader);
        sleep(Duration::from_millis(500));
        c.up(leader);
    });
    // One answer may wait for a slow disk. Not one in ten.
    let took = took.lock().unwrap();
    let slow = took.iter().filter(|t| **t > SECOND).count();
    assert!(took.len() >= 50, "only {} switches", took.len());
    assert!(slow * 10 < took.len(), "F4: {slow} of {} answers took more than a second", took.len());

    let want: BTreeMap<String, String> = (0..WRITERS).flat_map(|w| (0..EACH).map(move |i| (format!("w{w}-{i}"), format!("v{i}")))).collect();
    let end = Instant::now();
    (0..3).for_each(|id| c.answers(id));
    (0..3).for_each(|id| c.has(id, &want, end, AGAIN));
    // What was written with the flag on or off is there after a restart, when it is off everywhere.
    for id in 0..3 {
        c.expect(id, "flag new-send on", "ok");
        c.kill(id);
    }
    (0..3).for_each(|id| c.up(id));
    (0..3).for_each(|id| c.answers(id));
    (0..3).for_each(|id| c.expect(id, "flags", "new-send=off"));
    let start = Instant::now();
    (0..3).for_each(|id| c.has(id, &want, start, AGAIN));
    // Everybody applied the same writes in the same order, so the last one is the same.
    Writer::new(c).write("put end 1", AGAIN);
    let start = Instant::now();
    (0..3).for_each(|id| c.has(id, &BTreeMap::from([("end".into(), "1".into())]), start, AGAIN));
    let shared: Vec<_> = (0..3).map(|id| c.ask(id, "get shared")).collect();
    assert!(shared[0].is_some() && shared.windows(2).all(|w| w[0] == w[1]), "N2: {shared:?}");
}
