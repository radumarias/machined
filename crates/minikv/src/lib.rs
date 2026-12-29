//! A small crash-safe key-value store with replication.
//!
//! What each part must do is in `human/contracts/CONTRACTS.md`. The rule IDs in
//! comments (C2, S4, R5 and so on) come from there.

pub mod codec;
pub mod disk;
pub mod flags;
pub mod group;
pub mod node;
#[cfg(kani)]
mod proofs;
pub mod raft;
pub mod store;
pub mod sync;
