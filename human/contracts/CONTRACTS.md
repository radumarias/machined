> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file, before any code exists. No person wrote or approved this text.

# Contracts

Version 1. Every rule has an ID. Tests, decisions and pull requests refer to rules by ID.
Signatures are part of the contract. How the inside works is up to the author.

## 0. The world: `Disk`

The code reaches storage only through `minikv::disk::Disk` (given, in `disk.rs`).

* `append` and `truncate` change a file. They are lost in a crash unless `sync(name)` ran after them.
* A crash keeps some prefix of the unsynced changes of a file. The last surviving append can be
  torn: cut short, or with its tail turned into zeros or garbage.
* Creating, renaming or removing a file is lost in a crash unless `sync_dir()` ran after it, even if
  the file's content was synced. `rename` replaces the target in one step.
* Any call can return an I/O error. After a failed `sync` nobody knows what reached the disk, and a later `sync` of the same file may say `Ok` without repairing it. A later `sync_dir` does repair an earlier failed one.

## 1. Codec: `minikv::codec`

```rust
pub const MAX_PAYLOAD: usize = 1 << 20;
pub const MAX_KEY: usize = 1024;
pub enum CodecError { Incomplete, Corrupt, TooLarge }           // Debug, Clone, Copy, PartialEq, Eq
pub enum Op { Put { key: Vec<u8>, value: Vec<u8> }, Delete { key: Vec<u8> } } // Debug, Clone, PartialEq, Eq
pub struct Record { pub seq: u64, pub ops: Vec<Op> }            // Debug, Clone, PartialEq, Eq
pub fn crc32(data: &[u8]) -> u32;                               // CRC-32/ISO-HDLC, as in zip and PNG
pub fn encode_frame(payload: &[u8]) -> Result<Vec<u8>, CodecError>;
pub fn decode_frame(buf: &[u8]) -> Result<(&[u8], usize), CodecError>; // payload, bytes consumed
pub fn encode_record(rec: &Record) -> Result<Vec<u8>, CodecError>;     // the payload, without a frame
pub fn decode_record(payload: &[u8]) -> Result<Record, CodecError>;
```

Layout, all integers little endian:

```
frame   = len:u32  crc:u32  payload[len]        crc = crc32(len bytes ++ payload)
record  = seq:u64  count:u32  op*count
op      = 1:u8  klen:u16  key  vlen:u32  value  (put)
        | 2:u8  klen:u16  key                   (delete)
```

* **C1 Round trip.** Decoding what was encoded gives back the same value, and `decode_frame` reports exactly the bytes the frame used, whatever follows it.
* **C2 Total.** Decoding never panics, never reads out of bounds and never allocates more than the input justifies, for any bytes.
* **C3 Short input.** Every strict prefix of a valid frame decodes to `Incomplete`.
* **C4 Damage.** Changing any single byte of a frame's crc or payload gives `Corrupt`. A `len` above `MAX_PAYLOAD` is `Corrupt`, even in a short buffer.
* **C5 One form.** If `decode_record(b)` is `Ok(r)`, then `encode_record(&r)` is `b`. So trailing bytes, unknown tags, empty keys and keys over `MAX_KEY` are `Corrupt`.
* **C6 Limits.** Encoding returns `TooLarge` for a payload over `MAX_PAYLOAD`, a key over `MAX_KEY` or an empty key.

## 2. Store: `minikv::store`

```rust
pub enum Error { Invalid(&'static str), Corrupt(String), Io(std::io::Error), Poisoned }  // Debug, Display, std::error::Error
impl<D: Disk> Store<D> {
    pub fn open(disk: D) -> Result<Self, Error>;
    pub fn get(&self, key: &[u8]) -> Option<&[u8]>;
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<u64, Error>;    // the write's seq
    pub fn delete(&mut self, key: &[u8]) -> Result<u64, Error>;
    pub fn write(&mut self, ops: Vec<Op>) -> Result<u64, Error>;              // a batch
    pub fn sync(&mut self) -> Result<(), Error>;
    pub fn compact(&mut self) -> Result<(), Error>;
    pub fn scan(&self, from: &[u8], to: Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)>; // from <= key < to, in order
    pub fn last_seq(&self) -> u64;                                           // 0 when empty
    pub fn into_disk(self) -> D;
}
```

The log is the file `wal`: one frame per write, each holding one `Record`. Other file names are the author's choice.

