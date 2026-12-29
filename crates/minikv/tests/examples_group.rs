//! Example tests for group commit with real threads. Rules G1 to G5.
//! Real threads show only the interleavings that happen to occur; `loom_group.rs` tries them all.
use minikv::group::{GroupCommit, GroupError, LogSink};
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Log {
    items: Vec<Vec<u8>>,
    synced: usize,
    syncs: usize,
}

struct Sink {
    log: Arc<Mutex<Log>>,
    fail_from: Option<usize>,
    calls: Arc<AtomicUsize>,
}

impl Sink {
    fn call(&self) -> io::Result<()> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_from.is_some_and(|f| n >= f) { Err(io::Error::other("full")) } else { Ok(()) }
    }
}

impl LogSink for Sink {
    fn append(&mut self, data: &[u8]) -> io::Result<()> {
        self.call()?;
        self.log.lock().unwrap().items.push(data.to_vec());
        Ok(())
    }
    fn sync(&mut self) -> io::Result<()> {
        self.call()?;
        let there = self.log.lock().unwrap().items.len();
        std::thread::sleep(Duration::from_millis(1));
        let mut log = self.log.lock().unwrap();
        log.synced = there;
        log.syncs += 1;
        Ok(())
    }
}

fn setup(fail_from: Option<usize>) -> (Arc<Mutex<Log>>, Arc<AtomicUsize>, Arc<GroupCommit<Sink>>) {
    let (log, calls) = (Arc::new(Mutex::new(Log::default())), Arc::new(AtomicUsize::new(0)));
    let group = Arc::new(GroupCommit::new(Sink { log: log.clone(), fail_from, calls: calls.clone() }));
    (log, calls, group)
}

// rule: G1 v1, G2 v1
#[test]
fn g1_g2_many_threads_each_item_once_and_durable() {
    let (log, _, group) = setup(None);
    std::thread::scope(|s| {
        for t in 0..8u8 {
            let (log, group) = (&log, &group);
            s.spawn(move || {
                for i in 0..20u8 {
                    group.commit(vec![t, i]).unwrap();
                    let log = log.lock().unwrap();
                    let at = log.items.iter().position(|x| x == &[t, i]).expect("appended");
                    assert!(at < log.synced, "Ok came before the sync");
                }
            });
        }
    });
    let mut items = log.lock().unwrap().items.clone();
    items.sort();
    items.dedup();
    assert_eq!((items.len(), log.lock().unwrap().items.len()), (160, 160));
}

// rule: G5 v1
#[test]
fn g5_one_sync_serves_many() {
    let (log, _, group) = setup(None);
    std::thread::scope(|s| {
        for t in 0..16u8 {
            let group = &group;
            s.spawn(move || (0..10u8).for_each(|i| group.commit(vec![t, i]).unwrap()));
        }
    });
    let log = log.lock().unwrap();
    assert!(log.syncs < log.items.len() / 2, "{} syncs for {} items", log.syncs, log.items.len());
}

// rule: G4 v1
#[test]
fn g4_a_failure_is_final() {
    let (_, calls, group) = setup(Some(2));
    assert_eq!(group.commit(vec![1]), Ok(()));
    assert_eq!(group.commit(vec![2]), Err(GroupError));
    let after = calls.load(Ordering::SeqCst);
    assert_eq!(group.commit(vec![3]), Err(GroupError));
    assert_eq!(calls.load(Ordering::SeqCst), after, "the sink was called after it failed");
}
