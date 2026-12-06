use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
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
    assert!(threads.contains(&thread::current().id()));
    assert!(threads.len() <= 3);
}

#[test]
fn a_panicking_work_unit_releases_the_batch_and_preserves_its_payload() {
    #[derive(Debug, PartialEq, Eq)]
    struct WorkPanic;

    let pool = WorkPool::new(3);
    let parallel = Parallel::new(Some(&pool));

    for failing_item in [2, 3] {
        let result = catch_unwind(AssertUnwindSafe(|| {
            parallel.map_expensive(&[1, 2, 3], |&item| {
                if item == failing_item {
                    resume_unwind(Box::new(WorkPanic));
                }
                item
            })
        }));

        let payload = result
            .err()
            .and_then(|panic| panic.downcast::<WorkPanic>().ok());
        assert_eq!(payload.as_deref(), Some(&WorkPanic));
        assert!(pool.try_batch(64, 1).is_some());
    }
    assert_eq!(parallel.map_expensive(&[4, 5, 6], |&item| item), [4, 5, 6]);
}
