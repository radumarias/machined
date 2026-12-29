//! The simulated world the code is tested in.
//!
//! Everything here is driven by a seed, so a failure can be replayed exactly.

pub mod clock;
pub mod cluster;
pub mod disk;
pub mod rng;
pub mod store_sim;
pub mod tla;

pub use clock::SimClock;
pub use disk::SimDisk;
pub use rng::Rng;

pub fn to_ref(op: &minikv::codec::Op) -> reference::Op {
    match op {
        minikv::codec::Op::Put { key, value } => reference::Op::Put(key.clone(), value.clone()),
        minikv::codec::Op::Delete { key } => reference::Op::Delete(key.clone()),
        minikv::codec::Op::PutUntil { key, value, ends } => reference::Op::PutUntil(key.clone(), value.clone(), *ends),
    }
}
