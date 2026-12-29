//! End to end: three real node processes that talk over TCP. One is killed with `kill -9`
//! in the middle of writes and started again. Rules N1 to N4.
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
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
