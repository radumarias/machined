//! Written by the attacking agent, which did not write `minikv`. See `agents/adversary.md`.
//!
//! The first four tests are breaks: each fails on the code it was written against. The other
//! five are guards for attacks that looked likely to work and did not.
//!
//! The tests with real nodes run one at a time, because one of them measures time.
use minikv::group::{GroupCommit, GroupError, LogSink};
use minikv::raft::{Entry, Envelope, Msg, Node};
use minikv::store::{Error, Store};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use testkit::{Rng, SimDisk};

// ---------------------------------------------------------------- breaks

/// S6. `sync` first makes the log durable, then `wal.synced`, the note that says how much of the
/// log was promised. If the process ends in between, the next one finds the new note in the
/// system's memory, takes it for durable, and answers `sync` with Ok without a single disk
/// call. A power cut then takes the note away, and damage to the synced write looks like a torn one.
// rule: S6 v1
#[test]
fn s6_a_sync_after_a_restart_trusts_a_note_that_is_not_on_the_disk() {
    let disk = SimDisk::new();
    let mut s = Store::open(disk.clone()).unwrap();
    s.put(b"a", b"1").unwrap();
    disk.error_after(2); // sync wal, append wal.synced, then: sync wal.synced
    assert!(matches!(s.sync(), Err(Error::Io(_))));
    drop(s);

    // The process restarts, the machine stays up.
    let mut s = Store::open(disk.clone()).unwrap();
    assert_eq!(s.get(b"a"), Some(&b"1"[..]));
    s.sync().expect("from here on the write is promised");
    drop(s);

    disk.crash_losing_all();
    let mut wal = disk.file("wal").unwrap();
    assert!(!wal.is_empty(), "the write itself is durable (S4)");
    wal[12] ^= 0x40;
    disk.set_file("wal", wal);
    match Store::open(disk) {
        Err(Error::Corrupt(_)) => {}
        Ok(s) => panic!("S6: one damaged byte, and the synced write is silently gone: last_seq is {}", s.last_seq()),
        Err(e) => panic!("{e:?}"),
    }
}

/// N4. Every open connection costs the node a file handle, and nothing limits them or ends an
/// idle one. The first write a node applies needs three new handles (`store.tmp`, the folder, `wal`).
/// If garbage connections hold them all, that counts as a failed disk and the node exits.
/// The limit is lowered here to keep the test small. It also happens with 1,024, a usual default.
// rule: N4 v1
#[test]
fn n4_garbage_on_many_connections_stops_a_node() {
    let mut c = Cluster::start("handles", Some(128));
    let leader = c.leader();
    let mut client = c.client(leader);
    let garbage = c.flood(leader);
    let answer = client.ask("put a 1");
    thread::sleep(Duration::from_secs(1));
    let ended = c.nodes[leader].as_mut().unwrap().try_wait().unwrap();
    drop(garbage);
    assert!(ended.is_none(), "N4: the node ended with {ended:?}, its client got {answer:?}");
}

/// N3. The same cause without a crash: a leader whose handles are used up takes no new client, but
/// keeps leading. All three nodes are up, and nobody can write for as long as the garbage stays.
// rule: N3 v1
#[test]
fn n3_a_leader_that_garbage_made_deaf_goes_on_leading() {
    let c = Cluster::start("deaf", Some(128));
    c.write("put a 1", FIRST).expect("a new cluster takes a write");
    let garbage = c.flood(c.leader());
    let took = c.write("put b 2", Duration::from_secs(8));
    drop(garbage);
    assert!(took.is_some_and(|t| t <= AGAIN), "N3: three nodes are up, and a write took {took:?} (None: over 8 s)");
}

