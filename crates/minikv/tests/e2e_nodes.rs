//! End to end: three real node processes that talk over TCP. One is killed with `kill -9`
//! in the middle of writes and started again. Rules N1 to N5, and F1 to F8 for the flags.
//! Where a flag is needed, the nodes run `minikv-test-node`, because `minikv` has none.
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Builds the program with made-up flags. It is in another package, so cargo doesn't do it for us.
fn test_node() -> PathBuf {
    static BUILT: OnceLock<()> = OnceLock::new();
    BUILT.get_or_init(|| {
        let args = ["build", "-q", "--profile", "test", "-p", "testkit", "--bin", "minikv-test-node"];
        assert!(Command::new(env!("CARGO")).args(args).status().unwrap().success());
    });
    PathBuf::from(env!("CARGO_BIN_EXE_minikv")).with_file_name("minikv-test-node")
}

struct Cluster {
    /// Not `minikv` but the program with the flags `test-a` and `test-b`.
    with_flags: bool,
    dir: PathBuf,
    addrs: Vec<String>,
    nodes: Vec<Option<Child>>,
}

impl Cluster {
    fn start(name: &str) -> Self {
        Self::of(name, false)
    }
    fn with_flags(name: &str) -> Self {
        Self::of(name, true)
    }
    fn of(name: &str, with_flags: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("minikv-nodes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Take free ports, all at once so that they differ, then let the nodes have them.
        let held: Vec<TcpListener> = (0..3).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
        let addrs = held.iter().map(|l| l.local_addr().unwrap().to_string()).collect();
        drop(held);
        let mut c = Cluster { with_flags, dir, addrs, nodes: vec![None, None, None] };
        (0..3).for_each(|i| c.up(i));
        c
    }
    fn up(&mut self, id: usize) {
        // Not ours: a line in the middle of what the tests print could hide a failure from a script.
        let stderr = std::fs::File::options().create(true).append(true).open(self.stderr(id)).unwrap();
        self.up_with(id, stderr.into());
    }
    fn stderr(&self, id: usize) -> PathBuf {
        self.dir.join(format!("stderr{id}"))
    }
    fn up_with(&mut self, id: usize, stderr: Stdio) {
        let (dir, place, addrs) = (self.dir.join(id.to_string()), id.to_string(), self.addrs.join(","));
        let mut command = if self.with_flags { Command::new(test_node()) } else { Command::new(env!("CARGO_BIN_EXE_minikv")) };
        command.arg(dir);
        let child = if self.with_flags { command.args([&place, &addrs, "test-a,test-b"]) } else { command.args(["node", &place, &addrs]) }
            .stdin(Stdio::null())
            .stderr(stderr)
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
        if std::thread::panicking() {
            (0..3).for_each(|id| eprintln!("node {id}: {}", std::fs::read_to_string(self.stderr(id)).unwrap_or_default()));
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

/// All that a node says to these bytes until it closes the connection. `None` if it doesn't within 2 seconds.
fn until_closed(addr: &str, bytes: &[u8]) -> Option<String> {
    let mut conn = TcpStream::connect(addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let _ = conn.write_all(bytes);
    let (mut said, mut some) = (Vec::new(), [0; 512]);
    loop {
        match conn.read(&mut some) {
            Ok(n @ 1..) => said.extend(&some[..n]),
            Err(e) if e.kind() != std::io::ErrorKind::ConnectionReset => return None,
            _ => return Some(String::from_utf8(said).unwrap()),
        }
    }
}

/// A browser sends what a page tells it to any address that it reaches, and the page chooses the body.
// rule: N4 v1
#[test]
fn n4_a_web_page_writes_nothing() {
    let c = Cluster::start("web");
    let (leader, _) = c.write("put a 1", FIRST);
    let long = "x".repeat(3 << 19);
    for (method, path) in [("POST", "/"), ("GET", "/a?b=c"), ("POST", long.as_str())] {
        let request = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Length: 11\r\n\r\nput evil 1\n");
        let said = until_closed(&c.addrs[leader], request.as_bytes());
        assert_eq!(said.as_deref(), Some("error\n"), "N4: {method} with {} letters", path.len());
    }
    assert_eq!(c.ask(leader, "get evil").as_deref(), Some("none"));
}

// rule: N4 v1
#[test]
fn n4_a_client_that_starts_with_a_wrong_line_goes_on() {
    let c = Cluster::start("wrong-first");
    let (leader, _) = c.write("put a 1", FIRST);
    let long = format!("put a {}", "x".repeat(3 << 19));
    for first in ["nonsense", "", "GET milk", "GET / HTTP/x", "get /milk HTTP/1.1", &long] {
        let mut client = Client::connect(&c.addrs[leader]).unwrap();
        let shown = &first[..first.len().min(20)];
        assert_eq!(client.ask(first).as_deref(), Some("error"), "N4: {shown:?}");
        assert_eq!(client.ask("get a").as_deref(), Some("value 1"), "N4: after {shown:?}");
    }
    // A write like any other, and what comes after the first line may look like anything.
    let mut client = Client::connect(&c.addrs[leader]).unwrap();
    assert!(client.ask("put /milk HTTP/1.1").unwrap().starts_with("ok "));
    assert_eq!(client.ask("GET / HTTP/1.1").as_deref(), Some("error"));
    assert_eq!(client.ask("get /milk").as_deref(), Some("value HTTP/1.1"));
}

// rule: N5 v2
#[test]
fn n5_a_stranger_cannot_fill_stderr() {
    let c = Cluster::start("long-hello");
    c.write("put a 1", FIRST);
    let wrong = format!("minikv-node 1 {}\n", "\u{1}ü".repeat(100_000));
    assert_eq!(until_closed(&c.addrs[0], wrong.as_bytes()).as_deref(), Some(""));
    let start = Instant::now();
    let said = loop {
        let said = std::fs::read_to_string(c.stderr(0)).unwrap();
        if said.ends_with('\n') {
            break said;
        }
        assert!(start.elapsed() < AGAIN, "N5: nothing on stderr");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(said.contains("different list of addresses: \\u{1}ü"), "N5: {:.300}", said);
    assert!(said.len() < 400, "N5: {} bytes", said.len());
}

// rule: N4 v1, N5 v2
#[test]
fn n5_a_wrong_hello_never_waits_for_stderr() {
    let mut c = Cluster::start("hello-stuck");
    c.kill(0);
    // A pipe that is full from the start, because nobody reads the other end.
    let (_nobody, full) = std::io::pipe().unwrap();
    let mut filler = full.try_clone().unwrap();
    std::thread::spawn(move || filler.write_all(&[0; 1 << 21]));
    c.up_with(0, full.into());
    let start = Instant::now();
    while c.status(0).is_none() {
        assert!(start.elapsed() < FIRST, "the node never came up");
    }
    assert_eq!(until_closed(&c.addrs[0], b"minikv-node 1 elsewhere\n").as_deref(), Some(""), "N5: the connection waits");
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

/// A node was down while the others took more than one message can carry. When it is back it has to get
/// all of it, because it is needed for the majority as soon as another one goes.
// rule: N1 v1, N3 v1
#[test]
fn n3_a_node_that_missed_more_than_a_message_holds_catches_up() {
    let mut c = Cluster::start("behind");
    let (leader, _) = c.write("put a 1", FIRST);
    let (back, third) = ((leader + 1) % 3, (leader + 2) % 3);
    c.kill(back);
    for i in 0..40 {
        c.write(&format!("put big{i} {}", "x".repeat(30_000)), AGAIN);
    }
    c.up(back);
    c.awake(back);
    c.kill(third);
    c.write("put b 2", AGAIN);
    c.soon(back, "get b", "value 2");
    assert_eq!(c.ask(back, "get big39").map(|a| a.len()), Some("value ".len() + 30_000));
}

// rule: N5 v2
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

// rule: N5 v2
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

/// The time is for the whole line. If it started again with each byte, a few dozen clients that send
/// one now and then would keep everybody else out.
// rule: N5 v2
#[test]
fn n5_a_client_that_sends_a_line_byte_by_byte_is_closed() {
    let c = Cluster::start("drip");
    c.awake(0);
    let mut client = Client::connect(&c.addrs[0]).unwrap();
    assert_eq!(client.ask("get a").as_deref(), Some("none"));
    let (start, conn) = (Instant::now(), client.0.get_mut());
    conn.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    // An end or a reset, both mean closed. An answer doesn't: the connection is still there.
    loop {
        let after = start.elapsed();
        assert!(after < Duration::from_secs(13), "N5: no complete line for {after:?}, and still open");
        let closed = conn.write_all(b"x").is_err()
            || match conn.read(&mut [0; 64]) {
                Ok(n) => n == 0,
                // A signal can interrupt a read, also one that is meant for another test.
                Err(e) => !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted),
            };
        if closed {
            assert!(start.elapsed() > Duration::from_secs(8), "N5: closed after {after:?} already");
            return;
        }
    }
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

// rule: N3 v1, N5 v2
#[test]
fn n5_a_node_comes_back_when_clients_hold_every_place() {
    comes_back("full", 0, "");
}

/// The same, while others connect, say nothing, and connect again as soon as they are closed.
// rule: N3 v1, N5 v2
#[test]
fn n5_a_node_comes_back_when_silent_connections_keep_coming() {
    comes_back("full-silent", 200, "");
}

/// The same, while others keep asking for the flags, which a full node has to answer too.
// rule: N3 v1, N5 v2
#[test]
fn n5_a_node_comes_back_when_everybody_asks_for_flags() {
    comes_back("full-flags", 200, "flags\n");
}

/// `others` connections come and go. Each says `line`.
fn comes_back(name: &str, others: usize, line: &'static str) {
    let mut c = Cluster::start(name);
    let (full, _) = c.write("put a 1", FIRST);
    let (back, third) = ((full + 1) % 3, (full + 2) % 3);
    let mut writer = Client::connect(&c.addrs[full]).unwrap();
    let crowd = Crowd::hold(&c, full);
    for _ in 0..others {
        let (stop, addr) = (crowd.0.clone(), c.addrs[full].clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let _ = TcpStream::connect(&addr).and_then(|mut conn| {
                    conn.write_all(line.as_bytes())?;
                    conn.read_to_end(&mut Vec::new())
                });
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

// rule: N5 v2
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

// rule: N5 v2
#[cfg(target_os = "linux")]
#[test]
fn n5_a_thousand_silent_connections_never_hold_many_more_than_the_limit() {
    let c = Cluster::start("silent");
    c.write("put a 1", FIRST);
    let port: u16 = c.addrs[0].rsplit(':').next().unwrap().parse().unwrap();
    // What the node holds, seen from its own side. One that waits to be accepted has no inode yet.
    // Reading the table takes several calls. If other tests open or close connections meanwhile, a row can come twice, so count inodes.
    let held = || {
        let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
        let rows = table.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>());
        rows.filter(|r| r[1].ends_with(&format!(":{port:04X}")) && r[3] != "0A" && r[9] != "0").map(|r| r[9]).collect::<HashSet<_>>().len()
    };
    let id = c.nodes[0].as_ref().unwrap().id().to_string();
    let signal = |name: &str| assert!(Command::new("kill").args(["-s", name, &id]).status().unwrap().success());
    // `kill` comes back before the last thread of the node stands still.
    let stopped = || {
        let still = |task: std::io::Result<std::fs::DirEntry>| {
            let stat = std::fs::read_to_string(task.unwrap().path().join("stat")).unwrap_or_default();
            // The state is the first letter behind the name, which stands in brackets. A thread that just ended has no file any more.
            stat.rsplit_once(") ").is_none_or(|(_, rest)| rest.starts_with(['T', 'Z', 'X']))
        };
        while !std::fs::read_dir(format!("/proc/{id}/task")).unwrap().all(still) {
            std::thread::yield_now();
        }
    };
    let (mut open, mut most) = (Vec::new(), 0);
    for i in 0..1000 {
        open.extend(TcpStream::connect(&c.addrs[0]));
        if i % 10 == 0 {
            // Counting takes a moment. A running node would swap connections meanwhile, and one place count twice.
            signal("STOP");
            stopped();
            most = most.max(held());
            signal("CONT");
        }
    }
    assert!(open.len() > 900, "only {} connections", open.len());
    assert!(most >= 50, "only {most} were held, so this shows nothing");
    assert!(most <= 72, "N5: {most} connections at once");
}

impl Cluster {
    /// Asks a node that is up. The answer has to come within a second (F4).
    fn flag(&self, id: usize, line: &str) -> String {
        let start = Instant::now();
        let answer = self.ask(id, line).unwrap_or_else(|| panic!("F4: no answer to {line:?}"));
        assert!(start.elapsed() < Duration::from_secs(1), "F4: {line:?} took {:?}", start.elapsed());
        answer
    }
    /// Waits until node `id` answers, after a start.
    fn awake(&self, id: usize) {
        let start = Instant::now();
        while self.ask(id, "status").is_none() {
            assert!(start.elapsed() < FIRST, "node {id} doesn't answer");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Waits until node `id` answers `line` with `want`.
    fn soon(&self, id: usize, line: &str, want: &str) {
        let start = Instant::now();
        while self.ask(id, line).as_deref() != Some(want) {
            assert!(start.elapsed() < AGAIN, "node {id} says {:?} to {line:?}, not {want:?}", self.ask(id, line));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The first flag is settled and gone, and its name with it.
// rule: F5 v2, F7 v1
#[test]
fn f5_minikv_has_no_flag() {
    let c = Cluster::start("no-flag");
    for id in 0..3 {
        c.awake(id);
        for (line, answer) in [("flags", "none"), ("flag new-send on", "error"), ("flag new-send off", "error"), ("flag test-a on", "error"), ("flags", "none")] {
            assert_eq!(c.flag(id, line), answer, "F5, F7: {line:?}");
        }
    }
}

// rule: F1 v1, F2 v1, F5 v2
#[test]
fn f2_a_flag_is_switched_on_one_node_only() {
    let c = Cluster::with_flags("flag-one");
    (0..3).for_each(|id| c.awake(id));
    assert!((0..3).all(|id| c.flag(id, "flags") == "test-a=off test-b=off"), "F1");
    for state in ["on", "on", "off", "off", "on"] {
        assert_eq!(c.flag(2, &format!("flag test-b {state}")), "ok");
        assert_eq!(c.flag(2, "flags"), format!("test-a=off test-b={state}"), "F2: only this one");
        assert!((0..2).all(|id| c.flag(id, "flags") == "test-a=off test-b=off"), "F2: another node was switched too");
    }
}

/// The example of the brief.
// rule: F3 v1, F6 v1
#[test]
fn f6_the_leader_is_switched_off_in_the_middle_of_a_thousand_writes() {
    let c = Cluster::with_flags("flag-thousand");
    let (mut leader, _) = c.write("put a 1", FIRST);
    assert_eq!(c.flag(leader, "flag test-a on"), "ok");
    let mut client = Client::connect(&c.addrs[leader]).unwrap();
    for i in 1..=1000 {
        if i == 500 {
            assert_eq!(c.flag(leader, "flag test-a off"), "ok");
        }
        let line = format!("put k{i} {i}");
        if !client.ask(&line).is_some_and(|a| a.starts_with("ok ")) {
            leader = c.write(&line, AGAIN).0;
            client = Client::connect(&c.addrs[leader]).unwrap();
        }
    }
    (0..3).for_each(|id| c.soon(id, "get k1000", "value 1000"));
    for addr in &c.addrs {
        let mut client = Client::connect(addr).unwrap();
        for i in 1..=1000 {
            assert_eq!(client.ask(&format!("get k{i}")), Some(format!("value {i}")), "F6: node {addr}");
        }
    }
}

/// The flag of every node goes on and off all the time, while nodes are killed and come back.
// rule: F6 v1, N1 v1, N2 v1, N3 v1
#[test]
fn f6_flags_that_never_stand_still_lose_nothing() {
    let mut c = Cluster::with_flags("flag-flapping");
    c.write("put start 0", FIRST);
    let stop = Arc::new(AtomicBool::new(false));
    let switches: [Arc<AtomicUsize>; 3] = Default::default();
    let flapping = |id: usize| {
        let (stop, addr, switches) = (stop.clone(), c.addrs[id].clone(), switches[id].clone());
        std::thread::spawn(move || {
            let mut client = None;
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(3));
                let line = if switches.load(Ordering::SeqCst) % 2 == 0 { "flag test-a on" } else { "flag test-a off" };
                match client.as_mut().and_then(|c: &mut Client| c.ask(line)) {
                    Some(answer) => {
                        assert_eq!(answer, "ok");
                        switches.fetch_add(1, Ordering::SeqCst);
                    }
                    None => client = Client::connect(&addr),
                }
            }
        })
    };
    let flapping: Vec<_> = (0..3).map(flapping).collect();
    // At least 200 writes, and on a slow machine as many as it takes until every node was switched 100 times.
    let enough = || switches.iter().all(|s| s.load(Ordering::SeqCst) > 100);
    let start = Instant::now();
    let mut writes = 0;
    while writes < 200 || !enough() {
        assert!(start.elapsed() < Duration::from_secs(60), "only {switches:?} switches in a minute");
        let i = writes;
        writes += 1;
        let (leader, _) = c.write(&format!("put k{i} {i}"), AGAIN);
        if i % 50 == 25 {
            let victim = if i % 100 == 25 { leader } else { (leader + 1) % 3 };
            c.kill(victim);
            c.write(&format!("put without {i}"), AGAIN);
            c.up(victim);
        }
    }
    stop.store(true, Ordering::SeqCst);
    flapping.into_iter().for_each(|t| t.join().unwrap());
    let (_, last) = c.write("del start", AGAIN);
    c.settled(last);
    for id in 0..3 {
        for i in 0..writes {
            assert_eq!(c.ask(id, &format!("get k{i}")), Some(format!("value {i}")), "N1: node {id}");
        }
    }
}

// rule: F2 v1, F4 v1
#[test]
fn f4_a_node_without_a_majority_is_switched_at_once() {
    let mut c = Cluster::with_flags("flag-alone");
    c.write("put a 1", FIRST);
    c.awake(2);
    assert_eq!(c.flag(2, "flag test-a on"), "ok");
    c.kill(0);
    c.kill(1);
    assert_eq!(c.flag(2, "flag test-a off"), "ok");
    assert_eq!(c.flag(2, "flags"), "test-a=off test-b=off");
    // By now it asks for votes in vain, if it didn't lead before.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(c.flag(2, "flag test-a on"), "ok");
    assert_eq!(c.flag(2, "flags"), "test-a=on test-b=off");
}

// rule: F4 v1
#[test]
fn f4_a_leader_under_load_is_switched_at_once() {
    let c = Cluster::with_flags("flag-load");
    let (leader, _) = c.write("put a 1", FIRST);
    let stop = AtomicBool::new(false);
    let answers: Vec<_> = std::thread::scope(|s| {
        for i in 0..50 {
            let (stop, addr) = (&stop, &c.addrs[leader]);
            s.spawn(move || {
                let line = format!("put big{i} {}", "x".repeat(30_000));
                let mut client = Client::connect(addr);
                while !stop.load(Ordering::SeqCst) && client.as_mut().is_some_and(|c| c.ask(&line).is_some()) {}
            });
        }
        std::thread::sleep(Duration::from_millis(300));
        let ask = |i| {
            std::thread::sleep(Duration::from_millis(20));
            let start = Instant::now();
            (c.ask(leader, if i % 2 == 0 { "flag test-a on" } else { "flag test-a off" }), start.elapsed())
        };
        let answers = (0..40).map(ask).collect();
        stop.store(true, Ordering::SeqCst);
        answers
    });
    for (answer, took) in answers {
        assert_eq!(answer.as_deref(), Some("ok"));
        assert!(took < Duration::from_secs(1), "F4: it took {took:?}");
    }
}

// rule: F1 v1, F6 v1
#[test]
fn f1_a_restart_switches_off_and_keeps_the_writes() {
    let mut c = Cluster::with_flags("flag-restart");
    c.write("put a 1", FIRST);
    c.awake(2);
    assert_eq!(c.flag(2, "flag test-a on"), "ok");
    c.write("put milk 2", AGAIN);
    c.kill(2);
    c.up(2);
    c.awake(2);
    assert_eq!(c.flag(2, "flags"), "test-a=off test-b=off");
    c.soon(2, "get milk", "value 2");
}

// rule: F7 v1, N4 v1
#[test]
fn f7_a_wrong_line_gets_error_and_switches_nothing() {
    let c = Cluster::with_flags("flag-typo");
    c.awake(2);
    let mut client = Client::connect(&c.addrs[2]).unwrap();
    for state in ["on", "off"] {
        assert_eq!(client.ask(&format!("flag test-a {state}")).as_deref(), Some("ok"));
        for line in [
            &b"flag tset-a off"[..], b"flag tset-a on", b"flag test-a of", b"flag test-a", b"flag", b"flag ", b"flags ", b"flags test-a",
            b"flagrant", b"flag test-a ON", b"flag test-a on ", b"flag test-a off off", b"flag  test-a on", b"flag test-a  on", b" flags",
            b"flag \xFF\xFE on", b"flag new-send on",
        ] {
            client.0.get_mut().write_all(line).unwrap();
            assert_eq!(client.ask("").as_deref(), Some("error"), "F7: {}", line.escape_ascii());
            assert_eq!(client.ask("flags"), Some(format!("test-a={state} test-b=off")), "F7: after {}", line.escape_ascii());
        }
    }
}

// rule: F4 v1, F7 v1, N5 v2
#[test]
fn n5_a_full_node_still_answers_what_starts_with_flag() {
    let mut c = Cluster::with_flags("flag-full");
    c.awake(2);
    let _crowd = Crowd::hold(&c, 2);
    let within = |c: &Cluster, line: &str| {
        let start = Instant::now();
        loop {
            if let Some(answer) = c.ask(2, line) {
                return answer;
            }
            assert!(start.elapsed() < AGAIN, "F4: nobody got in with {line:?}");
        }
    };
    for _ in 0..5 {
        assert_eq!(within(&c, "flag test-a on"), "ok");
        assert_eq!(within(&c, "flags"), "test-a=on test-b=off");
        assert_eq!(within(&c, "flag test-a of"), "error");
        assert_eq!(within(&c, "flag test-a off"), "ok");
    }
    // The same without a majority. Its answers don't depend on the others.
    c.kill(0);
    c.kill(1);
    assert_eq!(within(&c, "flag test-a on"), "ok");
    assert_eq!(within(&c, "flags"), "test-a=on test-b=off");
    // One answer, then it is closed, whatever comes next.
    let (mut answered, start) = (0, Instant::now());
    while answered < 5 {
        assert!(start.elapsed() < FIRST, "F4: nobody got in");
        let Some(mut client) = Client::connect(&c.addrs[2]) else { continue };
        if client.ask("flags").is_some() {
            answered += 1;
            assert_eq!(client.ask("flags"), None, "N5: the connection stays open");
        }
    }
    assert!((0..5).all(|_| c.ask(2, "get a").is_none()), "N5: a client beyond the limit was served");
}

// rule: F8 v1
#[test]
fn f8_stderr_says_what_was_switched() {
    let c = Cluster::with_flags("flag-record");
    c.awake(2);
    let lines = || {
        let all = std::fs::read_to_string(c.stderr(2)).unwrap();
        all.lines().filter(|l| l.contains("test-a")).map(String::from).collect::<Vec<_>>()
    };
    let mut expected = 0;
    for (state, changes) in [("off", false), ("on", true), ("on", false), ("of", false), ("off", true), ("on", true)] {
        c.flag(2, &format!("flag test-a {state}"));
        expected += usize::from(changes);
        let lines = lines();
        assert_eq!(lines.len(), expected, "F8: after {state}: {lines:?}");
        assert!(!changes || lines.last().unwrap().split(' ').any(|w| w == state), "F8: after {state}: {lines:?}");
    }
}

/// A pipe that nobody reads takes no more lines at some point, and neither does a stopped terminal.
// rule: F4 v1, F8 v1
#[test]
fn f8_a_node_goes_on_when_nobody_reads_its_stderr() {
    let mut c = Cluster::with_flags("flag-stuck");
    c.awake(2);
    c.kill(2);
    c.up_with(2, Stdio::piped());
    c.awake(2);
    let mut client = Client::connect(&c.addrs[2]).unwrap();
    for i in 0..6000 {
        let start = Instant::now();
        let line = if i % 2 == 0 { "flag test-a on" } else { "flag test-a off" };
        assert_eq!(client.ask(line).as_deref(), Some("ok"), "F4: at switch {i}");
        assert!(start.elapsed() < Duration::from_secs(1), "F4: switch {i} took {:?}", start.elapsed());
    }
    let (_, last) = c.write("put a 1", AGAIN);
    c.settled(last);
}

// rule: N6 v1
#[test]
fn n6_a_node_refuses_a_line_with_a_time() {
    let c = Cluster::start("times");
    let (leader, before) = c.write("put session bob", FIRST);
    for line in ["put session anna ttl 1800", "put session  ttl 5", "put session a b ttl 0", "put session anna ttl 99999999999999999999999"] {
        for id in 0..3 {
            assert_eq!(c.ask(id, line).as_deref(), Some("error"), "{line:?} on node {id}, and {leader} leads");
        }
    }
    let kept = ["see ttl below", "ttl 5", "anna TTL 5", "anna ttl  5", "anna ttl 5 ", "anna ttl", "anna ttl -5", "anna ttl 1.5"];
    let mut last = before;
    for (i, value) in kept.iter().enumerate() {
        last = c.write(&format!("put note{i} {value}"), AGAIN).1;
    }
    assert!(last >= before + kept.len() as u64);
    c.settled(last);
    for id in 0..3 {
        assert_eq!(c.ask(id, "get session").as_deref(), Some("value bob"));
        for (i, value) in kept.iter().enumerate() {
            assert_eq!(c.ask(id, &format!("get note{i}")), Some(format!("value {value}").trim_end().to_string()));
        }
    }
}

// rule: E3 v1, E4 v1
#[test]
fn e3_the_folder_of_a_node_can_be_counted_while_the_node_is_down() {
    let mut c = Cluster::start("count");
    c.write("put milk 2", FIRST);
    let (_, last) = c.write("put eggs 12", AGAIN);
    c.settled(last);
    let count = |c: &Cluster| Command::new(env!("CARGO_BIN_EXE_minikv")).arg(c.dir.join("1")).arg("count").output().unwrap();
    let refused = count(&c);
    assert_eq!((refused.status.code(), refused.stdout.len()), (Some(3), 0), "E4: the node is running");
    assert!(!refused.stderr.is_empty());
    c.kill(1);
    let out = count(&c);
    assert_eq!((out.status.code(), &out.stdout[..]), (Some(0), &b"2\n"[..]), "{out:?}");
    c.up(1);
    let (_, last) = c.write("put bread 1", AGAIN);
    c.settled(last);
    for (key, value) in [("milk", 2), ("eggs", 12), ("bread", 1)] {
        assert_eq!(c.ask(1, &format!("get {key}")), Some(format!("value {value}")), "E3: node 1, {key}");
    }
}

/// Ten writes that every node has, then node 2 is stopped. Returns its folder.
fn ten_writes_and_node_2_stopped(c: &mut Cluster) -> PathBuf {
    let mut last = 0;
    for i in 1..=10 {
        last = c.write(&format!("put k{i} v{i}"), if i == 1 { FIRST } else { AGAIN }).1;
    }
    c.settled(last);
    c.kill(2);
    c.dir.join("2")
}

fn change_byte(file: PathBuf, at: impl Fn(usize) -> usize) -> Vec<u8> {
    let mut bytes = std::fs::read(&file).unwrap();
    let at = at(bytes.len());
    bytes[at] ^= 1;
    std::fs::write(file, &bytes).unwrap();
    bytes
}

fn on_folder(dir: &PathBuf, command: &str) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_minikv")).arg(dir).arg(command).output().unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

fn catches_up(c: &mut Cluster) {
    c.up(2);
    let start = Instant::now();
    while c.ask(2, "get k10").as_deref() != Some("value v10") {
        assert!(start.elapsed() < AGAIN, "S16: node 2 never got its writes back");
        std::thread::sleep(Duration::from_millis(20));
    }
    for i in 1..=10 {
        assert_eq!(c.ask(2, &format!("get k{i}")), Some(format!("value v{i}")));
    }
}

/// A node doesn't sync its store, so nothing notices the damage. `repair` still keeps a copy.
// rule: S16 v2, S17 v3, S18 v3, N2 v1
#[test]
fn s18_a_nodes_store_is_set_aside_before_its_end_is_cut_off() {
    let mut c = Cluster::start("repair-log");
    let dir = ten_writes_and_node_2_stopped(&mut c);
    let raft = std::fs::read(dir.join("raft")).unwrap();
    // The writes of a node are as long as those on a folder: 31 bytes for each up to the ninth.
    let wal = change_byte(dir.join("wal"), |_| 6 * 31 + 20);
    assert_eq!(on_folder(&dir, "repair"), (Some(0), "ok 6\n".into()));
    assert_eq!(std::fs::read(dir.join("wal.damaged-1")).unwrap(), wal);
    assert_eq!(std::fs::read(dir.join("raft")).unwrap(), raft);
    catches_up(&mut c);
}

// rule: S16 v2, N2 v1
#[test]
fn s16_a_node_gets_back_what_repair_gave_up() {
    let mut c = Cluster::start("repair-snapshot");
    let dir = ten_writes_and_node_2_stopped(&mut c);
    assert_eq!(on_folder(&dir, "compact").0, Some(0));
    change_byte(dir.join("snapshot"), |len| len / 2);
    assert_eq!(on_folder(&dir, "scan").0, Some(3));
    assert_eq!(on_folder(&dir, "repair"), (Some(0), "ok 0\n".into()));
    catches_up(&mut c);
}
