//! A clock that stands still until a test moves it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Milliseconds since the start of 1970. All copies show the same time.
#[derive(Clone, Debug)]
pub struct SimClock(Arc<AtomicU64>);

impl SimClock {
    pub fn at(millis: u64) -> Self {
        SimClock(Arc::new(AtomicU64::new(millis)))
    }

    pub fn now(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, millis: u64) {
        self.0.store(millis, Ordering::Relaxed);
    }

    pub fn wait(&self, millis: u64) {
        self.0.fetch_add(millis, Ordering::Relaxed);
    }

    /// For `Store::open_with_clock`.
    pub fn for_store(&self) -> Box<dyn Fn() -> u64 + Send> {
        let clock = self.clone();
        Box::new(move || clock.now())
    }
}
