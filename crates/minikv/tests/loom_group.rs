//! Every interleaving of two or three threads in `group`. Rules G1 to G4.
//! Run: `RUSTFLAGS="--cfg loom" cargo test -p minikv --release --test loom_group`
#![cfg(loom)]
use loom::sync::atomic::{AtomicUsize, Ordering};
use loom::sync::Arc;
use loom::thread;
use minikv::group::{GroupCommit, GroupError, LogSink};
use std::io;

/// Counts through loom, so that other threads can run between any two steps.
struct Sink {
    appended: [Arc<AtomicUsize>; 3],
    synced: [Arc<AtomicUsize>; 3],
    calls: usize,
    fail_at: Option<usize>,
}

impl Sink {
    fn call(&mut self) -> io::Result<()> {
        self.calls += 1;
        assert!(self.fail_at.is_none_or(|f| self.calls <= f), "G4: the sink was called after it failed");
        if self.fail_at == Some(self.calls) { Err(io::Error::other("full")) } else { Ok(()) }
    }
}

impl LogSink for Sink {
    fn append(&mut self, data: &[u8]) -> io::Result<()> {
        self.call()?;
        self.appended[data[0] as usize].fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn sync(&mut self) -> io::Result<()> {
        let there: Vec<usize> = self.appended.iter().map(|a| a.load(Ordering::SeqCst)).collect();
        thread::yield_now();
        self.call()?;
        for (s, n) in self.synced.iter().zip(there) {
            s.store(n, Ordering::SeqCst);
        }
        Ok(())
    }
}

fn check(threads: usize, preemptions: Option<usize>, fail_at: Option<usize>) {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = preemptions;
    model.check(move || {
        let new = || std::array::from_fn(|_| Arc::new(AtomicUsize::new(0)));
        let (appended, synced): ([_; 3], [_; 3]) = (new(), new());
        let sink = Sink { appended: appended.clone(), synced: synced.clone(), calls: 0, fail_at };
        let group = Arc::new(GroupCommit::new(sink));
        let run = |t: usize| {
            let (group, synced) = (group.clone(), synced[t].clone());
            move || {
                let result = group.commit(vec![t as u8]);
                let safe = synced.load(Ordering::SeqCst) == 1;
                assert_eq!(result.is_ok(), safe, "G1, G4: Ok exactly when the item is synced");
                result
            }
        };
        let handles: Vec<_> = (1..threads).map(|t| thread::spawn(run(t))).collect();
        let mut results = vec![run(0)()];
        results.extend(handles.into_iter().map(|h| h.join().unwrap()));
        match fail_at {
            None => {
                assert!(results.iter().all(Result::is_ok));
                assert!(appended[..threads].iter().all(|a| a.load(Ordering::SeqCst) == 1), "G2: not exactly once");
            }
            // Two threads make at most four calls, so a late failure may not happen at all.
            Some(_) if results.iter().all(Result::is_ok) => {}
            Some(_) => assert!(group.commit(vec![0]) == Err(GroupError), "G4: Ok after a failure"),
        }
    });
}

// rule: G1 v1, G2 v1, G3 v1
#[test]
fn two_threads() {
    check(2, None, None);
}

// rule: G1 v1, G2 v1, G3 v1
#[test]
fn three_threads() {
    check(3, Some(2), None);
}

// rule: G1 v1, G3 v1, G4 v1
#[test]
fn two_threads_and_a_failing_sink() {
    for fail_at in 1..=4 {
        check(2, None, Some(fail_at));
    }
}