* **S1 Same answers.** With no crash, every call answers as the reference store does.
* **S2 Numbering.** Each accepted write gets the next `seq`, from 1, with no gaps, also after a reopen or a compaction. A rejected write uses none.
* **S3 Crash.** After a crash and reopen, the state is exactly the first `p` writes for some `p`, with `last_seq() == p`. No write is half there.
* **S4 Durable.** That `p` is at least the `last_seq` at the last `sync` that returned `Ok`.
* **S5 All or nothing.** A batch is one write: all its operations are there, or none. An empty batch, or one with an invalid operation or too much data, is `Invalid` and changes nothing.
* **S6 Damage is reported.** If any byte of the synced log was damaged, `open` returns `Corrupt`. It never drops synced writes silently. This holds for damage in one place: if two files are damaged at once, `open` may miss it.
* **S7 Failed disk.** After any disk call fails, every later `put`, `delete`, `write`, `sync` and `compact` returns `Poisoned` until the store is reopened. Reads may go on.
* **S8 Compaction.** `compact` changes no answer, keeps `last_seq`, makes all accepted writes durable, and leaves the `wal` file empty. A crash at any point inside it obeys S3 and S4.
* **S9 Any log.** `open` never panics, whatever bytes the files hold.

## 3. Group commit: `minikv::group`

```rust
pub trait LogSink { fn append(&mut self, data: &[u8]) -> io::Result<()>; fn sync(&mut self) -> io::Result<()>; }
impl<S: LogSink> GroupCommit<S> {
    pub fn new(sink: S) -> Self;
    pub fn commit(&self, data: Vec<u8>) -> Result<(), GroupError>;  // called from many threads
    pub fn into_sink(self) -> S;
}
pub struct GroupError;   // Debug, Clone, PartialEq, Eq
```

* **G1 Durable before Ok.** `commit` returns `Ok` only after a `sync` that began after this data was appended, and that succeeded.
* **G2 Once, whole.** Each accepted item reaches the sink exactly once, in one `append` call of its own.
* **G3 No stuck thread.** Every `commit` returns.
* **G4 Failure is shared.** After the sink fails once, the sink is not called again and every later `commit` returns `GroupError`. A `commit` that is still waiting returns `Ok` if a sync already made its data durable (G1), and `GroupError` if not. So `GroupError` means "maybe in the log", never "not in the log".
* **G5 Grouping.** The sink's `sync` runs without holding the lock that `commit` needs to queue data, so that one sync can serve many threads.

## 4. Replication: `minikv::raft`

A small Raft: elections and log replication. No membership change, no log compaction, no timers. The caller decides when an election starts and carries the messages, so there is no clock and no network inside.

```rust
pub type NodeId = u8;
pub struct Entry { pub term: u64, pub data: Vec<u8> }                       // Debug, Clone, PartialEq, Eq
pub enum Msg {                                                              // Debug, Clone, PartialEq, Eq
    RequestVote { term: u64, last_index: u64, last_term: u64 },
    Vote        { term: u64, granted: bool },
    Append      { term: u64, prev_index: u64, prev_term: u64, entries: Vec<Entry>, commit: u64 },
    AppendReply { term: u64, ok: bool, match_index: u64 },
}
pub struct Envelope { pub from: NodeId, pub to: NodeId, pub msg: Msg }       // Debug, Clone, PartialEq, Eq
pub enum Role { Follower, Candidate, Leader }                               // Debug, Clone, Copy, PartialEq, Eq
impl<D: Disk> Node<D> {
    pub fn open(id: NodeId, peers: Vec<NodeId>, disk: D) -> Result<Self, Error>; // peers excludes id
    pub fn campaign(&mut self) -> Result<Vec<Envelope>, Error>;    // the election timer fired; a leader ignores it
    pub fn heartbeat(&mut self) -> Result<Vec<Envelope>, Error>;   // a leader sends Append to every peer; others send nothing
    pub fn propose(&mut self, data: Vec<u8>) -> Result<(u64, Vec<Envelope>), Error>; // Invalid("not leader") if not leader
    pub fn step(&mut self, env: Envelope) -> Result<Vec<Envelope>, Error>;
    pub fn role(&self) -> Role;           pub fn term(&self) -> u64;
    pub fn voted_for(&self) -> Option<NodeId>;   // in the current term
    pub fn commit_index(&self) -> u64;    pub fn last_index(&self) -> u64;     // the first entry has index 1
    pub fn entry(&self, index: u64) -> Option<&Entry>;
    pub fn into_disk(self) -> D;
}
```