/// N3. A leader that lost its majority goes on adding every client's write to its log, says
/// `retry` after a second, and never drops one. When the majority is back, all of it has to be
/// copied, one batch per round trip, before a new write can commit. The client's writes hear
/// `retry` until then, and the time grows with the length of the outage.
// rule: N3 v1, N5 v2
#[test]
fn n3_writes_queued_while_the_majority_was_away_block_the_new_ones() {
    const CLIENTS: usize = 600;
    const OUTAGE: Duration = Duration::from_secs(18);
    let mut c = Cluster::start("backlog", None);
    c.write("put a 1", FIRST).expect("a new cluster takes a write");
    let leader = c.leader();
    let others: Vec<usize> = (0..3).filter(|i| *i != leader).collect();
    others.iter().for_each(|i| c.kill(*i));

    let line = format!("put big {}", "x".repeat(33_000));
    let until = Instant::now() + OUTAGE;
    thread::scope(|s| {
        for _ in 0..CLIENTS {
            let run = || {
                let mut client = c.client(leader);
                while Instant::now() < until {
                    assert!(client.ask(&line).is_none_or(|a| a == "retry"), "N1: one node of three said ok");
                }
            };
            thread::Builder::new().stack_size(256 << 10).spawn_scoped(s, run).unwrap();
        }
    });

    // Every client is gone. One small write is all the cluster has to take.
    others.iter().for_each(|i| c.up(*i));
    let took = c.write("put b 2", Duration::from_secs(40));
    assert!(took.is_some_and(|t| t <= AGAIN), "N3: a majority is up, and a write took {took:?}");
}

// ---------------------------------------------------------------- guards

/// S3, S4: every pair of disk errors or power cuts, with a restart of the process or of the
/// machine after the first, and new work after it.
// rule: S3 v1, S4 v1
#[test]
fn s3_s4_two_failures_with_a_restart_between_lose_nothing() {
    fn work(s: &mut Store<SimDisk>, plan: &str) -> u64 {
        let mut synced = 0;
        for step in plan.chars() {
            let done = match step {
                'p' => s.put(&[b'k', s.last_seq() as u8], b"v").is_ok(),
                's' => s.sync().is_ok(),
                _ => s.compact().is_ok(),
            };
            match (done, step) {
                (false, _) => break,
                (true, 'p') => {}
                (true, _) => synced = s.last_seq(),
            }
        }
        synced
    }
    for (before, after) in [("psps", "s"), ("ppsc", "ps"), ("pcps", "c"), ("pscpc", "sps")] {
        for (first, second, how) in (0..26).flat_map(|a| (0..12).flat_map(move |b| (0..9).map(move |h| (a, b, h)))) {
            let at = format!("{before}, {after}, {first}, {second}, {how}");
            let mut rng = Rng::new(how);
            let mut crash = |d: &SimDisk| if how < 3 { d.crash_losing_all() } else { d.crash(&mut rng) };
            let disk = SimDisk::new();
            let mut s = Store::open(disk.clone()).unwrap();
            if how % 3 == 0 { disk.power_off_after(first) } else { disk.error_after(first) }
            let mut synced = work(&mut s, before);
            drop(s);
            if how % 3 == 1 { disk.clear_fault() } else { crash(&disk) }
            disk.error_after(second);
            let mut s = Store::open(disk.clone()).or_else(|_| {
                disk.clear_fault();
                Store::open(disk.clone())
            });
            let s = s.as_mut().unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert!(s.last_seq() >= synced, "S4: {at}");
            synced = synced.max(work(s, after));
            crash(&disk);
            let s = Store::open(disk).unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert!(s.last_seq() >= synced, "S4: {at}: {synced} synced, {} there", s.last_seq());
            assert!(s.scan(b"", None).iter().map(|(k, _)| u64::from(k[1])).eq(0..s.last_seq()), "S3: {at}");
        }
    }
}

