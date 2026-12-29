//! Group commit: many threads queue data, and one `sync` makes all of it durable.
//!
//! There is no background thread. A committing thread that finds the sink free takes it,
//! writes everything queued so far and wakes the others. Whoever is not served by then
//! takes the next turn.

use crate::sync::{Condvar, Mutex, MutexGuard};
use std::io;

pub trait LogSink {
    fn append(&mut self, data: &[u8]) -> io::Result<()>;
    fn sync(&mut self) -> io::Result<()>;
}

/// The sink failed, now or earlier. The data may or may not be in the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupError;

pub struct GroupCommit<S: LogSink> {
    state: Mutex<State<S>>,
    turn_over: Condvar,
}

struct State<S> {
    /// `None` while a thread is using it.
    sink: Option<S>,
    queue: Vec<Vec<u8>>,
    /// How many items were ever queued. An item's ticket is the count that includes it.
    queued: u64,
    /// Every item with a ticket up to this one is synced.
    durable: u64,
    failed: bool,
}

impl<S: LogSink> GroupCommit<S> {
    pub fn new(sink: S) -> Self {
        let state = State { sink: Some(sink), queue: Vec::new(), queued: 0, durable: 0, failed: false };
        GroupCommit { state: Mutex::new(state), turn_over: Condvar::new() }
    }

    /// Returns once `data` is durable. Called from many threads.
    // rule: G1 v1, G2 v1, G4 v1, G5 v1
    pub fn commit(&self, data: Vec<u8>) -> Result<(), GroupError> {
        let mut state = self.lock();
        if state.failed {
            return Err(GroupError);
        }
        state.queue.push(data);
        state.queued += 1;
        let ticket = state.queued;
        loop {
            // Before looking at `failed`: a later batch may have failed since, but this data is
            // safe, and an error would make the caller write it twice (G4).
            if state.durable >= ticket {
                return Ok(());
            }
            if state.failed {
                return Err(GroupError);
            }
            state = match state.sink.take() {
                Some(sink) => {
                    let batch = std::mem::take(&mut state.queue);
                    let turn = Turn { group: self, sink: Some(sink), last: state.queued, synced: false };
                    // G5: others can queue data while this thread is in the sink.
                    drop(state);
                    turn.run(&batch);
                    self.lock()
                }
                None => self.turn_over.wait(state).unwrap(),
            };
        }
    }

    pub fn into_sink(self) -> S {
        let state = self.state.into_inner().unwrap();
        state.sink.expect("only a running commit holds the sink, and it borrows self")
    }

    /// The lock is never poisoned, because the sink is never called while it is held.
    fn lock(&self) -> MutexGuard<'_, State<S>> {
        self.state.lock().unwrap()
    }
}

/// One thread's use of the sink. Dropping it reports the outcome, so that a sink that
/// panics counts as failed and doesn't leave the other threads waiting forever (G3).
struct Turn<'a, S: LogSink> {
    group: &'a GroupCommit<S>,
    sink: Option<S>,
    /// The ticket of the last item in the batch.
    last: u64,
    synced: bool,
}

impl<S: LogSink> Turn<'_, S> {
    // rule: G1 v1, G2 v1, G4 v1
    fn run(mut self, batch: &[Vec<u8>]) {
        let sink = self.sink.as_mut().expect("held until drop");
        // Stops at the first error: G4 allows no call after it.
        self.synced = batch.iter().try_for_each(|item| sink.append(item)).and_then(|()| sink.sync()).is_ok();
    }
}

impl<S: LogSink> Drop for Turn<'_, S> {
    // rule: G3 v1, G4 v1
    fn drop(&mut self) {
        let mut state = self.group.lock();
        state.sink = self.sink.take();
        if self.synced {
            state.durable = self.last;
        } else {
            state.failed = true;
            state.queue.clear();
        }
        drop(state);
        self.group.turn_over.notify_all();
    }
}
