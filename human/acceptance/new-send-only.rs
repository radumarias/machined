//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person checks these tests against the criteria. No person did.
//!
//! Hidden tests for change 18, the new way of sending is the only one. An agent wrote them from the
//! contract and from `human/changes/0018-settle-new-send.md`, without seeing any code of the change.
//! "Criterion 3" in a comment is number 3 on that page. "Added" means that no criterion asks for
//! this case, but the contract implies it. Criteria 4 to 6 are in `new-send-only-once.rs`.
//!
//! The tests of the switches need the program for tests: `MINIKV_TEST_NODE` is the full path of
//! `minikv-test-node`.

use minikv::flags::{Flags, Unknown, NAMES};
use minikv::raft::{Entry, Envelope, Msg, Node, Role};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{sleep, JoinHandle};
use std::time::{Duration, Instant};
use testkit::{Rng, SimDisk};

// ---------- The switches alone ----------

// Added: the calls behind the lines of criterion 1.
// rule: F5 v2, F7 v1
#[test]
fn f5_the_program_has_no_flag() {
    assert_eq!(NAMES.len(), 0, "the list of names must be empty");
    let mut flags = Flags::new();
    for on in [true, false] {
        assert!(matches!(flags.switch("new-send", on), Err(Unknown { .. })));
        assert!(!flags.is_on("new-send"));
        assert_eq!(flags.list(), []);
    }
}

// Added: the order in which somebody names the flags doesn't matter, and nothing is shared between two nodes.
// rule: F1 v1, F2 v1, F5 v2
#[test]
fn f2_made_up_flags_are_sorted_and_independent() {
    let names = ["test-c", "test-a", "test-b"];
    let mut flags = Flags::made_up(&names);
    let other = Flags::made_up(&names);
    assert_eq!(flags.list(), [("test-a", false), ("test-b", false), ("test-c", false)], "F1, F5");
    let mut want = BTreeMap::from([("test-a", false), ("test-b", false), ("test-c", false)]);
    for (name, on) in [("test-b", true), ("test-b", true), ("test-c", true), ("test-b", false), ("test-b", false), ("test-a", true)] {
        flags.switch(name, on).unwrap();
        want.insert(name, on);
        assert_eq!(flags.list(), want.clone().into_iter().collect::<Vec<_>>(), "after {name} {on}");
        assert!(want.iter().all(|(name, on)| flags.is_on(name) == *on), "after {name} {on}");
    }
    assert!(other.list().iter().all(|(_, on)| !on), "the switches of another node changed");
    assert!(Flags::new().list().is_empty(), "flags that a test made up are in the program");
}

