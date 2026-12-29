//! Elections and log replication: rules R1 to R7.
//!
//! The file `raft` only grows. Each codec frame in it is one record: a term with the vote
//! cast in it, or an entry with its index. An entry at an index that is already taken
//! replaces everything from there on, so cutting a conflict off needs no step of its own.
//!
//! A bad frame at the end of `raft` can be a write that a crash cut short, which is fine,
//! or damage to something this node promised, which is not. The bytes alone can't tell.
//! So the file `raft.synced` notes how long `raft` was after each sync, before any message
//! goes out: below that length every bad byte is damage (S6), above it nothing was promised.

use crate::codec::{decode_frame, encode_frame, MAX_PAYLOAD};
use crate::{disk::Disk, store::Error};
use std::io;

const LOG: &str = "raft";
const MARKS: &str = "raft.synced";
const MARK_FRAME: usize = 16;

const TERM: u8 = 1; // TERM term:u64 [vote:u8]
const ENTRY: u8 = 2; // ENTRY index:u64 term:u64 data
const ENTRY_HEADER: usize = 17;

/// About how many bytes of entries one `Append` carries, so that a peer that is far
/// behind is not sent the whole log at once.
const MAX_BATCH: usize = 64 << 10;

pub type NodeId = u8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub term: u64,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    RequestVote { term: u64, last_index: u64, last_term: u64 },
    Vote { term: u64, granted: bool },
    Append { term: u64, prev_index: u64, prev_term: u64, entries: Vec<Entry>, commit: u64 },
    AppendReply { term: u64, ok: bool, match_index: u64 },
}

