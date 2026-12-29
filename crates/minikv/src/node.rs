//! One member of a replicated store as a process: `raft` decides the order of the writes,
//! the `Store` gets them in that order. Rules N1 to N4.
//!
//! One thread, `Member::run`, owns both and never waits for the network. Every connection
//! has a thread that turns bytes into `Event`s, and every other node has one that sends to it.
//!
//! Nodes and clients use the same port. A connection between nodes goes one way: a line
//! with the list of addresses, then codec frames with one message each. The receiver
//! answers each frame with `ACK`.
//!
//! The entry at index `i` holds a codec `Record` with the seq `i`, and becomes write `i` of
//! the store. So `last_seq` says how far the store is, also after a restart (N2).

use crate::codec::{decode_frame, decode_record, encode_frame, encode_record, CodecError, Op, Record, MAX_KEY, MAX_PAYLOAD};
use crate::disk::FsDisk;
use crate::raft::{Entry, Envelope, Msg, Node, NodeId, Role};
use crate::store::{Error, Store};
use std::collections::HashMap;
use std::convert::Infallible;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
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

const MAX_EVENTS: usize = 64;
const MAX_UNSENT: usize = 16;
/// Leaves room for what a record and a message add, so that a write that was read always
/// fits in a frame, on disk and on the way to the other nodes.
const MAX_LINE: usize = MAX_PAYLOAD - 128;

const ACK: u8 = 6;
/// No client can name this key, because a line can't contain it.
const NO_KEY: &[u8] = b"\n";

enum Event {
    Peer(Envelope),
    Client(Request, Sender<Vec<u8>>),
}

enum Request {
    Write(Op),
    Get(Vec<u8>),
    Status,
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
    /// The next heartbeat of a leader, the next election of any other node.
    deadline: Instant,
}

/// Runs node `id` of the cluster at `addrs`. Returns only if its disk or its port fails.
pub fn run(dir: &Path, id: NodeId, addrs: &[String]) -> Result<Infallible, Error> {
    let peer_ids: Vec<NodeId> = (0..=NodeId::MAX).take(addrs.len()).filter(|p| *p != id).collect();
    let raft = Node::open(id, peer_ids.clone(), FsDisk::open(dir)?)?;
    let store = Store::open(FsDisk::open(dir)?)?;
    // Raft has an entry on disk before the store gets it (R4).
    if store.last_seq() > raft.last_index() {
        return Err(Error::Corrupt("the store has writes that are not in the raft log".into()));
    }

    let listener = bind(&addrs[usize::from(id)])?;
    // Ports get reused. The list keeps out nodes that belong to another cluster.
    let hello = format!("minikv-node {}", addrs.join(","));
    let mut peers = HashMap::new();
    for peer in peer_ids {
        let (queue, unsent) = sync_channel(MAX_UNSENT);
        let (addr, hello) = (addrs[usize::from(peer)].clone(), hello.clone());
        thread::Builder::new().spawn(move || send_all(&addr, &hello, unsent))?;
        peers.insert(peer, queue);
    }
    let (events, inbox) = sync_channel(MAX_EVENTS);
    thread::Builder::new().spawn(move || accept(listener, &hello, events))?;

    let mut member = Member { raft, store, peers, waiting: Vec::new(), deadline: Instant::now() };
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
                match event {
                    Event::Peer(env) => self.step(env)?,
                    Event::Client(request, client) => self.serve(request, client)?,
                }
                self.settle()?;
            }
            if Instant::now() >= self.deadline {
                self.timer_fired()?;
                self.settle()?;
            }
        }
    }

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
                self.propose(Op::Delete { key: NO_KEY.to_vec() })?;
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

    fn propose(&mut self, op: Op) -> Result<u64, Error> {
        let record = Record { seq: self.raft.last_index() + 1, ops: vec![op] };
        let data = encode_record(&record).map_err(|_| Error::Invalid("the write is too large"))?;
        let (index, out) = self.raft.propose(data)?;
        self.send(out);
        Ok(index)
    }

    fn send(&self, out: Vec<Envelope>) {
        for env in out {
            // A full queue means a slow peer. Raft copes with lost messages (R6).
            let _ = self.peers[&env.to].try_send(env);
        }
    }

    fn serve(&mut self, request: Request, client: Sender<Vec<u8>>) -> Result<(), Error> {
        let answer = match request {
            Request::Write(op) if self.raft.role() == Role::Leader => match self.propose(op) {
                Ok(index) => {
                    let until = Instant::now() + COMMIT_WAIT;
                    self.waiting.push(Waiting { index, term: self.raft.term(), until, client });
                    return Ok(());
                }
                Err(Error::Invalid(_)) => b"error".to_vec(),
                Err(e) => return Err(e),
            },
            Request::Write(_) => b"retry".to_vec(),
            Request::Get(key) => self.store.get(&key).map_or(b"none".to_vec(), |value| [b"value ", value].concat()),
            Request::Status => {
                let role = match self.raft.role() {
                    Role::Leader => "leader",
                    Role::Follower => "follower",
                    Role::Candidate => "candidate",
                };
                let (term, commit, applied) = (self.raft.term(), self.raft.commit_index(), self.store.last_seq());
                format!("{role} {term} {commit} {applied}").into_bytes()
            }
        };
        // The client may be gone. That is its business.
        let _ = client.send(answer);
        Ok(())
    }

    /// Applies what is newly committed, then answers the clients whose write is decided.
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

