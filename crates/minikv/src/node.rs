//! One member of a replicated store as a process: `raft` decides the order of the writes,
//! the `Store` gets them in that order. Rules N1 to N6, and F1 to F8 for the lines `flag` and `flags`.
//!
//! One thread, `Member::run`, owns both and never waits for the network. Every connection
//! has a thread that turns bytes into `Event`s, and every other node has one that sends to it.
//!
//! Nodes and clients use the same port. A connection between nodes goes one way: a line
//! with the node's id and the list of addresses, then codec frames with one message each.
//! The receiver answers each frame with `ACK`.
//!
//! The entry at index `i` holds a codec `Record` with the seq `i`, and becomes write `i` of
//! the store. So `last_seq` says how far the store is, also after a restart (N2).

use crate::codec::{decode_frame, decode_record, encode_frame, encode_record, CodecError, Op, Record, MAX_KEY, MAX_PAYLOAD};
use crate::disk::FsDisk;
use crate::flags::Flags;
use crate::raft::{Entry, Envelope, Msg, Node, NodeId, Role};
use crate::store::{Error, Store};
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

const HEARTBEAT: Duration = Duration::from_millis(50);
/// How long a client waits for a majority before it hears `retry`.
const COMMIT_WAIT: Duration = Duration::from_secs(1);
const CONNECT_WAIT: Duration = Duration::from_millis(500);
/// Without an answer for this long a connection is given up. A peer that lost its power
/// never closes it.
const ACK_WAIT: Duration = Duration::from_secs(1);
/// How long to wait for our own port, which another program may hold for a moment.
const BIND_WAIT: Duration = Duration::from_secs(5);

/// How many connections to our port are open at once, those of the other nodes included, but
/// not the few beyond it that `HELLO_PLACES` is about.
const MAX_CONNECTIONS: usize = 64;
/// How long a connection may take for a line.
const LINE_WAIT: Duration = Duration::from_secs(10);
/// The last few places are only for who speaks right away. Otherwise idle connections could
/// keep out a node that reconnects, and every client of a leader, for `LINE_WAIT` (N3).
const QUICK_PLACES: usize = 4;
const QUICK_LINE_WAIT: Duration = Duration::from_millis(100);
/// Beyond the limit, for a node that comes back: who it is shows only in its first line. Any
/// other first line ends the connection, after an answer if it is about flags, and so does none
/// within `QUICK_LINE_WAIT`. With all of them taken the oldest has to go, or silent connections
/// could keep the node out.
const HELLO_PLACES: usize = 3;
/// A cluster that is set up wrong stays wrong for a while. Say so, but not 20 times a second.
const WARN_AGAIN: Duration = Duration::from_secs(10);

/// What a leader takes on without a majority. All of it has to be copied before a new
/// write can commit, so this also limits how long that takes when the majority is back (N3).
const MAX_UNCOMMITTED: u64 = 1024;
const MAX_UNCOMMITTED_BYTES: usize = 1 << 20;

const MAX_EVENTS: usize = 64;
const MAX_UNSENT: usize = 16;
/// Leaves room for what a record and a message add, so that a write that was read always
/// fits in a frame, on disk and on the way to the other nodes.
const MAX_LINE: usize = MAX_PAYLOAD - 128;

/// How long to wait for a line on stderr, and how many may wait there if nobody reads it.
const STDERR_WAIT: Duration = Duration::from_millis(50);
const MAX_UNWRITTEN: usize = 1024;
/// How many bytes of what a stranger sent go to stderr.
const MAX_QUOTED: usize = 200;

const HELLO: &str = "minikv-node ";
/// A line that starts like this is answered even beyond the limit of connections (N5).
const FLAG: &[u8] = b"flag";
const ACK: u8 = 6;
/// No client can name this key, because a line can't contain it.
const NO_KEY: &[u8] = b"\n";

enum Event {
    Peer(Envelope),
    Client(Request, Sender<Vec<u8>>),
    /// Something is waiting in the queue for flags.
    Flags,
}

enum Request {
    Write(Op),
    Get(Vec<u8>),
    Status,
}

enum FlagRequest {
    /// The name, and on or off.
    Switch(String, bool),
    List,
}

/// Where the connections put what they read.
#[derive(Clone)]
struct Inbox {
    events: SyncSender<Event>,
    /// Goes before all events, which may take a while each on a slow disk (F4).
    flags: Sender<(FlagRequest, Sender<Vec<u8>>)>,
}

