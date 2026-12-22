use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::{Parallel, SHAPING_ITEMS_PER_WORKER, WorkPool};

/// The threads that map `items` small jobs.
fn mapping_threads(parallel: Parallel<'_>, items: usize) -> Vec<ThreadId> {
    parallel.map(
        items,
        || vec![thread::current().id(); items],
        || |claims| claims.each(|_| thread::current().id()),
    )
}

#[test]
fn an_in_flight_batch_leaves_other_dispatches_on_their_caller() {
    let pool = Arc::new(WorkPool::new(4));
    let (sender, receiver) = mpsc::channel();

    let held = pool.try_batch(64, 1);
    assert!(held.is_some());
    let contender = {
        let pool = Arc::clone(&pool);
        thread::spawn(move || {
            let caller = thread::current().id();
            let nested = Arc::clone(&pool);
            let mapped =
                Parallel::new(Some(&pool)).map_expensive(&Arc::new(vec![(), ()]), move |()| {
                    let shaped =
                        mapping_threads(Parallel::new(Some(&nested)), 2 * SHAPING_ITEMS_PER_WORKER);
                    thread::current().id() == caller && shaped.into_iter().all(|id| id == caller)
                });
            let _ = sender.send(mapped == [true, true]);
        })
    };

    let observed = receiver.recv_timeout(Duration::from_secs(5));
    // Release the lease before joining, even if a dispatch blocked.
    drop(held);
    assert_eq!(observed, Ok(true));
    assert!(contender.join().is_ok());
    assert!(pool.try_batch(64, 1).is_some());
}

#[test]
fn a_nested_dispatch_runs_on_the_thread_that_makes_it() {
    let pool = Arc::new(WorkPool::new(4));
    for _ in 0..100 {
        let nested = Arc::clone(&pool);
        let mapped = Parallel::new(Some(&pool)).map_expensive(&Arc::new(vec![(); 8]), move |()| {
            let thread = thread::current().id();
            mapping_threads(Parallel::new(Some(&nested)), 4 * SHAPING_ITEMS_PER_WORKER)
                .into_iter()
                .all(|nested| nested == thread)
        });
        assert_eq!(mapped, [true; 8]);
    }
}

#[test]
fn no_items_and_one_item_stay_on_the_caller() {
    let pool = WorkPool::new(4);
    let parallel = Parallel::new(Some(&pool));
    let caller = thread::current().id();
    for items in [0, 1] {
        let threads =
            parallel.map_expensive(&Arc::new(vec![(); items]), |()| thread::current().id());
        assert_eq!(threads, vec![caller; items]);
        assert_eq!(mapping_threads(parallel, items), vec![caller; items]);
    }
}

#[test]
fn stateful_mapping_preserves_order_within_the_worker_bound() {
    let pool = WorkPool::new(3);
    let parallel = Parallel::new(Some(&pool));
    let items = 3 * SHAPING_ITEMS_PER_WORKER + 1;

    let results = parallel.map(items, Vec::new, || {
        |claims| {
            let scratch = Rc::new(thread::current().id());
            claims.each(|index| {
                let thread = thread::current().id();
                assert_eq!(*scratch, thread);
                (index, thread)
            });
        }
    });

    assert!(results.iter().map(|&(index, _)| index).eq(0..items));
    let threads: HashSet<_> = results.iter().map(|&(_, thread)| thread).collect();
    assert!(threads.len() <= 3);
}

#[test]
fn idle_helpers_claim_jobs_behind_a_slow_job_and_preserve_order() {
    let pool = WorkPool::new(2);
    let parallel = Parallel::new(Some(&pool));
    let jobs = Arc::new(vec![(0, "zero"), (1, "one"), (2, "two"), (3, "three")]);
    let others = jobs.len() - 1;
    let (sender, receiver) = mpsc::channel();
    let receiver = Mutex::new(receiver);
    let results = parallel.map_expensive(&jobs, move |&(index, name)| {
        let current = thread::current().id();
        if index == 0 {
            let receiver = receiver.lock().unwrap_or_else(PoisonError::into_inner);
            for _ in 0..others {
                let result = receiver.recv_timeout(Duration::from_secs(5));
                assert!(result.is_ok_and(|other| other != current));
            }
        } else {
            let _ = sender.send(current);
        }
        name
    });

    assert_eq!(results, ["zero", "one", "two", "three"]);
}

fn both_threads(
    parallel: Parallel<'_>,
    f: impl Fn(ThreadId) + Send + Sync + 'static,
) -> Vec<ThreadId> {
    let caller = thread::current().id();
    let (caller_started, worker_waits) = mpsc::channel();
    let (worker_started, caller_waits) = mpsc::channel();
    let (worker_waits, caller_waits) = (Mutex::new(worker_waits), Mutex::new(caller_waits));
    parallel.map_expensive(&Arc::new(vec![(), ()]), move |()| {
        let current = thread::current().id();
        let (started, waits) = if current == caller {
            (&caller_started, &caller_waits)
        } else {
            (&worker_started, &worker_waits)
        };
        let _ = started.send(());
        assert_eq!(
            waits
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(Duration::from_secs(5)),
            Ok(())
        );
        f(current);
        current
    })
}

#[test]
fn caller_and_worker_panics_preserve_their_payload_and_leave_the_worker_running() {
    #[derive(Debug, PartialEq, Eq)]
    struct WorkPanic;

    let pool = WorkPool::new(2);
    let parallel = Parallel::new(Some(&pool));
    let caller = thread::current().id();
    let worker = || {
        both_threads(parallel, |_| {})
            .into_iter()
            .find(|&id| id != caller)
    };
    let original = worker();
    assert!(original.is_some());

    for failing_thread in [Some(caller), original] {
        let result = catch_unwind(AssertUnwindSafe(|| {
            both_threads(parallel, move |current| {
                if Some(current) == failing_thread {
                    resume_unwind(Box::new(WorkPanic));
                }
            });
        }));

        let payload = result
            .err()
            .and_then(|panic| panic.downcast::<WorkPanic>().ok());
        assert_eq!(payload.as_deref(), Some(&WorkPanic));
        assert!(pool.try_batch(64, 1).is_some());
        assert_eq!(worker(), original);
    }
}