fn bind(addr: &str) -> io::Result<TcpListener> {
    let start = Instant::now();
    loop {
        match TcpListener::bind(addr) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && start.elapsed() < BIND_WAIT => {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

fn accept(listener: TcpListener, hello: &str, events: SyncSender<Event>) {
    for conn in listener.incoming() {
        let (hello, events) = (hello.to_string(), events.clone());
        // Out of files or threads: only this connection is lost, not the node (N4).
        let started = conn.and_then(|conn| thread::Builder::new().spawn(move || receive(conn, &hello, &events)));
        if started.is_err() {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Serves one connection until it ends or breaks. Either way only this thread cares (N4).
fn receive(conn: TcpStream, hello: &str, events: &SyncSender<Event>) -> Option<()> {
    conn.set_nodelay(true).ok()?;
    let mut conn = BufReader::new(conn);
    loop {
        let line = read_line(&mut conn).ok()??;
        if line == hello.as_bytes() {
            return receive_messages(conn, events);
        }
        let mut answer = match parse(&line) {
            Some(request) => {
                let (client, answer) = channel();
                events.send(Event::Client(request, client)).ok()?;
                answer.recv().ok()?
            }
            None => b"error".to_vec(),
        };
        answer.push(b'\n');
        conn.get_mut().write_all(&answer).ok()?;
    }
}

/// The next line, `None` at the end. A last line without its newline may have been cut
/// short, so it doesn't count. A line that is too long comes back as an empty, wrong one.
fn read_line(conn: &mut BufReader<TcpStream>) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    conn.take(MAX_LINE as u64 + 1).read_until(b'\n', &mut line)?;
    if line.pop_if(|b| *b == b'\n').is_some() {
        return Ok(Some(line));
    }
    if line.len() <= MAX_LINE {
        return Ok(None);
    }
    conn.skip_until(b'\n')?;
    Ok(Some(Vec::new()))
}

/// Like `load` on the command line, only the value may hold spaces.
fn parse(line: &[u8]) -> Option<Request> {
    let mut words = line.splitn(3, |b| *b == b' ');
    let (command, key, value) = (words.next()?, words.next(), words.next());
    if key.is_some_and(|key| !(1..=MAX_KEY).contains(&key.len())) {
        return None;
    }
    let key = key.map(<[u8]>::to_vec);
    match (command, key, value) {
        (b"put", Some(key), Some(value)) => Some(Request::Write(Op::Put { key, value: value.to_vec() })),
        (b"del", Some(key), None) => Some(Request::Write(Op::Delete { key })),
        (b"get", Some(key), None) => Some(Request::Get(key)),
        (b"status", None, None) => Some(Request::Status),
        _ => None,
    }
}

fn receive_messages(mut conn: BufReader<TcpStream>, events: &SyncSender<Event>) -> Option<()> {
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

fn connect(addr: &str, hello: &str) -> io::Result<TcpStream> {
    let mut result = Err(io::Error::other("the address has no host"));
    for addr in addr.to_socket_addrs()? {
        result = TcpStream::connect_timeout(&addr, CONNECT_WAIT);
        if result.is_ok() {
            break;
        }
    }
    let mut conn = result?;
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
/// length and its data.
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
    let mut number = || take_number(&mut rest);
    let mut msg = match tag {
        1 => Msg::RequestVote { term: number()?, last_index: number()?, last_term: number()? },
        2 => Msg::Vote { term: number()?, granted: number()? == 1 },
        3 => {
            let (term, prev_index, prev_term, commit) = (number()?, number()?, number()?, number()?);
            Msg::Append { term, prev_index, prev_term, entries: Vec::new(), commit }
        }
        4 => Msg::AppendReply { term: number()?, ok: number()? == 1, match_index: number()? },
        _ => return None,
    };
    if let Msg::Append { entries, .. } = &mut msg {
        while !rest.is_empty() {
            let term = take_number(&mut rest)?;
            let len = usize::try_from(take_number(&mut rest)?).ok()?;
            let (data, tail) = rest.split_at_checked(len)?;
            entries.push(Entry { term, data: data.to_vec() });
            rest = tail;
        }
    }
    rest.is_empty().then_some(Envelope { from: *from, to: *to, msg })
}

fn take_number(rest: &mut &[u8]) -> Option<u64> {
    let (number, tail) = rest.split_first_chunk()?;
    *rest = tail;
    Some(u64::from_le_bytes(*number))
}