/// A client's write that is in our log but not known to be committed.
struct Waiting {
    index: u64,
    term: u64,
    until: Instant,
    client: Sender<Vec<u8>>,
}

struct Member {
    raft: Node<FsDisk>,
    store: Store<FsDisk>,
    peers: HashMap<NodeId, SyncSender<Envelope>>,
    waiting: Vec<Waiting>,
    flags: Flags,
    flag_requests: Receiver<(FlagRequest, Sender<Vec<u8>>)>,
    stderr: Stderr,
    /// The next heartbeat of a leader, the next election of any other node.
    deadline: Instant,
}

/// Runs node `id` of the cluster at `addrs`. Returns only if its disk or its port fails.
pub fn run(dir: &Path, id: NodeId, addrs: &[String], flags: Flags) -> Result<Infallible, Error> {
    let peer_ids: Vec<NodeId> = (0..=NodeId::MAX).take(addrs.len()).filter(|p| *p != id).collect();
    let raft = Node::open(id, peer_ids.clone(), FsDisk::open(dir)?)?;
    let store = Store::open(FsDisk::open(dir)?)?;
    // Raft has an entry on disk before the store gets it (R4).
    if store.last_seq() > raft.last_index() {
        return Err(Error::Corrupt("the store has writes that are not in the raft log".into()));
    }

    let listener = bind(&addrs[usize::from(id)])?;
    let stderr = Stderr::start()?;
    let door = Arc::new(Door {
        addrs: addrs.join(","),
        // Every other node has a place of its own. More than 61 nodes don't fit in the limit.
        places: MAX_CONNECTIONS.saturating_sub(peer_ids.len()).max(QUICK_PLACES),
        taken: AtomicUsize::new(0),
        beyond: AtomicUsize::new(0),
        nodes: Mutex::new(peer_ids.iter().map(|p| (*p, None)).collect()),
        warned: Mutex::new(None),
        stderr: stderr.lines.clone(),
    });
    let peers = start_senders(&peer_ids, addrs, &format!("{HELLO}{id} {}", door.addrs))?;
    let (events, inbox) = sync_channel(MAX_EVENTS);
    let (ask, flag_requests) = channel();
    thread::Builder::new().spawn(move || accept(listener, &door, &Inbox { events, flags: ask }))?;

    let mut member = Member {
        raft,
        store,
        peers,
        waiting: Vec::new(),
        flags,
        flag_requests,
        stderr,
        deadline: Instant::now(),
    };
    member.restart_timer();
    member.run(&inbox)
}

impl Member {
    fn run(&mut self, inbox: &Receiver<Event>) -> Result<Infallible, Error> {
        loop {
            let first = inbox.recv_timeout(self.deadline.saturating_duration_since(Instant::now())).ok();
            // Everything that already arrived comes before the timer: after a slow disk
            // call, the heartbeat that should stop an election may be waiting there.
            for event in first.into_iter().chain(inbox.try_iter().take(MAX_EVENTS)) {
                self.serve_flags();
                self.handle(event)?;
            }
            if Instant::now() >= self.deadline {
                self.timer_fired()?;
                self.settle()?;
            }
        }
    }

    fn handle(&mut self, event: Event) -> Result<(), Error> {
        match event {
            Event::Peer(env) => self.step(env)?,
            Event::Client(request, client) => self.serve(request, client)?,
            Event::Flags => {}
        }
        self.settle()
    }

    // rule: N3 v1
    fn timer_fired(&mut self) -> Result<(), Error> {
        let was = self.raft.role();
        let out = if was == Role::Leader { self.raft.heartbeat() } else { self.raft.campaign() };
        self.restart_timer();
        self.after(was, out)
    }

    fn step(&mut self, env: Envelope) -> Result<(), Error> {
        let was = self.raft.role();
        let append_term = if let Msg::Append { term, .. } = env.msg { Some(term) } else { None };
        let out = self.raft.step(env);
        let voted = out.iter().flatten().any(|e| matches!(e.msg, Msg::Vote { granted: true, .. }));
        if voted || append_term == Some(self.raft.term()) {
            self.restart_timer();
        }
        self.after(was, out)
    }

