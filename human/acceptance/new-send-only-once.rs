//! > HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
//! > Normally a person checks these tests against the criteria. No person did.
//!
//! Hidden tests for change 18, criteria 4 to 6: nodes with the new program and nodes with the one from
//! before work together. They run once, before the merge, and the result is kept. After that there is
//! no older program to look after, so this file doesn't join the others on `main`.
//!
//! `MINIKV_OLDER` is the full path of `minikv`, built from the commit that is named above the criteria in
//! `human/changes/0018-settle-new-send.md`. Run it with `--nocapture` to see what happened.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

const FIVE: Duration = Duration::from_secs(5);
/// Where the criteria name no time. Only so that a test ends.
const PATIENCE: Duration = Duration::from_secs(30);

/// The tests run one after the other, so that they don't slow each other down.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, PartialEq)]
enum Program {
    Older,
    New,
}

fn older() -> PathBuf {
    let path = std::env::var_os("MINIKV_OLDER").expect("MINIKV_OLDER is not set. It must be the full path of the minikv from before this change");
    let path = PathBuf::from(path);
    assert!(path.is_absolute() && path.is_file(), "MINIKV_OLDER is {path:?}, and that is no full path of a program");
    path
}

struct Cluster {
    dir: PathBuf,
    addrs: Vec<String>,
    programs: [Program; 3],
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
    fn start(name: &str, programs: [Program; 3]) -> Self {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("minikv-replaced-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = Cluster { dir, addrs: ports(), programs, nodes: vec![None, None, None], _turn: turn };
        (0..3).for_each(|id| c.up(id));
        (0..3).for_each(|id| c.answers(id));
        c
    }
    fn up(&mut self, id: usize) {
        let (folder, number, addrs) = (self.dir.join(id.to_string()), id.to_string(), self.addrs.join(","));
        let program = match self.programs[id] {
            Program::New => PathBuf::from(env!("CARGO_BIN_EXE_minikv")),
            Program::Older => older(),
        };
        let mut command = Command::new(program);
        command.arg(folder).args(["node", &number, &addrs]);
        let stderr = std::fs::File::options().create(true).append(true).open(self.dir.join(format!("{id}.err"))).unwrap();
        self.nodes[id] = Some(command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).spawn().unwrap());
    }
    /// `kill -9`
    fn kill(&mut self, id: usize) {
        let mut child = self.nodes[id].take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
    /// `kill -9`, and right away started again on its folder with this program.
    fn replace(&mut self, id: usize, program: Program) {
        self.kill(id);
        self.programs[id] = program;
        self.up(id);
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
    fn all_have(&self, want: &[(String, String)], since: Instant, within: Duration) {
        std::thread::scope(|s| (0..3).for_each(|id| drop(s.spawn(move || self.has(id, want, since, within)))));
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
    /// Sends the line until it gets `ok`. Returns the node that said it, and how long it took.
    fn write(&mut self, line: &str, within: Duration) -> (usize, Duration) {
        let start = Instant::now();
        loop {
            if self.conn.is_none() {
                self.conn = Client::connect(&self.addrs[self.at]);
            }
            let answer = self.conn.as_mut().and_then(|conn| conn.ask(line));
            let took = start.elapsed();
            assert!(took < within, "N3: {line:?} was not taken within {within:?}");
            if answer.is_some_and(|a| a.starts_with("ok ")) {
                return (self.at, took);
            }
            self.conn = None;
            self.at = (self.at + 1) % 3;
            sleep(Duration::from_millis(10));
        }
    }
}

// Criterion 4, one after the other. `order` says which node goes next, given the one that leads.
fn replaced_one_after_the_other(name: &str, new_send: bool, order: fn(usize, usize) -> usize) {
    let mut c = Cluster::start(name, [Program::Older; 3]);
    (0..3).for_each(|id| c.expect(id, "flags", "new-send=off"));
    if new_send {
        (0..3).for_each(|id| c.expect(id, "flag new-send on", "ok"));
        (0..3).for_each(|id| c.expect(id, "flags", "new-send=on"));
    }
    let want: Vec<(String, String)> = (1..=1000).map(|i| (format!("k{i}"), i.to_string())).collect();
    let mut writer = Writer::new(&c);
    let (written, leads) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let mut end = Instant::now();
    std::thread::scope(|s| {
        let client = s.spawn(|| {
            let mut slowest = Duration::ZERO;
            for (key, value) in &want {
                let (leader, took) = writer.write(&format!("put {key} {value}"), FIVE);
                slowest = slowest.max(took);
                leads.store(leader, Ordering::SeqCst);
                written.fetch_add(1, Ordering::SeqCst);
            }
            (Instant::now(), slowest)
        });
        // The client goes on while a node is replaced.
        let mut older = vec![0, 1, 2];
        for (turn, after) in [250, 500, 750].into_iter().enumerate() {
            while written.load(Ordering::SeqCst) < after && !client.is_finished() {
                sleep(Duration::from_millis(1));
            }
            let mut id = order(turn, leads.load(Ordering::SeqCst));
            while !older.contains(&id) {
                id = (id + 1) % 3;
            }
            older.retain(|other| *other != id);
            println!("{name}: node {id} replaced after {} writes", written.load(Ordering::SeqCst));
            c.replace(id, Program::New);
        }
        let slowest;
        (end, slowest) = client.join().unwrap();
        println!("{name}: the slowest write took {slowest:?}");
    });
    c.all_have(&want, end, FIVE);
    println!("{name}: every node had everything {:?} after the last write", end.elapsed());
    // Now it is the new program everywhere, and nobody died on the way.
    (0..3).for_each(|id| c.expect(id, "flags", "none"));
    assert_eq!(c.running(), 3, "a node stopped");
}

// Criterion 4, first half. Whoever leads goes first.
// rule: N7 v1, N1 v1, N3 v1
#[test]
fn n7_replaced_one_after_the_other() {
    replaced_one_after_the_other("forward", false, |_, leader| leader);
}

// Criterion 4, "the same holds". A follower goes first, and the leader last.
// rule: N7 v1, N1 v1, N3 v1
#[test]
fn n7_replaced_one_after_the_other_with_new_send_on() {
    replaced_one_after_the_other("forward-on", true, |_, leader| (leader + 1) % 3);
}

/// Criterion 5: five times. If only one of the two programs led by then, it goes on for a while,
/// because the criterion is about whoever leads.
fn halfway(name: &str, programs: [Program; 3]) {
    let mut c = Cluster::start(name, programs);
    for (id, program) in programs.into_iter().enumerate() {
        c.expect(id, "flags", if program == Program::Older { "new-send=off" } else { "none" });
    }
    let mut writer = Writer::new(&c);
    let (mut leader, _) = writer.write("put start 0", PATIENCE);
    let (mut want, mut led) = (vec![("start".to_string(), "0".to_string())], Vec::new());
    for round in 0..25 {
        if round >= 5 && led.contains(&Program::Older) && led.contains(&Program::New) {
            break;
        }
        led.push(programs[leader]);
        c.replace(leader, programs[leader]);
        for i in 0..50 {
            let (key, value) = (format!("k{round}-{i}"), format!("v{i}"));
            (leader, _) = writer.write(&format!("put {key} {value}"), FIVE);
            want.push((key, value));
        }
        // Added: neither program takes a time, whoever leads (N6).
        c.answers(leader);
        c.expect(leader, "put session anna ttl 1800", "error");
    }
    println!("{name}: killed while it led: {led:?}");
    // The criterion names no time for this.
    c.all_have(&want, Instant::now(), PATIENCE);
    (0..3).for_each(|id| c.expect(id, "get session", "none"));
    assert_eq!(c.running(), 3, "a node stopped");
}

// Criterion 5.
// rule: N7 v1, N1 v1, N3 v1, N6 v1
#[test]
fn n7_halfway_with_one_older_node() {
    halfway("one-older", [Program::Older, Program::New, Program::New]);
}

// Criterion 5, its last sentence.
// rule: N7 v1, N1 v1, N3 v1, N6 v1
#[test]
fn n7_halfway_with_two_older_nodes() {
    halfway("two-older", [Program::Older, Program::New, Program::Older]);
}

// Criterion 6.
// rule: N7 v1, N1 v1, N3 v1, N6 v1
#[test]
fn n7_the_way_back() {
    let mut c = Cluster::start("back", [Program::New; 3]);
    let no_times = |c: &Cluster| {
        for id in 0..3 {
            c.expect(id, "put session anna ttl 1800", "error");
            c.expect(id, "get session", "none");
        }
    };
    let mut writer = Writer::new(&c);
    writer.write("put milk 2", PATIENCE);
    (0..3).for_each(|id| c.expect(id, "flags", "none"));
    no_times(&c);
    let mut want = vec![("milk".to_string(), "2".to_string())];
    for id in 0..3 {
        c.replace(id, Program::Older);
        writer.write(&format!("put after{id} {id}"), FIVE);
        want.push((format!("after{id}"), id.to_string()));
        c.answers(id);
    }
    c.all_have(&want, Instant::now(), FIVE);
    (0..3).for_each(|id| c.expect(id, "flags", "new-send=off"));
    no_times(&c);
    // Added: whatever got in by mistake would show once it is applied everywhere.
    writer.write("put end 1", FIVE);
    c.all_have(&[("end".to_string(), "1".to_string())], Instant::now(), FIVE);
    (0..3).for_each(|id| c.expect(id, "get session", "none"));
    assert_eq!(c.running(), 3, "a node stopped");
}