// Added: almost the right name is still a wrong name.
// rule: F7 v1
#[test]
fn f7_an_unknown_name_changes_no_switch() {
    let mut flags = Flags::made_up(&["test-a", "test-b"]);
    flags.switch("test-b", true).unwrap();
    for name in ["tset-a", "", "test-", "test-ab", "TEST-A", "test_a", "test-a ", "test-a,test-b", "new-send"] {
        for on in [true, false] {
            assert!(matches!(flags.switch(name, on), Err(Unknown { .. })), "{name:?} is no flag");
            assert!(!flags.is_on(name), "{name:?} is no flag");
            assert_eq!(flags.list(), [("test-a", false), ("test-b", true)], "after {name:?}");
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

/// The entries that travel to node `to`, by index. One list for each `Append`.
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

fn assert_carried(mail: &[Envelope], want: &[u64], when: &str) {
    for to in [1, 2] {
        assert_eq!(carried(mail, to), [want], "{when}, to node {to}");
    }
}

/// A new leader that proposed entries 1 to 3, and nobody answered.
fn after_three() -> Sim {
    let mut n = open(0, SimDisk::new());
    elect(&mut n);
    for i in 1..=3 {
        assert_carried(&propose(&mut n, i), &[i as u64], "a proposal");
    }
    n
}

// Criterion 2.
// rule: R8 v2
#[test]
fn r8_a_new_leader_sends_each_entry_once() {
    let mut n = after_three();
    assert_carried(&n.heartbeat().unwrap(), &[1, 2, 3], "the heartbeat");
    assert_carried(&propose(&mut n, 4), &[4], "after the heartbeat");
}

// Criterion 3. Added: also the second time, and there too a heartbeat brings what is missing.
// rule: R8 v2
#[test]
fn r8_a_leader_that_was_restarted_sends_each_entry_once() {
    let mut n = after_three();
    n.heartbeat().unwrap();
    propose(&mut n, 4);
    for first in [5, 7] {
        n = open(0, n.into_disk());
        elect(&mut n);
        for i in [first, first + 1] {
            assert_carried(&propose(&mut n, i), &[i as u64], "after a restart");
        }
        for to in [1, 2] {
            let sent = carried(&n.heartbeat().unwrap(), to).concat();
            assert!(sent.ends_with(&[first as u64, first as u64 + 1]), "a heartbeat after a restart carries {sent:?} to node {to}");
        }
    }
}

// Added: an answer that says "these fit" doesn't show that anything is missing.
// rule: R8 v2
#[test]
fn r8_a_good_answer_brings_no_entry_a_second_time() {
    let mut n = after_three();
    for index in 1..=3 {
        let term = n.term();
        let mail = n.step(Envelope { from: 1, to: 0, msg: Msg::AppendReply { term, ok: true, match_index: index } }).unwrap();
        for to in [1, 2] {
            assert_eq!(carried(&mail, to).concat(), [0u64; 0], "node 1 has {index}, and node {to} gets entries again");
        }
    }
    assert_eq!(n.commit_index(), 3);
    assert_carried(&propose(&mut n, 4), &[4], "node 1 answered, node 2 didn't");
}

/// Delivers all mail in order, and all mail that comes from it.
fn deliver(nodes: &mut [Sim], mail: Vec<Envelope>) {
    let mut mail = VecDeque::from(mail);
    while let Some(env) = mail.pop_front() {
        mail.extend(nodes[env.to as usize].step(env).unwrap());
    }
}

// Added: one entry gets lost, and no later proposal brings it again.
// rule: R8 v2, R3 v1
#[test]
fn r8_a_lost_entry_is_made_up_for() {
    for lost in 1..=3 {
        let mut nodes: Vec<Sim> = (0..3).map(|id| open(id, SimDisk::new())).collect();
        let mail = nodes[0].campaign().unwrap();
        deliver(&mut nodes, mail);
        for i in 1..=3 {
            let mail = propose(&mut nodes[0], i);
            assert_carried(&mail, &[i as u64], "a proposal");
            if i != lost {
                deliver(&mut nodes, mail);
            }
        }
        for _ in 0..10 {
            let mail = nodes[0].heartbeat().unwrap();
            deliver(&mut nodes, mail);
        }
        for (id, n) in nodes.iter().enumerate() {
            assert_eq!((n.last_index(), n.commit_index()), (3, 3), "entry {lost} was lost, node {id}");
            assert!((1..=3).all(|i| n.entry(i).unwrap().data == [i as u8]), "entry {lost} was lost, node {id}");
        }
    }
}

// Added: an older leader sends everything unconfirmed again with each entry. That does no harm here.
// rule: N7 v1, R6 v1
#[test]
fn n7_a_node_takes_the_old_way_of_sending() {
    let mut n = open(1, SimDisk::new());
    let entry = |i: u64| Entry { term: 1, data: vec![i as u8] };
    // The last ones come late, after longer ones.
    for upto in [1u64, 2, 3, 4, 2, 3] {
        let msg = Msg::Append { term: 1, prev_index: 0, prev_term: 0, entries: (1..=upto).map(entry).collect(), commit: upto - 1 };
        let mail = n.step(Envelope { from: 0, to: 1, msg }).unwrap();
        assert_eq!(mail, [Envelope { from: 1, to: 0, msg: Msg::AppendReply { term: 1, ok: true, match_index: upto } }]);
    }
    assert_eq!((n.last_index(), n.commit_index()), (4, 3));
    assert!((1..=4).all(|i| n.entry(i) == Some(&entry(i))));
}

// Added: three nodes on a bad network, with crashes. A proposal never carries what was sent before in this
// term, unless the other node said no since then. What was once committed stays, and at the end all agree.
// rule: R8 v2, R3 v1, R2 v1
#[test]
fn r8_each_entry_once_on_a_bad_network() {
    let mut proposals = 0;
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let disks = [SimDisk::new(), SimDisk::new(), SimDisk::new()];
        let mut nodes: Vec<Sim> = (0..3).map(|id| open(id, disks[id as usize].clone())).collect();
        let mut agreed: Vec<Entry> = Vec::new();
        let mut mail: Vec<Envelope> = Vec::new();
        // The last entry that node `from` sent to node `to`, and the term.
        let mut sent = [[(0u64, 0u64); 3]; 3];
        for step in 0..500u32 {
            let id = rng.below(3);
            let mut out = Vec::new();
            match rng.below(100) {
                0..=1 => out = nodes[id].campaign().unwrap(),
                2..=9 => out = nodes[id].heartbeat().unwrap(),
                10..=34 if nodes[id].role() == Role::Leader => {
                    out = nodes[id].propose(step.to_le_bytes().to_vec()).unwrap().1;
                    proposals += 1;
                    for env in &out {
                        let (term, last) = sent[id][env.to as usize];
                        if let Msg::Append { term: now, prev_index, entries, .. } = &env.msg {
                            let again = *now == term && !entries.is_empty() && *prev_index < last;
                            assert!(!again, "seed {seed}: node {} got up to {last}, and a proposal starts after {prev_index}", env.to);
                        }
                    }
                }
                35 => {
                    disks[id].crash(&mut rng);
                    nodes[id] = open(id as u8, disks[id].clone());
                }
                36.. if !mail.is_empty() => {
                    // Any message, so they overtake each other. Some get lost, some arrive twice.
                    let at = rng.below(mail.len());
                    let env = if rng.percent(10) { mail[at].clone() } else { mail.remove(at) };
                    if !rng.percent(10) {
                        let (from, to) = (env.from as usize, env.to as usize);
                        if matches!(env.msg, Msg::AppendReply { ok: false, .. }) {
                            sent[to][from] = (0, 0);
                        }
                        out = nodes[to].step(env).unwrap();
                    }
                }
                _ => {}
            }
            for env in &out {
                if let Msg::Append { term, prev_index, entries, .. } = &env.msg {
                    let last = &mut sent[env.from as usize][env.to as usize];
                    let end = prev_index + entries.len() as u64;
                    *last = (*term, if last.0 == *term { last.1.max(end) } else { end });
                }
            }
            mail.extend(out);
            check(&nodes, &mut agreed, seed);
        }
        // The network is fine again.
        let mut round = 0;
        let leader = loop {
            assert!(round < 50, "seed {seed}: nobody could lead");
            for id in 0..3 {
                let mail = nodes[id].heartbeat().unwrap();
                deliver(&mut nodes, mail);
            }
            let term = nodes.iter().map(|n| n.term()).max().unwrap();
            if let Some(leader) = nodes.iter().position(|n| n.role() == Role::Leader && n.term() == term) {
                break leader;
            }
            let mail = nodes[round % 3].campaign().unwrap();
            deliver(&mut nodes, mail);
            round += 1;
        };
        let (end, mail) = nodes[leader].propose(b"end".to_vec()).unwrap();
        deliver(&mut nodes, mail);
        for _ in 0..200 {
            let mail = nodes[leader].heartbeat().unwrap();
            deliver(&mut nodes, mail);
        }
        check(&nodes, &mut agreed, seed);
        for (id, n) in nodes.iter().enumerate() {
            assert_eq!((n.last_index(), n.commit_index()), (end, end), "seed {seed}: node {id} doesn't follow leader {leader}");
        }
    }
    assert!(proposals > 5_000, "only {proposals} proposals, so this shows little");
}

/// What any node ever reported as committed is the same on all, and nobody loses it.
fn check(nodes: &[Sim], agreed: &mut Vec<Entry>, seed: u64) {
    for (id, n) in nodes.iter().enumerate() {
        for index in 1..=n.commit_index() {
            let entry = n.entry(index).unwrap_or_else(|| panic!("seed {seed}: node {id} committed {index} and doesn't have it"));
            match agreed.get(index as usize - 1) {
                Some(known) => assert_eq!(known, entry, "seed {seed}: node {id} committed something else at {index}"),
                None => agreed.push(entry.clone()),
            }
        }
    }
}

// ---------- Real nodes ----------

const SECOND: Duration = Duration::from_secs(1);
const FIVE: Duration = Duration::from_secs(5);
/// Where the criteria name no time. Only so that a test ends.
const PATIENCE: Duration = Duration::from_secs(30);

/// The tests with real processes run one after the other, so that they don't slow each other down.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The program of the change, or the one for tests with these flags.
#[derive(Clone, Copy)]
enum Program {
    Minikv,
    Test(&'static str),
}

fn test_node() -> PathBuf {
    let path = std::env::var_os("MINIKV_TEST_NODE").expect("MINIKV_TEST_NODE is not set. It must be the full path of minikv-test-node");
    let path = PathBuf::from(path);
    assert!(path.is_absolute() && path.is_file(), "MINIKV_TEST_NODE is {path:?}, and that is no full path of a program");
    path
}

struct Cluster {
    dir: PathBuf,
    addrs: Vec<String>,
    program: Program,
    nodes: Vec<Option<Child>>,
    _turn: MutexGuard<'static, ()>,
}

/// Three free ports below those that the system gives to outgoing connections. Otherwise one of
/// those could take the port of a node while it is down.
fn ports() -> Vec<String> {
    let start = 10_000 + std::process::id() * 37 % 20_000;
    let free = (start..32_000).chain(10_000..start).filter_map(|p| TcpListener::bind(("127.0.0.1", p as u16)).ok());
    let held: Vec<TcpListener> = free.take(3).collect();
    held.iter().map(|l| l.local_addr().unwrap().to_string()).collect()
}

impl Cluster {
    /// Three new nodes that all answer.
    fn start(name: &str, program: Program) -> Self {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("minikv-settled-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = Cluster { dir, addrs: ports(), program, nodes: vec![None, None, None], _turn: turn };
        (0..3).for_each(|id| c.up(id));
        (0..3).for_each(|id| c.answers(id));
        c
    }
    fn up(&mut self, id: usize) {
        let (folder, number, addrs) = (self.dir.join(id.to_string()), id.to_string(), self.addrs.join(","));
        let mut command = match self.program {
            Program::Minikv => Command::new(env!("CARGO_BIN_EXE_minikv")),
            Program::Test(_) => Command::new(test_node()),
        };
        match self.program {
            Program::Minikv => command.arg(folder).args(["node", &number, &addrs]),
            Program::Test(flags) => command.arg(folder).args([&number, &addrs, flags]),
        };
        let stderr = std::fs::File::options().create(true).append(true).open(self.dir.join(format!("{id}.err"))).unwrap();
        self.nodes[id] = Some(command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).spawn().unwrap());
    }
    /// `kill -9`
    fn kill(&mut self, id: usize) {
        let mut child = self.nodes[id].take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
    /// Waits until a node that was just started listens.
    fn answers(&self, id: usize) {
        let start = Instant::now();
        while self.ask(id, "status").is_none() {
            assert!(start.elapsed() < PATIENCE, "node {id} doesn't answer");
            sleep(Duration::from_millis(5));
        }
    }
    /// The nodes that still run in the process they were started in.
    fn running(&mut self) -> usize {
        self.nodes.iter_mut().flatten().filter_map(|c| c.try_wait().unwrap().is_none().then_some(())).count()
    }
    /// One question on a new connection. `None` if the node is down or doesn't answer.
    fn ask(&self, id: usize, line: &str) -> Option<String> {
        Client::connect(&self.addrs[id])?.ask(line)
    }
    fn expect(&self, id: usize, line: &str, answer: &str) {
        assert_eq!(self.ask(id, line).as_deref(), Some(answer), "{line:?} to node {id}");
    }
    /// Until node `id` has all these keys. A look that starts in time must find them.
    fn has(&self, id: usize, want: &[(String, String)], since: Instant, within: Duration) {
        let mut found = 0;
        loop {
            let in_time = since.elapsed() < within;
            if let Some(mut client) = Client::connect(&self.addrs[id]) {
                found += want[found..].iter().take_while(|(k, v)| client.ask(&format!("get {k}")) == Some(format!("value {v}"))).count();
            }
            if found == want.len() {
                return;
            }
            assert!(in_time, "node {id} doesn't have {:?} after {within:?}", want[found]);
            sleep(Duration::from_millis(20));
        }
    }
    /// The lines on stderr of node `id` that hold this word.
    fn record(&self, id: usize, word: &str) -> Vec<String> {
        let all = std::fs::read(self.dir.join(format!("{id}.err"))).unwrap();
        String::from_utf8_lossy(&all).lines().filter(|l| l.contains(word)).map(String::from).collect()
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        for child in self.nodes.iter_mut().flatten() {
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
        conn.set_nodelay(true).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
        Some(Client(BufReader::new(conn)))
    }
    fn ask(&mut self, line: &str) -> Option<String> {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut answer = String::new();
        self.0.read_line(&mut answer).ok()?;
        answer.strip_suffix('\n').map(String::from)
    }
}

/// A client that writes, and goes to the next node when one doesn't take it.
struct Writer {
    addrs: Vec<String>,
    at: usize,
    conn: Option<Client>,
}

impl Writer {
    fn new(c: &Cluster) -> Self {
        Writer { addrs: c.addrs.clone(), at: 0, conn: None }
    }
    /// Sends the line until it gets `ok`.
    fn write(&mut self, line: &str) {
        let start = Instant::now();
        loop {
            if self.conn.is_none() {
                self.conn = Client::connect(&self.addrs[self.at]);
            }
            if self.conn.as_mut().and_then(|conn| conn.ask(line)).is_some_and(|a| a.starts_with("ok ")) {
                return;
            }
            assert!(start.elapsed() < PATIENCE, "nobody took {line:?}");
            self.conn = None;
            self.at = (self.at + 1) % 3;
            sleep(Duration::from_millis(10));
        }
    }
}

// Criterion 1. Added: other wrong lines, and nothing is on record, because nothing changed (F8).
// rule: F5 v2, F7 v1
#[test]
fn f5_the_switch_is_gone() {
    let c = Cluster::start("gone", Program::Minikv);
    for id in 0..3 {
        c.expect(id, "flags", "none");
        c.expect(id, "flag new-send on", "error");
        c.expect(id, "flag new-send off", "error");
        c.expect(id, "flags", "none");
        for line in ["flag", "flag none on", "flag test-a on", "flag  on", "flags new-send"] {
            c.expect(id, line, "error");
        }
        c.expect(id, "flags", "none");
        sleep(Duration::from_millis(100));
        assert_eq!(c.record(id, "new-send"), [""; 0], "F8: node {id}");
    }
}

// Added: "`minikv` itself has no way to make up a flag", so what `minikv-test-node` takes doesn't work there.
// rule: F5 v2
#[test]
fn f5_the_real_program_takes_no_made_up_flags() {
    let mut c = Cluster::start("no-door", Program::Minikv);
    c.kill(0);
    let folder = c.dir.join("0");
    let child = Command::new(env!("CARGO_BIN_EXE_minikv"))
        .arg(folder)
        .args(["node", "0", &c.addrs.join(","), "test-a,test-b"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    c.nodes[0] = Some(child);
    let start = Instant::now();
    // It may refuse to start, or start without them.
    while c.running() == 3 {
        if let Some(answer) = c.ask(0, "flags") {
            assert_eq!(answer, "none");
            return;
        }
        assert!(start.elapsed() < PATIENCE, "it runs and doesn't answer");
        sleep(Duration::from_millis(10));
    }
}

// Criterion 7.
// rule: F1 v1, F2 v1, F5 v2, F8 v1
#[test]
fn f2_one_flag_on_one_node_until_it_restarts() {
    let mut c = Cluster::start("switch", Program::Test("test-a,test-b"));
    let off = "test-a=off test-b=off";
    (0..3).for_each(|id| c.expect(id, "flags", off));
    c.expect(2, "flag test-b on", "ok");
    c.expect(2, "flag test-b on", "ok");
    c.expect(2, "flags", "test-a=off test-b=on");
    c.expect(0, "flags", off);
    c.expect(1, "flags", off);
    let start = Instant::now();
    while c.record(2, "test-b").is_empty() && start.elapsed() < PATIENCE {
        sleep(Duration::from_millis(10));
    }
    // A second line would come right after the first.
    sleep(Duration::from_millis(300));
    let record = c.record(2, "test-b");
    let says_on = |line: &String| line.replace("test-b", " ").split(|c: char| !c.is_alphanumeric()).any(|word| word == "on");
    assert!(record.len() == 1 && says_on(&record[0]), "F8: {record:?}");
    assert_eq!([c.record(0, "test-"), c.record(1, "test-"), c.record(2, "test-a")].concat(), [""; 0], "F8: nobody switched these");
    c.kill(2);
    c.up(2);
    c.answers(2);
    c.expect(2, "flags", off);
    // Added: the other flag, while this one is on, and going back is as local as going on.
    c.expect(2, "flag test-a on", "ok");
    c.expect(2, "flag test-b on", "ok");
    c.expect(2, "flag test-a off", "ok");
    c.expect(1, "flag test-a on", "ok");
    sleep(Duration::from_millis(300));
    for (id, state) in [off, "test-a=on test-b=off", "test-a=off test-b=on"].into_iter().enumerate() {
        c.expect(id, "flags", state);
    }
}

// Criterion 8, and more mistakes of the same kind.
// rule: F4 v1, F7 v1
#[test]
fn f4_a_switch_works_without_a_majority() {
    // Added: the names in another order. `flags` sorts them.
    let mut c = Cluster::start("trouble", Program::Test("test-b,test-a"));
    c.kill(0);
    c.kill(1);
    let start = Instant::now();
    c.expect(2, "flag test-a on", "ok");
    assert!(start.elapsed() < SECOND, "F4: it took {:?}", start.elapsed());
    for line in ["flag tset-a off", "flag test-a of", "flag new-send on"] {
        c.expect(2, line, "error");
    }
    c.expect(2, "flags", "test-a=on test-b=off");
    // Added.
    for line in ["flag test-a", "flag test-a OFF", "flag test-a off now", "flag test-a,test-b off", "flag test-b onn", "flag off test-a", "flag TEST-B on"] {
        c.expect(2, line, "error");
        c.expect(2, "flags", "test-a=on test-b=off");
    }
    // Added: also once it noticed that the others are gone, and asks for votes again and again.
    let start = Instant::now();
    while !c.ask(2, "status").is_some_and(|s| s.starts_with("candidate ")) {
        assert!(start.elapsed() < PATIENCE, "node 2 never became a candidate");
        sleep(Duration::from_millis(20));
    }
    for _ in 0..10 {
        for state in ["on", "off"] {
            c.expect(2, &format!("flag test-b {state}"), "ok");
            c.expect(2, "flags", &format!("test-a=on test-b={state}"));
        }
        sleep(Duration::from_millis(40));
    }
}

// Criterion 9.
// rule: F6 v1, F3 v1
#[test]
fn f6_a_switch_that_never_stands_still_loses_nothing() {
    let mut c = Cluster::start("flap", Program::Test("test-a"));
    let want: Vec<(String, String)> = (1..=1000).map(|i| (format!("k{i}"), i.to_string())).collect();
    let mut writer = Writer::new(&c);
    let done = AtomicBool::new(false);
    /// Also when the writer panics, so that the other thread ends.
    struct Done<'a>(&'a AtomicBool);
    impl Drop for Done<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let mut end = Instant::now();
    std::thread::scope(|s| {
        let flapping = s.spawn(|| {
            let mut clients: Vec<Client> = c.addrs.iter().map(|a| Client::connect(a).unwrap()).collect();
            let mut rounds = 0;
            while !done.load(Ordering::SeqCst) || rounds == 0 {
                for (id, client) in clients.iter_mut().enumerate() {
                    for state in ["on", "off"] {
                        assert_eq!(client.ask(&format!("flag test-a {state}")).as_deref(), Some("ok"), "node {id}, round {rounds}");
                    }
                }
                rounds += 1;
            }
            rounds
        });
        let done = Done(&done);
        for (key, value) in &want {
            writer.write(&format!("put {key} {value}"));
        }
        end = Instant::now();
        drop(done);
        let rounds = flapping.join().unwrap();
        assert!(rounds >= 20, "only {rounds} rounds, so this shows little");
    });
    std::thread::scope(|s| {
        for id in 0..3 {
            let (c, want) = (&c, &want);
            s.spawn(move || c.has(id, want, end, FIVE));
        }
    });
    assert_eq!(c.running(), 3, "a node stopped");
    (0..3).for_each(|id| c.expect(id, "flags", "test-a=off"));
}

/// Clients that together hold every place of a node, and each sends `get a` every 50 ms. There are more
/// of them than places, and one that is closed comes back, so a free place doesn't stay free.
struct Crowd(Arc<AtomicBool>, Vec<JoinHandle<()>>);

impl Crowd {
    fn hold(c: &Cluster, id: usize) -> Self {
        let mut crowd = Crowd(Arc::new(AtomicBool::new(false)), Vec::new());
        for _ in 0..80 {
            let (stop, addr) = (crowd.0.clone(), c.addrs[id].clone());
            crowd.1.push(std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let mut client = Client::connect(&addr);
                    while !stop.load(Ordering::SeqCst) && client.as_mut().is_some_and(|c| c.ask("get a").is_some()) {
                        sleep(Duration::from_millis(50));
                    }
                    sleep(Duration::from_millis(50));
                }
            }));
        }
        let start = Instant::now();
        while (0..5).any(|_| takes_a_client(c, id)) {
            assert!(start.elapsed() < PATIENCE, "N5: with 80 clients on it, node {id} still answers new ones");
            sleep(Duration::from_millis(20));
        }
        crowd
    }
}

impl Drop for Crowd {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        self.1.drain(..).for_each(|t| drop(t.join()));
    }
}

/// Whether node `id` answers `get a` on a new connection. If not, it must close it.
fn takes_a_client(c: &Cluster, id: usize) -> bool {
    let mut conn = TcpStream::connect(&c.addrs[id]).unwrap();
    conn.set_read_timeout(Some(PATIENCE)).unwrap();
    let _ = conn.write_all(b"get a\n");
    // An end or a reset, both are fine.
    match conn.read(&mut [0]) {
        Ok(n) => n > 0,
        Err(e) => {
            assert!(!matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut), "N5: neither answered nor closed");
            false
        }
    }
}

/// Says the line on a new connection, and again whenever it is closed.
fn insist(c: &Cluster, id: usize, line: &str) -> String {
    let start = Instant::now();
    loop {
        let answer = c.ask(id, line);
        assert!(start.elapsed() < FIVE, "F4: {line:?} was kept out for {:?}", start.elapsed());
        match answer {
            Some(answer) => return answer,
            None => sleep(Duration::from_millis(20)),
        }
    }
}

fn a_full_node_lets_a_switch_in(name: &str, alone: bool) {
    let mut c = Cluster::start(name, Program::Test("test-a"));
    Writer::new(&c).write("put a 1");
    if alone {
        c.kill(0);
        c.kill(1);
    }
    let _crowd = Crowd::hold(&c, 2);
    assert_eq!(insist(&c, 2, "flag test-a on"), "ok");
    // On a busy machine one of the clients can lose its place, and then this one may get it. Not often.
    let answered: Vec<usize> = (0..3).map(|_| (0..10).filter(|_| takes_a_client(&c, 2)).count()).collect();
    assert!(answered.iter().any(|n| *n <= 2), "N5: a full node answered `get a` {answered:?} times out of 10");
    // Added: looking, a mistake and switching off get in as well, and a switch that got in did switch.
    for (line, answer) in [("flags", "test-a=on"), ("flag tset-a off", "error"), ("flag test-a off", "ok"), ("flags", "test-a=off")] {
        assert_eq!(insist(&c, 2, line), answer, "{line:?}");
    }
}

// Criterion 10.
// rule: F4 v1, N5 v2
#[test]
fn f4_a_full_node_lets_a_switch_in_and_nothing_else() {
    a_full_node_lets_a_switch_in("full", false);
}

// Criterion 10, its last sentence.
// rule: F4 v1, N5 v2
#[test]
fn f4_so_does_a_full_node_without_a_majority() {
    a_full_node_lets_a_switch_in("full-alone", true);
}