    /// What every call of `raft` that can change the role ends with.
    // rule: N3 v1, N4 v1
    fn after(&mut self, was: Role, out: Result<Vec<Envelope>, Error>) -> Result<(), Error> {
        match out {
            Ok(out) => self.send(out),
            // Raft refused and changed nothing. That is no reason to stop (N4).
            Err(Error::Invalid(_)) => {}
            Err(e) => return Err(e),
        }
        let is = self.raft.role();
        if (was == Role::Leader) != (is == Role::Leader) {
            self.restart_timer();
            // R5: older entries only count as committed once one of this term is. Without
            // this one they would wait for the next client.
            if is == Role::Leader && self.raft.commit_index() < self.raft.last_index() {
                let record = self.record(Op::Delete { key: NO_KEY.to_vec() })?;
                self.propose(record)?;
            }
        }
        Ok(())
    }

    fn restart_timer(&mut self) {
        let wait = match self.raft.role() {
            Role::Leader => HEARTBEAT,
            // The standard library's only source of randomness.
            _ => Duration::from_millis(150 + RandomState::new().hash_one(()) % 151),
        };
        self.deadline = Instant::now() + wait;
    }

    /// The data of the next entry.
    // rule: N2 v1
    fn record(&self, op: Op) -> Result<Vec<u8>, Error> {
        let record = Record { seq: self.raft.last_index() + 1, ops: vec![op] };
        encode_record(&record).map_err(|_| Error::Invalid("the write is too large"))
    }

    fn propose(&mut self, record: Vec<u8>) -> Result<u64, Error> {
        let (index, out) = self.raft.propose(record)?;
        self.send(out);
        Ok(index)
    }

    /// N5: whether a leader may add this record to what isn't committed yet.
    // rule: N3 v1, N5 v2
    fn has_room(&self, record: &[u8]) -> bool {
        let (commit, last) = (self.raft.commit_index(), self.raft.last_index());
        let bytes = || (commit + 1..=last).filter_map(|i| self.raft.entry(i)).map(|e| e.data.len()).sum::<usize>();
        last - commit < MAX_UNCOMMITTED && bytes() + record.len() <= MAX_UNCOMMITTED_BYTES
    }

    fn send(&self, out: Vec<Envelope>) {
        for env in out {
            // A full queue means a slow peer. Raft copes with lost messages (R6).
            let _ = self.peers[&env.to].try_send(env);
        }
    }

    fn serve(&mut self, request: Request, client: Sender<Vec<u8>>) -> Result<(), Error> {
        let answer = match request {
            Request::Write(op) if self.raft.role() == Role::Leader => match self.record(op) {
                Ok(record) if self.has_room(&record) => {
                    let index = self.propose(record)?;
                    let until = Instant::now() + COMMIT_WAIT;
                    self.waiting.push(Waiting { index, term: self.raft.term(), until, client });
                    return Ok(());
                }
                Ok(_) => b"retry".to_vec(),
                Err(_) => b"error".to_vec(),
            },
            Request::Write(_) => b"retry".to_vec(),
            Request::Get(key) => self.store.get(&key).map_or(b"none".to_vec(), |value| [b"value ", value].concat()),
            Request::Status => self.status().into_bytes(),
        };
        // The client may be gone. That is its business.
        let _ = client.send(answer);
        Ok(())
    }

    /// Runs between two pieces of work, so none of them sees a flag change (F3).
    // rule: F3 v1, F4 v1
    fn serve_flags(&mut self) {
        // As many as there are, but not those that arrive meanwhile, or raft would have to wait.
        let requests: Vec<_> = self.flag_requests.try_iter().take(MAX_EVENTS).collect();
        for (request, client) in requests {
            let answer = match request {
                FlagRequest::Switch(name, on) => self.switch(&name, on).into(),
                FlagRequest::List => self.list_flags(),
            };
            let _ = client.send(answer.into_bytes());
        }
    }