impl Msg {
    fn term(&self) -> u64 {
        match self {
            Msg::RequestVote { term, .. } | Msg::Vote { term, .. } | Msg::Append { term, .. } | Msg::AppendReply { term, .. } => *term,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub from: NodeId,
    pub to: NodeId,
    pub msg: Msg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Follower,
    Candidate,
    Leader,
}

/// What this node knows of another one. It only counts in the current term.
#[derive(Debug)]
struct Peer {
    id: NodeId,
    voted_for_us: bool,
    /// Its log is known to match ours up to here.
    matched: u64,
    /// The next entry to send. Above `matched + 1` it is still a guess.
    next: u64,
}

#[derive(Debug)]
pub struct Node<D> {
    id: NodeId,
    peers: Vec<Peer>,
    disk: D,
    term: u64,
    vote: Option<NodeId>,
    log: Vec<Entry>,
    role: Role,
    commit: u64,
    /// Frames for changes made in memory but not yet on disk. `save` writes them.
    unsaved: Vec<u8>,
    file_len: u64,
    poisoned: bool,
}

impl<D: Disk> Node<D> {
    pub fn open(id: NodeId, peers: Vec<NodeId>, disk: D) -> Result<Self, Error> {
        let file = disk.read(LOG).map_err(Error::Io)?.unwrap_or_default();
        let marks = disk.read(MARKS).map_err(Error::Io)?;
        // `prepare` makes the marks durable before the log gets its first byte.
        if marks.is_none() && !file.is_empty() {
            return Err(Error::Corrupt("raft has records but raft.synced is missing".into()));
        }
        let marks = marks.unwrap_or_default();

        let mut synced = 0;
        let marks_end = replay(&marks, |mark| {
            synced = u64::from_le_bytes(mark.try_into().ok()?);
            Some(())
        })?;
        // Marks are written one at a time, so a crash can spoil only the last one. If that
        // one was damaged instead, nothing is lost: the frames it covered are still read.
        if marks.len() - marks_end > MARK_FRAME {
            return Err(Error::Corrupt(format!("bad frame at byte {marks_end} of raft.synced")));
        }

        let peers = peers.into_iter().map(|id| Peer { id, voted_for_us: false, matched: 0, next: 1 }).collect();
        let mut node = Node {
            id,
            peers,
            disk,
            term: 0,
            vote: None,
            log: Vec::new(),
            role: Role::Follower,
            commit: 0,
            unsaved: Vec::new(),
            file_len: 0,
            poisoned: false,
        };
        let file_end = replay(&file, |record| node.load(record))?;
        node.file_len = file_end as u64;
        if node.file_len < synced {
            return Err(Error::Corrupt(format!("bad frame at byte {file_end} of raft, which was synced up to byte {synced}")));
        }

        let new_mark = (node.file_len != synced).then_some(node.file_len);
        prepare(&mut node.disk, (file_end, file.len()), (marks_end, marks.len()), new_mark).map_err(Error::Io)?;
        Ok(node)
    }

    pub fn campaign(&mut self) -> Result<Vec<Envelope>, Error> {
        self.check_disk()?;
        if self.role == Role::Leader {
            return Ok(vec![]);
        }
        let term = self.term.checked_add(1).ok_or(Error::Invalid("no terms left"))?;
        self.set_term(term, Some(self.id));
        self.role = Role::Candidate;
        self.peers.iter_mut().for_each(|p| p.voted_for_us = false);
        self.save()?;
        self.lead_if_elected();
        let ask = Msg::RequestVote { term, last_index: self.last_index(), last_term: self.last_term() };
        Ok(self.peers.iter().map(|p| self.envelope(p.id, ask.clone())).collect())
    }

    pub fn heartbeat(&mut self) -> Result<Vec<Envelope>, Error> {
        self.check_disk()?;
        Ok(self.append_to_all())
    }

    pub fn propose(&mut self, data: Vec<u8>) -> Result<(u64, Vec<Envelope>), Error> {
        self.check_disk()?;
        if self.role != Role::Leader {
            return Err(Error::Invalid("not leader"));
        }
        if !fits_in_a_frame(&data) {
            return Err(Error::Invalid("data too large"));
        }
        let index = self.last_index() + 1;
        self.set_entry(index, Entry { term: self.term, data });
        self.save()?;
        self.advance_commit();
        Ok((index, self.append_to_all()))
    }

    pub fn step(&mut self, env: Envelope) -> Result<Vec<Envelope>, Error> {
        self.check_disk()?;
        let Envelope { from, to, msg } = env;
        let Some(peer) = self.peers.iter().position(|p| p.id == from) else { return Ok(vec![]) };
        if to != self.id {
            return Ok(vec![]);
        }
        if matches!(&msg, Msg::Append { entries, .. } if !entries.iter().all(|e| fits_in_a_frame(&e.data))) {
            return Err(Error::Invalid("entry too large"));
        }

        if msg.term() > self.term {
            self.set_term(msg.term(), None);
            self.role = Role::Follower;
        }
        let current = msg.term() == self.term;
        let out = match msg {
            Msg::RequestVote { last_index, last_term, .. } => {
                // R3: a voter's log may not be ahead, or a committed entry could get lost.
                let up_to_date = (last_term, last_index) >= (self.last_term(), self.last_index());
                let granted = current && up_to_date && self.vote.is_none_or(|v| v == from);
                if granted && self.vote.is_none() {
                    self.set_term(self.term, Some(from));
                }
                vec![self.envelope(from, Msg::Vote { term: self.term, granted })]
            }
            Msg::Vote { granted, .. } => {
                if current && granted && self.role == Role::Candidate {
                    self.peers[peer].voted_for_us = true;
                    self.lead_if_elected();
                    self.append_to_all()
                } else {
                    vec![]
                }
            }
            Msg::Append { prev_index, prev_term, entries, commit, .. } => {
                if current {
                    self.role = Role::Follower;
                }
                let ok = current && self.term_at(prev_index) == Some(prev_term);
                let match_index = if ok { self.accept(prev_index, entries, commit)? } else { 0 };
                vec![self.envelope(from, Msg::AppendReply { term: self.term, ok, match_index })]
            }
            Msg::AppendReply { ok, match_index, .. } => {
                if current && self.role == Role::Leader && self.note_reply(peer, ok, match_index) {
                    vec![self.envelope(from, self.append_for(&self.peers[peer]))]
                } else {
                    vec![]
                }
            }
        };
        self.save()?;
        Ok(out)
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn term(&self) -> u64 {
        self.term
    }

    /// The vote in the current term.
    pub fn voted_for(&self) -> Option<NodeId> {
        self.vote
    }

    pub fn commit_index(&self) -> u64 {
        self.commit
    }

    pub fn last_index(&self) -> u64 {
        self.log.len() as u64
    }

    /// The first entry has index 1.
    pub fn entry(&self, index: u64) -> Option<&Entry> {
        self.log.get(usize::try_from(index.checked_sub(1)?).ok()?)
    }

    pub fn into_disk(self) -> D {
        self.disk
    }

    fn last_term(&self) -> u64 {
        self.log.last().map_or(0, |e| e.term)
    }

    /// Index 0 stands for the empty log, which every node agrees on.
    fn term_at(&self, index: u64) -> Option<u64> {
        if index == 0 { Some(0) } else { self.entry(index).map(|e| e.term) }
    }

    fn envelope(&self, to: NodeId, msg: Msg) -> Envelope {
        Envelope { from: self.id, to, msg }
    }

    /// Takes the entries of a leader whose log matches ours at `prev`. Returns how far the
    /// logs are now known to be the same.
    fn accept(&mut self, prev: u64, entries: Vec<Entry>, commit: u64) -> Result<u64, Error> {
        // R6: what comes after `prev` is only replaced from the first entry that differs.
        let known = self.log[prev as usize..].iter().zip(&entries).take_while(|(ours, new)| ours.term == new.term).count();
        let proved = prev + entries.len() as u64;
        for (index, entry) in (prev + 1..).zip(entries).skip(known) {
            self.set_entry(index, entry);
        }
        // R4: a commit index is a promise too, so the entries are saved first.
        self.save()?;
        // R6: entries of ours after `proved` may still be wrong.
        self.commit = self.commit.max(commit.min(proved));
        Ok(proved)
    }

    /// Learns from a reply to an `Append` of this term. Says whether to send the next one now.
    fn note_reply(&mut self, peer: usize, ok: bool, match_index: u64) -> bool {
        let last = self.last_index();
        let p = &mut self.peers[peer];
        if ok {
            let news = match_index > p.matched;
            p.matched = p.matched.max(match_index.min(last));
            p.next = p.matched + 1;
            let more = p.next <= last;
            self.advance_commit();
            return news && more;
        }
        // At `matched + 1` a refusal can only be an old one (R6). Before that, halving the
        // distance finds where the logs part in a few rounds.
        let guessing = p.next > p.matched + 1;
        if guessing {
            p.next = p.matched + 1 + (p.next - p.matched - 1) / 2;
        }
        guessing
    }

    fn lead_if_elected(&mut self) {
        let votes = 1 + self.peers.iter().filter(|p| p.voted_for_us).count();
        if votes * 2 > self.peers.len() + 1 {
            self.role = Role::Leader;
            let next = self.last_index() + 1;
            for p in &mut self.peers {
                p.matched = 0;
                p.next = next;
            }
        }
    }

    fn advance_commit(&mut self) {
        let mut have: Vec<u64> = self.peers.iter().map(|p| p.matched).chain([self.last_index()]).collect();
        have.sort_unstable_by(|a, b| b.cmp(a));
        let majority_has = have[have.len() / 2];
        // R5: an entry of an older term could still be replaced, even with a majority.
        if majority_has > self.commit && self.term_at(majority_has) == Some(self.term) {
            self.commit = majority_has;
        }
    }

    /// An `Append` for every peer, if this node leads.
    fn append_to_all(&self) -> Vec<Envelope> {
        if self.role != Role::Leader {
            return vec![];
        }
        self.peers.iter().map(|p| self.envelope(p.id, self.append_for(p))).collect()
    }

    fn append_for(&self, peer: &Peer) -> Msg {
        let prev_index = peer.next - 1;
        let mut size = 0;
        let entries = self.log[prev_index as usize..]
            .iter()
            .take_while(|e| {
                let first = size == 0;
                size += ENTRY_HEADER + e.data.len();
                first || size <= MAX_BATCH
            })
            .cloned()
            .collect();
        let prev_term = self.term_at(prev_index).expect("next is at most one past the end of the log");
        Msg::Append { term: self.term, prev_index, prev_term, entries, commit: self.commit }
    }

    fn set_term(&mut self, term: u64, vote: Option<NodeId>) {
        let mut record = vec![TERM];
        record.extend(term.to_le_bytes());
        record.extend(vote);
        self.unsaved.extend(frame(&record));
        (self.term, self.vote) = (term, vote);
    }

    fn set_entry(&mut self, index: u64, entry: Entry) {
        let mut record = vec![ENTRY];
        record.extend(index.to_le_bytes());
        record.extend(entry.term.to_le_bytes());
        record.extend(&entry.data);
        self.unsaved.extend(frame(&record));
        self.log.truncate(index as usize - 1);
        self.log.push(entry);
    }

    /// Applies one record of the file. `None` if this code can't have written it.
    fn load(&mut self, record: &[u8]) -> Option<()> {
        let (tag, rest) = record.split_first()?;
        let (number, rest) = rest.split_first_chunk()?;
        let number = u64::from_le_bytes(*number);
        match (*tag, rest) {
            (TERM, []) => (self.term, self.vote) = (number, None),
            (TERM, [vote]) => (self.term, self.vote) = (number, Some(*vote)),
            (ENTRY, _) if (1..=self.last_index() + 1).contains(&number) => {
                let (term, data) = rest.split_first_chunk()?;
                self.log.truncate(number as usize - 1);
                self.log.push(Entry { term: u64::from_le_bytes(*term), data: data.to_vec() });
            }
            _ => return None,
        }
        Some(())
    }

    /// S7: nobody knows what a failed disk call left behind, so the node stops for good.
    fn check_disk(&self) -> Result<(), Error> {
        if self.poisoned { Err(Error::Poisoned) } else { Ok(()) }
    }

    /// R4: runs before anything that depends on the changes leaves the node.
    fn save(&mut self) -> Result<(), Error> {
        if self.unsaved.is_empty() {
            return Ok(());
        }
        let frames = std::mem::take(&mut self.unsaved);
        self.file_len += frames.len() as u64;
        append_synced(&mut self.disk, &frames, self.file_len).map_err(|e| {
            self.poisoned = true;
            Error::Io(e)
        })
    }
}

fn fits_in_a_frame(data: &[u8]) -> bool {
    data.len() <= MAX_PAYLOAD - ENTRY_HEADER
}

fn frame(record: &[u8]) -> Vec<u8> {
    encode_frame(record).expect("the size was checked before")
}

/// Hands every whole frame to `load` and returns where they end. S9: a whole frame that
/// `load` doesn't know was not left by a crash.
fn replay(file: &[u8], mut load: impl FnMut(&[u8]) -> Option<()>) -> Result<usize, Error> {
    let mut end = 0;
    while let Ok((record, used)) = decode_frame(&file[end..]) {
        load(record).ok_or_else(|| Error::Corrupt(format!("unknown raft record at byte {end}")))?;
        end += used;
    }
    Ok(end)
}

/// The mark is written only once the frames are safe, so it never claims too much.
fn append_synced(disk: &mut impl Disk, frames: &[u8], len: u64) -> io::Result<()> {
    disk.append(LOG, frames)?;
    disk.sync(LOG)?;
    disk.append(MARKS, &frame(&len.to_le_bytes()))?;
    disk.sync(MARKS)
}

/// Makes what `open` read durable: the process may have died, without a power cut, before
/// it synced. `log` and `marks` are (end of the whole frames, length) of the two files.
fn prepare(disk: &mut impl Disk, log: (usize, usize), marks: (usize, usize), new_mark: Option<u64>) -> io::Result<()> {
    // Creates the files if they are missing, the marks first.
    disk.append(MARKS, &[])?;
    disk.append(LOG, &[])?;
    if log.0 < log.1 {
        disk.truncate(LOG, log.0 as u64)?;
    }
    disk.sync(LOG)?;
    if marks.0 < marks.1 {
        disk.truncate(MARKS, marks.0 as u64)?;
    }
    if let Some(len) = new_mark {
        disk.append(MARKS, &frame(&len.to_le_bytes()))?;
    }
    disk.sync(MARKS)?;
    disk.sync_dir()
}
