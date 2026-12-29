use crate::{disk::Disk, store::Error};
use std::marker::PhantomData;
pub type NodeId = u8;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry { pub term: u64, pub data: Vec<u8> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    RequestVote { term: u64, last_index: u64, last_term: u64 },
    Vote { term: u64, granted: bool },
    Append { term: u64, prev_index: u64, prev_term: u64, entries: Vec<Entry>, commit: u64 },
    AppendReply { term: u64, ok: bool, match_index: u64 },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope { pub from: NodeId, pub to: NodeId, pub msg: Msg }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role { Follower, Candidate, Leader }
pub struct Node<D>(PhantomData<D>);
impl<D: Disk> Node<D> {
    pub fn open(_: NodeId, _: Vec<NodeId>, _: D) -> Result<Self, Error> { todo!() }
    pub fn campaign(&mut self) -> Result<Vec<Envelope>, Error> { todo!() }
    pub fn heartbeat(&mut self) -> Result<Vec<Envelope>, Error> { todo!() }
    pub fn propose(&mut self, _: Vec<u8>) -> Result<(u64, Vec<Envelope>), Error> { todo!() }
    pub fn step(&mut self, _: Envelope) -> Result<Vec<Envelope>, Error> { todo!() }
    pub fn role(&self) -> Role { todo!() }
    pub fn term(&self) -> u64 { todo!() }
    pub fn voted_for(&self) -> Option<NodeId> { todo!() }
    pub fn commit_index(&self) -> u64 { todo!() }
    pub fn last_index(&self) -> u64 { todo!() }
    pub fn entry(&self, _: u64) -> Option<&Entry> { todo!() }
    pub fn into_disk(self) -> D { todo!() }
}
