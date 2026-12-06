use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::{Parallel, SHAPING_ITEMS_PER_WORKER, WorkPool};

#[test]
fn an_in_flight_batch_leaves_other_dispatches_on_their_caller() {
    let pool = WorkPool::new(4);
    let parallel = Parallel::new(Some(&pool));
    let (sender, receiver) = mpsc::channel();

    thread::scope(|scope| {
        let held = pool.try_batch(64, 1);
        assert!(held.is_some());
        let _contender = scope.spawn(move || {
            let caller = thread::current().id();
            let mapped = parallel.map_expensive(&[(), ()], |()| {
                let shaped = parallel.map(
                    &[(); 2 * SHAPING_ITEMS_PER_WORKER],
                    || (),
                    |_, ()| thread::current().id(),
                );
                thread::current().id() == caller && shaped.into_iter().all(|id| id == caller)
            });
            let _ = sender.send(mapped == [true, true]);
        });

        let observed = receiver.recv_timeout(Duration::from_secs(5));
        // Release the lease before the scope joins, even if a dispatch blocked.
        drop(held);
        assert_eq!(observed, Ok(true));
    });

    assert!(pool.try_batch(64, 1).is_some());
}

#[test]
fn stateful_mapping_preserves_order_within_the_worker_bound() {
    let pool = WorkPool::new(3);
    let parallel = Parallel::new(Some(&pool));
    let items: [usize; 3 * SHAPING_ITEMS_PER_WORKER + 1] = std::array::from_fn(|index| index);

    let results = parallel.map(
        &items,
        || Rc::new(thread::current().id()),
        |scratch, &index| {
            let thread = thread::current().id();
            assert_eq!(**scratch, thread);
            (index, thread)
        },
    );

    assert!(results.iter().map(|&(index, _)| index).eq(items));
    let threads: HashSet<_> = results.iter().map(|&(_, thread)| thread).collect();
    assert!(threads.len() <= 3);
}

#[test]
fn idle_helpers_claim_jobs_behind_a_slow_job_and_preserve_order() {
    let pool = WorkPool::new(2);
    let parallel = Parallel::new(Some(&pool));
    let values = [
        "zero".to_owned(),
        "one".to_owned(),
        "two".to_owned(),
        "three".to_owned(),
    ];
    let (sender, receiver) = mpsc::channel();
    let receiver = Mutex::new(receiver);
    let results = parallel.map_expensive(&[0, 1, 2, 3], |&index| {
        let current = thread::current().id();
        if index == 0 {
            let receiver = receiver.lock().unwrap_or_else(PoisonError::into_inner);
            for _ in 1..values.len() {
                let result = receiver.recv_timeout(Duration::from_secs(5));
                assert!(result.is_ok_and(|other| other != current));
            }
        } else {
            let _ = sender.send(current);
        }
        values[index].as_str()
    });

    assert_eq!(results, ["zero", "one", "two", "three"]);
}

fn both_threads(parallel: Parallel<'_>, f: impl Fn(ThreadId) + Sync + Send) -> Vec<ThreadId> {
    let caller = thread::current().id();
    let (caller_started, worker_waits) = mpsc::channel();
    let (worker_started, caller_waits) = mpsc::channel();
    let (worker_waits, caller_waits) = (Mutex::new(worker_waits), Mutex::new(caller_waits));
    parallel.map_expensive(&[(), ()], |()| {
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
            both_threads(parallel, |current| {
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