/// R4, R7: after any failure and restart, one damaged byte in either file is reported or harmless.
// rule: R4 v1, R7 v1
#[test]
fn r7_damage_after_a_failed_disk_never_takes_an_acknowledged_entry() {
    let open = |disk: &SimDisk| Node::open(1, vec![0, 2], disk.clone());
    let append = |term, prev_index, prev_term| {
        let entries = vec![Entry { term, data: vec![7; 3] }];
        Envelope { from: 0, to: 1, msg: Msg::Append { term, prev_index, prev_term, entries, commit: 0 } }
    };
    let terms = |n: &Node<SimDisk>| (1..=n.last_index()).map(|i| n.entry(i).unwrap().term).collect::<Vec<_>>();
    for (fail, how) in (0..20).flat_map(|f| (0..9).map(move |h| (f, h))) {
        let mut rng = Rng::new(how);
        let disk = SimDisk::new();
        let mut n = open(&disk).unwrap();
        if how % 3 == 0 { disk.power_off_after(fail) } else { disk.error_after(fail) }
        for (term, index, before) in [(1, 0, 0), (1, 1, 1), (2, 1, 1), (3, 2, 2)] {
            if n.step(append(term, index, before)).is_err() {
                break;
            }
        }
        drop(n);
        if how % 3 == 1 { disk.clear_fault() } else { disk.crash(&mut rng) }
        // The candidate tells its term and the length of its log, so both are promised now.
        let mut n = open(&disk).unwrap();
        n.campaign().unwrap();
        let (term, log) = (n.term(), terms(&n));
        drop(n);
        disk.crash_losing_all();
        for name in ["raft", "raft.synced"] {
            let whole = disk.file(name).unwrap();
            for at in 0..whole.len() {
                let (damaged, mut bytes) = (disk.fork(), whole.clone());
                bytes[at] ^= 0x10;
                damaged.set_file(name, bytes);
                match open(&damaged) {
                    Err(Error::Corrupt(_)) => {}
                    Err(e) => panic!("{e:?}"),
                    Ok(n) => assert_eq!((n.term(), n.voted_for(), terms(&n)), (term, Some(1), log.clone()), "{name}, byte {at}"),
                }
            }
        }
    }
}

/// G3, G4: a sink that panics takes only its own caller with it.
// rule: G3 v1, G4 v1
#[test]
fn g3_a_sink_that_panics_leaves_no_thread_waiting() {
    struct Bomb;
    impl LogSink for Bomb {
        fn append(&mut self, _: &[u8]) -> io::Result<()> {
            Ok(())
        }
        fn sync(&mut self) -> io::Result<()> {
            thread::sleep(Duration::from_millis(50));
            panic!("on purpose");
        }
    }
    let group = GroupCommit::new(Bomb);
    let results: Vec<_> = thread::scope(|s| {
        let threads: Vec<_> = (0..8).map(|i| s.spawn({ let group = &group; move || group.commit(vec![i]) })).collect();
        threads.into_iter().map(|t| t.join()).collect()
    });
    assert_eq!(results.iter().filter(|r| r.is_err()).count(), 1, "one thread was in the sink");
    assert!(results.into_iter().flatten().all(|r| r == Err(GroupError)));
    assert_eq!(group.commit(vec![9]), Err(GroupError));
}

/// N1, N3: a leader that stands still, but keeps its connections, is replaced. When it goes on
/// it may not say `ok` to a write that the others never got.
// rule: N1 v1, N3 v1
#[test]
fn n1_a_paused_leader_is_replaced_and_says_nothing_wrong() {
    let c = Cluster::start("pause", None);
    c.write("put a 1", FIRST).expect("a new cluster takes a write");
    let old = c.leader();
    c.signal(old, "-STOP");
    let mut late = c.client(old);
    writeln!(late.0.get_mut(), "put late 1").unwrap();
    let took = c.write("put b 2", AGAIN);
    c.signal(old, "-CONT");
    assert!(took.is_some(), "N3: two of three nodes are up");
    if late.answer().is_some_and(|a| a.starts_with("ok")) {
        assert!((0..3).all(|i| c.soon(i, "get late", "value 1")), "N1: the old leader said ok");
    }
    assert!((0..3).all(|i| c.soon(i, "get b", "value 2")), "N1: a write is missing");
}

/// N2: a node whose store was compacted by hand while it was down applies nothing twice.
// rule: N2 v1
#[test]
fn n2_a_node_goes_on_after_its_store_was_compacted() {
    let mut c = Cluster::start("compact", None);
    for i in 0..20 {
        c.write(&format!("put k{i} {i}"), FIRST).expect("N3");
    }
    let node = c.leader();
    c.kill(node);
    let out = Command::new(env!("CARGO_BIN_EXE_minikv")).arg(c.dir.join(node.to_string())).arg("compact").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    c.write("del k3", AGAIN).expect("N3");
    c.up(node);
    c.write("put end 1", AGAIN).expect("N3");
    for i in 0..3 {
        assert!(c.soon(i, "get end", "value 1"), "node {i} is behind");
        assert!(c.soon(i, "get k3", "none") && c.soon(i, "get k19", "value 19"), "node {i} differs");
    }
}