Its log is the file `raft`. How it is laid out is the author's choice, but every record is a codec frame.

* **R1 One leader.** At most one node is leader in any term.
* **R2 Same prefix.** If two logs hold an entry with the same index and term, they are the same up to that index.
* **R3 Committed stays.** An entry that any node ever reported as committed is in the log of every later leader, and never changes on any node that reported it.
* **R4 Persist first.** Term, vote and log changes are synced before any message that depends on them is returned. A restarted node keeps its term, vote and every entry it acknowledged. Its commit index restarts at 0.
* **R5 Own term only.** A leader moves its commit index only to an entry of its own term, once a majority, itself included, has it.
* **R6 Old news is harmless.** Messages can be lost, repeated, delayed and reordered. An old `Append` never removes an entry that matches it, and `match_index` covers only what that message proved: `prev_index` plus its entries, or 0 when `ok` is false.
* **R7 Damage and failure.** S6, S7 and S9 hold for the `raft` file and for `Node` too. Proposing data that does not fit in one frame is `Invalid` and changes nothing.

## 5. Command line: the `minikv` program

`minikv <dir> <command>` works on the store in the folder `dir`, which it creates if needed, through `minikv::disk::FsDisk` (`FsDisk::open(dir) -> io::Result<FsDisk>`), the `Disk` for real files.

| Command | Prints | Exit code |
|---|---|---|
| `put K V`, `del K` | `ok <seq>`, after a sync | 0 |
| `get K` | the value | 0, or 1 and nothing if missing |
| `scan` | a line `K<tab>V` for each pair, in order | 0 |
| `compact` | `ok <last seq>` | 0 |
| `load` | reads the lines `put K V`, `del K` and `compact`, and prints `ok <seq>` for each, after a sync | 0 |

Wrong usage exits with 2, a store error with 3 and a message on stderr.

* **E1 Acknowledged means durable.** What was printed as `ok` is there after `kill -9` or a power cut.

## 6. A node: `minikv <dir> node <id> <addr>,<addr>,...`

One member of a replicated store, as a real process. `<id>` is its place in the list of addresses, from 0. It listens on its own address for the other nodes and for clients. It runs `raft` and, on top, a `Store` that gets the committed entries in order. The election timeout is random, 150 to 300 ms, and a leader sends a heartbeat every 50 ms.

A client connects over TCP and sends lines. Each gets one line back:

| Line | Answer |
|---|---|
| `put K V`, `del K` | `ok <index>` once it is committed, or `retry` if this node isn't the leader or can't commit it now. After `retry` the write may still happen, so sending it again can apply it twice |
| `get K` | `value V` or `none`, from this node's own store, which may be behind |
| `status` | `<role> <term> <commit index> <applied index>`, with the role as `leader`, `follower` or `candidate` |

How nodes talk to each other is the author's choice. All nodes must be given the same list of addresses, letter by letter. While a folder belongs to a node, `put`, `del` and `load` on it are refused with exit code 3, because a write outside `raft` would break N2.

* **N1 Acknowledged means replicated.** A write answered with `ok` is in the store of every later leader, even if any one node is killed at any moment and its files stay.
* **N2 Same order.** All nodes apply the same writes in the same order, each exactly once, also after a restart.
* **N3 Keeps working.** With a majority up, the cluster elects a leader and accepts writes again within 5 seconds.
* **N4 Bad input.** A wrong line, a broken connection or garbage on the port never stops a node. A wrong line gets `error`.
* **N5 Limits.** A node takes at most 64 incoming connections at once and closes any further one right away. The other nodes always have room, even if that means a few more. A client that sends no complete line for 10 seconds is closed. When few places are left, that time may be much shorter, so that idle clients can't lock others out. A leader holds at most 1 MiB or 1,024 entries that are not yet committed. Beyond that it answers `retry` at once and adds nothing to its log, except for the one empty entry a new leader needs. A folder that holds a plain store is refused with exit code 3, and nothing in it changes. When another node gives a different list of addresses, the node says so on stderr.

**Out of scope for a node:** a cluster in which old and new versions of the program run together, links with a round trip above 10 ms, and forged messages between nodes. The port must only be reachable by trusted nodes and clients.