    // rule: F3 v1, F6 v1, F7 v1, F8 v1
    fn switch(&mut self, name: &str, on: bool) -> &'static str {
        let was = self.flags.is_on(name);
        if self.flags.switch(name, on).is_err() {
            return "error";
        }
        if was != on {
            self.stderr.write(format!("minikv: flag {name} {}\n", on_or_off(on)));
        }
        "ok"
    }

    // rule: F5 v2
    fn list_flags(&self) -> String {
        let flags: Vec<String> = self.flags.list().iter().map(|(name, on)| format!("{name}={}", on_or_off(*on))).collect();
        if flags.is_empty() { "none".into() } else { flags.join(" ") }
    }

    fn status(&self) -> String {
        let role = match self.raft.role() {
            Role::Leader => "leader",
            Role::Follower => "follower",
            Role::Candidate => "candidate",
        };
        let (term, commit, applied) = (self.raft.term(), self.raft.commit_index(), self.store.last_seq());
        format!("{role} {term} {commit} {applied}")
    }

    /// Applies what is newly committed, then answers the clients whose write is decided.
    // rule: N1 v1, N2 v1
    fn settle(&mut self) -> Result<(), Error> {
        // No `sync`: writes that the store loses in a crash come again from the raft log.
        while self.store.last_seq() < self.raft.commit_index() {
            let index = self.store.last_seq() + 1;
            let record = self.raft.entry(index).and_then(|e| decode_record(&e.data).ok());
            let Some(record) = record.filter(|r| r.seq == index) else {
                return Err(Error::Corrupt(format!("entry {index} of the raft log is no write for this place")));
            };
            self.store.write(record.ops)?;
        }

        let raft = &self.raft;
        let now = Instant::now();
        self.waiting.retain(|w| {
            // N1: another leader may have put its own entry at this index.
            let still_ours = raft.entry(w.index).is_some_and(|e| e.term == w.term);
            let answer = if still_ours && w.index <= raft.commit_index() {
                format!("ok {}", w.index)
            } else if raft.role() != Role::Leader || raft.term() != w.term || now >= w.until {
                "retry".into()
            } else {
                return true;
            };
            let _ = w.client.send(answer.into_bytes());
            false
        });
        Ok(())
    }
}

fn on_or_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Writes lines to stderr, from a thread of its own: when nobody reads a full pipe, or a
/// terminal is stopped, a write there never ends.
struct Stderr {
    /// Each line with who wants to know that it is written.
    lines: SyncSender<(String, Sender<()>)>,
    done: Sender<()>,
    written: Receiver<()>,
    /// Lines that are not known to be written.
    unwritten: usize,
}

impl Stderr {
    fn start() -> io::Result<Self> {
        let (lines, queue) = sync_channel::<(String, Sender<()>)>(MAX_UNWRITTEN);
        let (done, written) = channel();
        thread::Builder::new().spawn(move || {
            for (line, done) in queue {
                let _ = io::stderr().write_all(line.as_bytes());
                let _ = done.send(());
            }
        })?;
        Ok(Stderr { lines, done, written, unwritten: 0 })
    }

    /// The line should be there before what it speaks of happens, in case that ends the node. So
    /// this waits for it, but not long, and not at all while an older line is stuck.
    // rule: F4 v1, F8 v1
    fn write(&mut self, line: String) {
        self.unwritten -= self.written.try_iter().count();
        // Full: nobody has read stderr for a long time, and this line is lost.
        if self.lines.try_send((line, self.done.clone())).is_ok() {
            self.unwritten += 1;
        }
        if self.unwritten == 1 && self.written.recv_timeout(STDERR_WAIT).is_ok() {
            self.unwritten = 0;
        }
    }
}

fn bind(addr: &str) -> io::Result<TcpListener> {
    let start = Instant::now();
    loop {
        match TcpListener::bind(addr) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && start.elapsed() < BIND_WAIT => {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result.map_err(|e| io::Error::new(e.kind(), format!("can't listen on {addr}: {e}"))),
        }
    }
}

/// What the connections to our port share (N5).
struct Door {
    addrs: String,
    /// For all but the other nodes.
    places: usize,
    taken: AtomicUsize,
    /// How many connections there are beyond the limit. Counted apart, or silent ones would block
    /// places that are free again.
    beyond: AtomicUsize,
    /// The connection of each other node.
    nodes: Mutex<HashMap<NodeId, Option<TcpStream>>>,
    warned: Mutex<Option<Instant>>,
    stderr: SyncSender<(String, Sender<()>)>,
}

/// One of the `places` or one beyond the limit, until it is dropped.
struct Place {
    door: Arc<Door>,
    line_wait: Duration,
    /// Beyond the limit only a node may stay. This is what `make_room` closes it with, until its
    /// first line has come.
    only_for_nodes: Option<Arc<TcpStream>>,
    /// Which of the two counts it is part of.
    beyond: bool,
}

