//! End to end: three real node processes that talk over TCP. One is killed with `kill -9`
//! in the middle of writes and started again. Rules N1 to N5.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Cluster {
    dir: PathBuf,
    addrs: Vec<String>,
    nodes: Vec<Option<Child>>,
}

impl Cluster {
    fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-nodes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Take free ports, all at once so that they differ, then let the nodes have them.
        let held: Vec<TcpListener> = (0..3).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
        let addrs = held.iter().map(|l| l.local_addr().unwrap().to_string()).collect();
        drop(held);
        let mut c = Cluster { dir, addrs, nodes: vec![None, None, None] };
        (0..3).for_each(|i| c.up(i));
        c
    }
    fn up(&mut self, id: usize) {
        let child = Command::new(env!("CARGO_BIN_EXE_minikv"))
            .args([self.dir.join(id.to_string()).to_str().unwrap(), "node", &id.to_string(), &self.addrs.join(",")])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        self.nodes[id] = Some(child);
    }
    fn kill(&mut self, id: usize) {
        let mut child = self.nodes[id].take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
    /// One question on a new connection. `None` if the node is down or doesn't answer.
    fn ask(&self, id: usize, line: &str) -> Option<String> {
        let mut conn = TcpStream::connect(&self.addrs[id]).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        writeln!(conn, "{line}").ok()?;
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).ok()?;
        (!answer.is_empty()).then(|| answer.trim_end().to_string())
    }
    fn status(&self, id: usize) -> Option<(String, Vec<u64>)> {
        let s = self.ask(id, "status")?;
        let mut words = s.split(' ');
        Some((words.next()?.into(), words.map(|w| w.parse().unwrap()).collect()))
    }
    /// Writes to whichever node leads, for up to `within`.
    fn write(&self, line: &str, within: Duration) -> (usize, u64) {
        let start = Instant::now();
        loop {
            for id in 0..3 {
                if let Some(index) = self.ask(id, line).and_then(|a| a.strip_prefix("ok ").map(|n| n.parse().unwrap())) {
                    return (id, index);
                }
            }
            assert!(start.elapsed() < within, "N3: no node took {line:?} within {within:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Waits until every node has applied `index`.
    fn settled(&self, index: u64) {
        let start = Instant::now();
        while !(0..3).all(|id| self.status(id).is_some_and(|(_, n)| n[2] >= index)) {
            assert!(start.elapsed() < Duration::from_secs(10), "N2: the nodes never caught up to {index}");
            std::thread::sleep(Duration::from_millis(20));
        }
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

const FIRST: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(5);

// rule: N1 v1, N2 v1, N3 v1
#[test]
fn n1_n2_no_acknowledged_write_is_lost_when_nodes_are_killed() {
    let mut c = Cluster::start("kill");
    let mut acked = Vec::new();
    c.write("put start 0", FIRST);
    for round in 0..6 {
        let mut leader = 0;
        for i in 0..15 {
            let (key, value) = (format!("k{round}-{i}"), format!("v{i}"));
            // The leader dies in the middle of the round, a follower in every other one.
            if i == 7 {
                let victim = if round % 2 == 0 { leader } else { (leader + 1) % 3 };
                // Kill it while a write is on its way.
                let mut conn = TcpStream::connect(&c.addrs[leader]).unwrap();
                writeln!(conn, "put limbo {round}").unwrap();
                c.kill(victim);
            }
            leader = c.write(&format!("put {key} {value}"), AGAIN).0;
            acked.push((key, value));
        }
        (0..3).filter(|i| c.nodes[*i].is_none()).collect::<Vec<_>>().into_iter().for_each(|i| c.up(i));
    }
    let (_, last) = c.write("del start", AGAIN);
    c.settled(last);
    for id in 0..3 {
        assert_eq!(c.ask(id, "get start").as_deref(), Some("none"));
        for (key, value) in &acked {
            assert_eq!(c.ask(id, &format!("get {key}")), Some(format!("value {value}")), "N1: node {id} lost {key}");
        }
    }
}

// rule: N1 v1, N2 v1
#[test]
fn n1_every_node_restarts_at_once() {
    let mut c = Cluster::start("restart");
    let (_, last) = c.write("put a 1", FIRST);
    let last = (0..20).fold(last, |_, i| c.write(&format!("put n {i}"), AGAIN).1);
    (0..3).for_each(|i| c.kill(i));
    (0..3).for_each(|i| c.up(i));
    let (_, index) = c.write("put b 2", FIRST);
    assert!(index > last, "N2: index {index} came after {last}");
    c.settled(index);
    for id in 0..3 {
        assert_eq!(c.ask(id, "get n").as_deref(), Some("value 19"));
        assert_eq!(c.ask(id, "get a").as_deref(), Some("value 1"));
    }
}

// rule: N4 v1
#[test]
fn n4_bad_input_stops_nothing() {
    let c = Cluster::start("bad");
    c.write("put a 1", FIRST);
    for id in 0..3 {
        for junk in [&b"\xFF\xFE\x00\x01\x02 garbage \x00\n"[..], b"", b"put\n", &[0xFF; 5000], b"GET / HTTP/1.1\r\n\r\n"] {
            let mut conn = TcpStream::connect(&c.addrs[id]).unwrap();
            let _ = conn.write_all(junk);
        }
        assert_eq!(c.ask(id, "nonsense").as_deref(), Some("error"));
        assert_eq!(c.ask(id, "put onlykey").as_deref(), Some("error"));
    }
    let (_, last) = c.write("put b 2", AGAIN);
    c.settled(last);
    assert!((0..3).all(|id| c.ask(id, "get b").as_deref() == Some("value 2")));
}

// rule: N1 v1, N3 v1
#[test]
fn n3_a_minority_does_not_say_ok() {
    let mut c = Cluster::start("minority");
    c.write("put a 1", FIRST);
    c.kill(0);
    c.kill(1);
    std::thread::sleep(Duration::from_millis(400));
    for _ in 0..5 {
        let answer = c.ask(2, "put b 2");
        assert!(answer.as_deref().is_none_or(|a| a == "retry"), "one node of three answered {answer:?}");
    }
    c.up(0);
    c.write("put c 3", AGAIN);
}

// rule: N5 v1
#[test]
fn n5_a_plain_store_is_refused_and_stays_as_it_was() {
    let dir = std::env::temp_dir().join(format!("minikv-plain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_minikv")).arg(&dir).args(args).output().unwrap();
    assert!(run(&["put", "a", "1"]).status.success());
    assert_eq!(run(&["node", "0", "127.0.0.1:0,127.0.0.1:1,127.0.0.1:2"]).status.code(), Some(3));
    let put = run(&["put", "b", "2"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(put.status.success(), "N5: the store is locked now: {put:?}");
}

// rule: N5 v1
#[test]
fn n5_connections_beyond_the_limit_are_closed_and_idle_ones_end() {
    let c = Cluster::start("limits");
    c.write("put a 1", FIRST);
    let many: Vec<TcpStream> = (0..200).filter_map(|_| TcpStream::connect(&c.addrs[0]).ok()).collect();
    std::thread::sleep(Duration::from_millis(300));
    let open = |s: &TcpStream| {
        s.set_nonblocking(true).unwrap();
        matches!(s.peek(&mut [0]), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock)
    };
    let still = many.iter().filter(|s| open(s)).count();
    assert!((1..=64).contains(&still), "N5: {still} of 200 connections are open");
    std::thread::sleep(Duration::from_secs(12));
    assert_eq!(many.iter().filter(|s| open(s)).count(), 0, "N5: idle connections stay open");
    assert_eq!(c.ask(0, "get a").as_deref(), Some("value 1"));
}

/// Clients that together hold every place of a node and keep sending `get a`. There are more of
/// them than places, and one that is closed comes back, so a free place doesn't stay free.
struct Crowd(Arc<AtomicBool>);

impl Crowd {
    fn hold(c: &Cluster, id: usize) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        for _ in 0..80 {
            let (stop, addr) = (stop.clone(), c.addrs[id].clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let mut client = Client::connect(&addr);
                    while !stop.load(Ordering::SeqCst) && client.as_mut().is_some_and(|c| c.ask("get a").is_some()) {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
        }
        let start = Instant::now();
        while (0..5).any(|_| c.ask(id, "get a").is_some()) {
            assert!(start.elapsed() < FIRST, "the clients never held every place");
            std::thread::sleep(Duration::from_millis(20));
        }
        Crowd(stop)
    }
}

impl Drop for Crowd {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// A client that keeps its connection.
struct Client(BufReader<TcpStream>);

impl Client {
    fn connect(addr: &str) -> Option<Self> {
        let conn = TcpStream::connect(addr).ok()?;
        conn.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        Some(Client(BufReader::new(conn)))
    }
    fn ask(&mut self, line: &str) -> Option<String> {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut answer = String::new();
        self.0.read_line(&mut answer).ok()?;
        (!answer.is_empty()).then(|| answer.trim_end().to_string())
    }
    fn write(&mut self, line: &str, within: Duration) {
        let start = Instant::now();
        while !self.ask(line).is_some_and(|a| a.starts_with("ok ")) {
            assert!(start.elapsed() < within, "N3: {:.20} was not taken within {within:?}", line);
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

// rule: N3 v1, N5 v1
#[test]
fn n5_a_node_comes_back_when_clients_hold_every_place() {
    comes_back("full", 0);
}

/// The same, while others connect, say nothing, and connect again as soon as they are closed.
// rule: N3 v1, N5 v1
#[test]
fn n5_a_node_comes_back_when_silent_connections_keep_coming() {
    comes_back("full-silent", 200);
}

fn comes_back(name: &str, silent: usize) {
    let mut c = Cluster::start(name);
    let (full, _) = c.write("put a 1", FIRST);
    let (back, third) = ((full + 1) % 3, (full + 2) % 3);
    let mut writer = Client::connect(&c.addrs[full]).unwrap();
    let crowd = Crowd::hold(&c, full);
    for _ in 0..silent {
        let (stop, addr) = (crowd.0.clone(), c.addrs[full].clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let _ = TcpStream::connect(&addr).and_then(|mut conn| conn.read(&mut [0]));
                std::thread::sleep(Duration::from_millis(5));
            }
        });
    }
    c.kill(back);
    // More than one message holds. To get the rest, the node has to answer the first one.
    for i in 0..8 {
        writer.write(&format!("put big{i} {}", "x".repeat(30_000)), AGAIN);
    }
    c.up(back);

    let start = Instant::now();
    writer.write("put b 2", AGAIN);
    while c.ask(back, "get b").as_deref() != Some("value 2") {
        assert!(start.elapsed() < AGAIN, "N5: the node that came back doesn't follow");
        std::thread::sleep(Duration::from_millis(20));
    }
    // Now it is one of the two that make the majority.
    c.kill(third);
    writer.write("put c 3", AGAIN);
}

// rule: N5 v1
#[test]
fn n5_one_more_client_than_places_is_closed_right_away() {
    let c = Cluster::start("more");
    let (full, _) = c.write("put a 1", FIRST);
    let _crowd = Crowd::hold(&c, full);
    for line in ["", "get a", "get a\n", "minikv-node 1 elsewhere:1,elsewhere:2\n"] {
        let start = Instant::now();
        let mut conn = TcpStream::connect(&c.addrs[full]).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let _ = conn.write_all(line.as_bytes());
        let mut answer = Vec::new();
        // An end or a reset, both are fine.
        let _ = conn.read_to_end(&mut answer);
        assert!(start.elapsed() < Duration::from_secs(1), "N5: {line:?} was open for {:?}", start.elapsed());
        assert_eq!(answer, b"", "N5: {line:?} got an answer");
    }
}

// rule: N5 v1
#[cfg(target_os = "linux")]
#[test]
fn n5_a_thousand_silent_connections_never_hold_many_more_than_the_limit() {
    let c = Cluster::start("silent");
    c.write("put a 1", FIRST);
    let port: u16 = c.addrs[0].rsplit(':').next().unwrap().parse().unwrap();
    // What the node holds, seen from its own side. One that waits to be accepted has no inode yet.
    let held = || {
        let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
        let rows = table.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>());
        rows.filter(|r| r[1].ends_with(&format!(":{port:04X}")) && r[3] != "0A" && r[9] != "0").count()
    };
    let id = c.nodes[0].as_ref().unwrap().id().to_string();
    let signal = |name: &str| assert!(Command::new("kill").args(["-s", name, &id]).status().unwrap().success());
    let (mut open, mut most) = (Vec::new(), 0);
    for i in 0..1000 {
        open.extend(TcpStream::connect(&c.addrs[0]));
        if i % 10 == 0 {
            // Counting takes a moment. A running node would swap connections meanwhile, and one place count twice.
            signal("STOP");
            most = most.max(held());
            signal("CONT");
        }
    }
    assert!(open.len() > 900, "only {} connections", open.len());
    assert!(most >= 50, "only {most} were held, so this shows nothing");
    assert!(most <= 72, "N5: {most} connections at once");
}