// ---------------------------------------------------------------- real nodes

const FIRST: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(5);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Cluster {
    dir: PathBuf,
    addrs: Vec<String>,
    nodes: Vec<Option<Child>>,
    /// The limit on open files for each node.
    handles: Option<u32>,
    _turn: MutexGuard<'static, ()>,
}

struct Client(BufReader<TcpStream>);

impl Client {
    fn ask(&mut self, line: &str) -> Option<String> {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).ok()?;
        self.answer()
    }
    fn answer(&mut self) -> Option<String> {
        let mut answer = String::new();
        self.0.read_line(&mut answer).ok()?;
        answer.ends_with('\n').then(|| answer.trim_end().into())
    }
}

impl Cluster {
    fn start(name: &str, handles: Option<u32>) -> Self {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("minikv-adversary-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let held: Vec<TcpListener> = (0..3).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
        let addrs = held.iter().map(|l| l.local_addr().unwrap().to_string()).collect();
        drop(held);
        let mut c = Cluster { dir, addrs, nodes: vec![None, None, None], handles, _turn: turn };
        (0..3).for_each(|i| c.up(i));
        c
    }
    fn up(&mut self, id: usize) {
        let limit = self.handles.map_or(String::new(), |n| format!("ulimit -n {n} && "));
        let child = Command::new("sh")
            .args(["-c", &format!("{limit}exec \"$0\" \"$@\""), env!("CARGO_BIN_EXE_minikv")])
            .arg(self.dir.join(id.to_string()))
            .args(["node", &id.to_string(), &self.addrs.join(",")])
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
    fn signal(&self, id: usize, signal: &str) {
        let pid = self.nodes[id].as_ref().unwrap().id().to_string();
        assert!(Command::new("kill").args([signal, &pid]).status().unwrap().success());
    }
    fn connect(&self, id: usize, patience: Duration) -> Option<Client> {
        let conn = TcpStream::connect_timeout(&self.addrs[id].parse().unwrap(), patience).ok()?;
        conn.set_read_timeout(Some(patience)).ok()?;
        Some(Client(BufReader::new(conn)))
    }
    /// A connection that is given a lot of time.
    fn client(&self, id: usize) -> Client {
        self.connect(id, Duration::from_secs(15)).unwrap()
    }
    fn ask(&self, id: usize, line: &str) -> Option<String> {
        self.connect(id, Duration::from_secs(2))?.ask(line)
    }
    fn leader(&self) -> usize {
        let start = Instant::now();
        loop {
            if let Some(id) = (0..3).find(|id| self.ask(*id, "status").is_some_and(|s| s.starts_with("leader"))) {
                return id;
            }
            assert!(start.elapsed() < FIRST, "N3: no leader");
            thread::sleep(Duration::from_millis(20));
        }
    }
    /// How long it took until some node said `ok`, or `None` if none did in time.
    fn write(&self, line: &str, within: Duration) -> Option<Duration> {
        let start = Instant::now();
        while start.elapsed() < within {
            if (0..3).any(|id| self.ask(id, line).is_some_and(|a| a.starts_with("ok "))) {
                return Some(start.elapsed());
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
    fn soon(&self, id: usize, line: &str, want: &str) -> bool {
        let start = Instant::now();
        while start.elapsed() < AGAIN {
            if self.ask(id, line).as_deref() == Some(want) {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }
    /// Opens connections that each send a little garbage and stay, until the node has no handle left.
    fn flood(&self, id: usize) -> Vec<TcpStream> {
        let addr = self.addrs[id].parse().unwrap();
        let mut open = Vec::new();
        for _ in 0..180 {
            let Ok(mut conn) = TcpStream::connect_timeout(&addr, Duration::from_secs(3)) else { break };
            conn.write_all(b"garbage").unwrap();
            open.push(conn);
        }
        assert!(open.len() > 128, "only {} connections", open.len());
        thread::sleep(Duration::from_millis(500));
        open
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