impl Place {
    /// Only called by the one thread that accepts, so nobody can take a place in between.
    // rule: N3 v1, N5 v2
    fn take(door: &Arc<Door>, conn: &TcpStream, unknown: &mut VecDeque<Weak<TcpStream>>) -> Option<Place> {
        let taken = door.taken.load(Ordering::SeqCst);
        let only_for_nodes = if taken < door.places {
            door.taken.fetch_add(1, Ordering::SeqCst);
            None
        } else if door.beyond.load(Ordering::SeqCst) < 2 * HELLO_PLACES {
            // Twice as many, because one that had to go needs a moment to be gone.
            let conn = make_room(conn, unknown)?;
            door.beyond.fetch_add(1, Ordering::SeqCst);
            Some(conn)
        } else {
            return None;
        };
        let line_wait = if taken + QUICK_PLACES < door.places { LINE_WAIT } else { QUICK_LINE_WAIT };
        Some(Place { door: door.clone(), line_wait, beyond: only_for_nodes.is_some(), only_for_nodes })
    }
}

/// Adds a connection to those beyond the limit that haven't said yet who they are.
// rule: N5 v2
fn make_room(conn: &TcpStream, unknown: &mut VecDeque<Weak<TcpStream>>) -> Option<Arc<TcpStream>> {
    unknown.retain(|other| other.strong_count() > 0);
    if unknown.len() >= HELLO_PLACES {
        if let Some(oldest) = unknown.pop_front().and_then(|oldest| oldest.upgrade()) {
            let _ = oldest.shutdown(Shutdown::Both);
        }
    }
    let conn = Arc::new(conn.try_clone().ok()?);
    unknown.push_back(Arc::downgrade(&conn));
    Some(conn)
}

