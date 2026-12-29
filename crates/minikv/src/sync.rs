//! Threads and locks for `group`. Given to the author agent, not written by it.
//!
//! Built with `--cfg loom`, these are loom's versions, which let a test try every
//! interleaving of the threads. `group` must take its locks from here.

#[cfg(loom)]
pub use loom::sync::{Condvar, Mutex, MutexGuard};
#[cfg(not(loom))]
pub use std::sync::{Condvar, Mutex, MutexGuard};
