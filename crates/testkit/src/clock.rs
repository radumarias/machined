//! A clock that stands still until a test moves it. Each thread has its own.

use std::cell::Cell;

thread_local!(static NOW: Cell<u64> = const { Cell::new(0) });

/// For `Store::open_with_clock`.
pub fn now() -> u64 {
    NOW.get()
}

pub fn set(now: u64) {
    NOW.set(now);
}

pub fn advance(by: u64) {
    NOW.set(NOW.get() + by);
}