impl Drop for Place {
    fn drop(&mut self) {
        // First the connection, then the place, or for a moment there is one too many.
        self.only_for_nodes = None;
        let count = if self.beyond { &self.door.beyond } else { &self.door.taken };
        count.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Door {
    /// Registers the connection of another node. `None` if it isn't one of our cluster.
    // rule: N5 v2
    fn let_in(&self, hello: &[u8], conn: &TcpStream) -> Option<()> {
        let (id, addrs) = str::from_utf8(hello).ok()?.split_once(' ')?;
        // Ports get reused. The list keeps out nodes that belong to another cluster.
        if addrs != self.addrs {
            self.warn(addrs);
            return None;
        }
        conn.set_read_timeout(None).ok()?;
        let conn = conn.try_clone().ok()?;
        // A node has one connection to us at a time. The end of an older one may never have
        // been heard here, if the node lost its power.
        let old = self.nodes.lock().unwrap().get_mut(&id.parse().ok()?)?.replace(conn);
        if let Some(old) = old {
            let _ = old.shutdown(Shutdown::Both);
        }
        Some(())
    }

    // rule: N5 v2
    fn warn(&self, addrs: &str) {
        let mut warned = self.warned.lock().unwrap();
        if warned.is_some_and(|at| at.elapsed() < WARN_AGAIN) {
            return;
        }
        *warned = Some(Instant::now());
        drop(warned);
        let line = format!("minikv: another node has a different list of addresses: {}\n", quote(addrs));
        // Nobody waits until it is written. When 1,024 lines are stuck, this one is lost.
        let _ = self.stderr.try_send((line, channel().0));
    }
}

/// The start of what a stranger sent, in a form that can't break a terminal or fill a log.
fn quote(text: &str) -> String {
    let mut quoted = String::new();
    for c in text.escape_debug() {
        if quoted.len() >= MAX_QUOTED {
            return quoted + "...";
        }
        quoted.push(c);
    }
    quoted
}

// rule: N4 v1
fn accept(listener: TcpListener, door: &Arc<Door>, inbox: &Inbox) {
    let mut unknown = VecDeque::new();
    for conn in listener.incoming() {
        // Out of files or threads: only this connection is lost, not the node (N4).
        let started = conn.and_then(|conn| {
            // N5: with no place left, this closes it.
            let Some(place) = Place::take(door, &conn, &mut unknown) else { return Ok(()) };
            let inbox = inbox.clone();
            thread::Builder::new().spawn(move || receive(conn, place, &inbox)).map(drop)
        });
        if started.is_err() {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Serves one connection until it ends or breaks. Either way only this thread cares (N4).
// rule: N4 v1, N5 v2
fn receive(conn: TcpStream, mut place: Place, inbox: &Inbox) -> Option<()> {
    conn.set_nodelay(true).ok()?;
    // A client that never reads its answers would keep its place forever.
    conn.set_write_timeout(Some(LINE_WAIT)).ok()?;
    let mut conn = BufReader::new(conn);
    let (mut more, mut first) = (true, true);
    while more {
        let line = read_line(&mut conn, place.line_wait).ok()??;
        if let Some(hello) = line.strip_prefix(HELLO.as_bytes()) {
            return receive_from_node(place, conn, hello, &inbox.events);
        }
        // Beyond the limit there is one answer, and only for flags. It comes soon, so from here on
        // `make_room` leaves this connection alone, or others that keep coming could end it first (F4).
        more = place.only_for_nodes.take().is_none();
        if !more && !line.starts_with(FLAG) {
            return None;
        }
        reply(&mut conn, &line, inbox)?;
        // What follows an HTTP request is chosen by a web page, and not by a client of ours.
        more &= !is_http(first, &line);
        first = false;
    }
    None
}

/// Whether a connection starts with this line, and it is one of an HTTP request like `POST /a HTTP/1.1`.
/// A line that is too long was cut, so there only its start counts. No command of ours has big letters.
// rule: N4 v1
fn is_http(first: bool, line: &[u8]) -> bool {
    let mut words = line.trim_ascii_end().splitn(3, |b| *b == b' ');
    let method = words.next().is_some_and(|word| !word.is_empty() && word.iter().all(u8::is_ascii_uppercase));
    let version = words.nth(1).and_then(|word| word.strip_prefix(b"HTTP/"));
    first && method && (line.len() > MAX_LINE || version.is_some_and(|v| v.first().is_some_and(u8::is_ascii_digit)))
}

/// Writes what a client hears back for its line. `None` if one of them is gone.
fn reply(conn: &mut BufReader<TcpStream>, line: &[u8], inbox: &Inbox) -> Option<()> {
    let mut answer = answer(line, inbox)?;
    answer.push(b'\n');
    conn.get_mut().write_all(&answer).ok()
}

/// The rest of a connection that said it is another node's. That one needs no place.
// rule: N5 v2
fn receive_from_node(place: Place, mut conn: BufReader<TcpStream>, hello: &[u8], events: &SyncSender<Event>) -> Option<()> {
    place.door.let_in(hello, conn.get_ref())?;
    drop(place);
    receive_messages(&mut conn, events);
    // `Door` still holds a handle, so dropping ours doesn't end the connection.
    conn.get_ref().shutdown(Shutdown::Both).ok()
}

/// What a client hears back for its line. `None` if the node has stopped.
fn answer(line: &[u8], inbox: &Inbox) -> Option<Vec<u8>> {
    let (client, answer) = channel();
    let asked = if line.len() > MAX_LINE {
        None
    } else if line.starts_with(FLAG) {
        parse_flag(line).map(|request| ask_flag(request, client, inbox))
    } else {
        parse(line).map(|request| inbox.events.send(Event::Client(request, client)).ok())
    };
    let Some(sent) = asked else { return Some(b"error".to_vec()) };
    sent?;
    answer.recv().ok()
}

// rule: F4 v1
fn ask_flag(request: FlagRequest, client: Sender<Vec<u8>>, inbox: &Inbox) -> Option<()> {
    inbox.flags.send((request, client)).ok()?;
    // Only to wake a node that waits for something to do. With 64 events before it, it has
    // enough, and it looks for flags before each of them.
    let _ = inbox.events.try_send(Event::Flags);
    Some(())
}

// rule: N4 v1, N5 v2
/// The next line, `None` at the end. A last line without its newline may have been cut
/// short, so it doesn't count. A line that is too long comes back cut, but still longer than `MAX_LINE`.
/// `wait` is for the whole line, or one byte now and then would keep a connection open (N5).
fn read_line(conn: &mut BufReader<TcpStream>, wait: Duration) -> io::Result<Option<Vec<u8>>> {
    let until = Instant::now() + wait;
    let mut line = Vec::new();
    loop {
        // With no time left this is an error, and that ends the connection too.
        conn.get_ref().set_read_timeout(Some(until.saturating_duration_since(Instant::now())))?;
        let more = match conn.fill_buf() {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            more => more?,
        };
        if more.is_empty() {
            return Ok(None);
        }
        let end = more.iter().position(|b| *b == b'\n');
        let used = end.unwrap_or(more.len());
        // One step past the limit is enough to know, and the rest needs no memory.
        if line.len() <= MAX_LINE {
            line.extend(&more[..used]);
        }
        conn.consume(used + usize::from(end.is_some()));
        if end.is_some() {
            return Ok(Some(line));
        }
    }
}

/// Like `load` on the command line, only the value may hold spaces.
// rule: N4 v1, N6 v1
fn parse(line: &[u8]) -> Option<Request> {
    let mut words = line.splitn(3, |b| *b == b' ');
    let (command, key, value) = (words.next()?, words.next(), words.next());
    if key.is_some_and(|key| !(1..=MAX_KEY).contains(&key.len())) {
        return None;
    }
    let key = key.map(<[u8]>::to_vec);
    match (command, key, value) {
        (b"put", Some(_), Some(value)) if asks_for_a_time(value) => None,
        (b"put", Some(key), Some(value)) => Some(Request::Write(Op::Put { key, value: value.to_vec() })),
        (b"del", Some(key), None) => Some(Request::Write(Op::Delete { key })),
        (b"get", Some(key), None) => Some(Request::Get(key)),
        (b"status", None, None) => Some(Request::Status),
        _ => None,
    }
}

/// Whether `load` would read a time at the end of this. A node can't keep one, and says so (N6).
// rule: N6 v1
fn asks_for_a_time(text: &[u8]) -> bool {
    let mut words = text.rsplitn(3, |b| *b == b' ');
    let number = words.next().is_some_and(|word| !word.is_empty() && word.iter().all(u8::is_ascii_digit));
    number && words.next() == Some(b"ttl") && words.next().is_some()
}

// rule: F7 v1
fn parse_flag(line: &[u8]) -> Option<FlagRequest> {
    let words: Vec<&str> = str::from_utf8(line).ok()?.splitn(4, ' ').collect();
    match words[..] {
        ["flags"] => Some(FlagRequest::List),
        ["flag", name, "on"] => Some(FlagRequest::Switch(name.into(), true)),
        ["flag", name, "off"] => Some(FlagRequest::Switch(name.into(), false)),
        _ => None,
    }
}

fn receive_messages(conn: &mut BufReader<TcpStream>, events: &SyncSender<Event>) -> Option<()> {
    let mut bytes = Vec::new();
    loop {
        match decode_frame(&bytes) {
            Ok((payload, used)) => {
                events.send(Event::Peer(decode_message(payload)?)).ok()?;
                bytes.drain(..used);
                conn.get_mut().write_all(&[ACK]).ok()?;
            }
            Err(CodecError::Incomplete) => {
                let more = conn.fill_buf().ok().filter(|more| !more.is_empty())?;
                bytes.extend(more);
                let used = more.len();
                conn.consume(used);
            }
            Err(_) => return None,
        }
    }
}

/// A thread for each other node, with a queue of what it has to send.
fn start_senders(peer_ids: &[NodeId], addrs: &[String], hello: &str) -> io::Result<HashMap<NodeId, SyncSender<Envelope>>> {
    let mut queues = HashMap::new();
    for peer in peer_ids {
        let (queue, unsent) = sync_channel(MAX_UNSENT);
        let (addr, hello) = (addrs[usize::from(*peer)].clone(), hello.to_string());
        thread::Builder::new().spawn(move || send_all(&addr, &hello, unsent))?;
        queues.insert(*peer, queue);
    }
    Ok(queues)
}

/// Sends messages to one peer, one at a time. While the peer is away they are dropped, so
/// that it doesn't get a pile of old ones when it is back.
fn send_all(addr: &str, hello: &str, unsent: Receiver<Envelope>) {
    let mut conn: Option<TcpStream> = None;
    for env in unsent {
        let frame = encode_frame(&encode_message(&env)).expect("MAX_LINE leaves room for a message");
        // The peer may have restarted since the last message. Then a new connection works.
        conn = conn
            .and_then(|old| send(old, &frame).ok())
            .or_else(|| connect(addr, hello).and_then(|new| send(new, &frame)).ok());
    }
}

/// Gives the connection back if the message arrived.
fn send(mut conn: TcpStream, frame: &[u8]) -> io::Result<TcpStream> {
    conn.write_all(frame)?;
    let mut answer = [0];
    conn.read_exact(&mut answer)?;
    if answer != [ACK] {
        return Err(io::Error::other("this is no node of our cluster"));
    }
    Ok(conn)
}

/// A name can stand for several hosts. The first one that answers is taken.
fn connect_to_any(addr: &str) -> io::Result<TcpStream> {
    let mut result = Err(io::Error::other("the address has no host"));
    for addr in addr.to_socket_addrs()? {
        result = TcpStream::connect_timeout(&addr, CONNECT_WAIT);
        if result.is_ok() {
            break;
        }
    }
    result
}

fn connect(addr: &str, hello: &str) -> io::Result<TcpStream> {
    let mut conn = connect_to_any(addr)?;
    // On one machine, a call to a free port can be given that same port to call from. It
    // then reaches itself, and would keep the peer from getting its port back.
    if conn.local_addr()? == conn.peer_addr()? {
        return Err(io::Error::other("connected to itself"));
    }
    conn.set_nodelay(true)?;
    conn.set_read_timeout(Some(ACK_WAIT))?;
    conn.set_write_timeout(Some(ACK_WAIT))?;
    conn.write_all(format!("{hello}\n").as_bytes())?;
    Ok(conn)
}

/// `from to tag`, the numbers of the message as `u64`s, then for each entry its term, its
/// length and its data. Nodes with the program from before read and write the same (N7).
// rule: N7 v1
fn encode_message(env: &Envelope) -> Vec<u8> {
    let (tag, numbers, entries) = match &env.msg {
        Msg::RequestVote { term, last_index, last_term } => (1, vec![*term, *last_index, *last_term], &[][..]),
        Msg::Vote { term, granted } => (2, vec![*term, u64::from(*granted)], &[][..]),
        Msg::Append { term, prev_index, prev_term, entries, commit } => {
            (3, vec![*term, *prev_index, *prev_term, *commit], &entries[..])
        }
        Msg::AppendReply { term, ok, match_index } => (4, vec![*term, u64::from(*ok), *match_index], &[][..]),
    };
    let mut out = vec![env.from, env.to, tag];
    out.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
    for entry in entries {
        out.extend(entry.term.to_le_bytes());
        out.extend((entry.data.len() as u64).to_le_bytes());
        out.extend(&entry.data);
    }
    out
}

fn decode_message(bytes: &[u8]) -> Option<Envelope> {
    let ([from, to, tag], mut rest) = bytes.split_first_chunk()?;
    let msg = take_msg(*tag, &mut rest)?;
    rest.is_empty().then_some(Envelope { from: *from, to: *to, msg })
}

fn take_msg(tag: u8, rest: &mut &[u8]) -> Option<Msg> {
    Some(match tag {
        1 => {
            let [term, last_index, last_term] = take_numbers(rest)?;
            Msg::RequestVote { term, last_index, last_term }
        }
        2 => {
            let [term, granted] = take_numbers(rest)?;
            Msg::Vote { term, granted: granted == 1 }
        }
        3 => {
            let [term, prev_index, prev_term, commit] = take_numbers(rest)?;
            Msg::Append { term, prev_index, prev_term, entries: take_entries(rest)?, commit }
        }
        4 => {
            let [term, ok, match_index] = take_numbers(rest)?;
            Msg::AppendReply { term, ok: ok == 1, match_index }
        }
        _ => return None,
    })
}

/// Entries have no count: they go on to the end of the message.
fn take_entries(rest: &mut &[u8]) -> Option<Vec<Entry>> {
    let mut entries = Vec::new();
    while !rest.is_empty() {
        let [term, len] = take_numbers(rest)?;
        let (data, tail) = rest.split_at_checked(usize::try_from(len).ok()?)?;
        entries.push(Entry { term, data: data.to_vec() });
        *rest = tail;
    }
    Some(entries)
}

fn take_numbers<const N: usize>(rest: &mut &[u8]) -> Option<[u64; N]> {
    let mut numbers = [0; N];
    for number in &mut numbers {
        let (bytes, tail) = rest.split_first_chunk()?;
        *number = u64::from_le_bytes(*bytes);
        *rest = tail;
    }
    Some(numbers)
}
