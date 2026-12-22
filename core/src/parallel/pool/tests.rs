use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Barrier};
use std::time::Duration;

use super::{Mutex, PoisonError, WorkPool, thread};

struct NotifyOnExit(mpsc::Sender<()>);

impl Drop for NotifyOnExit {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

thread_local! {
    static EXIT: RefCell<Option<NotifyOnExit>> = const { RefCell::new(None) };
}

/// Sends to `exit` once when the current thread ends.
fn notify_on_exit(exit: &mpsc::Sender<()>) {
    EXIT.with(|notify| {
        if notify.borrow().is_none() {
            *notify.borrow_mut() = Some(NotifyOnExit(exit.clone()));
        }
    });
}

#[test]
fn helpers_start_on_dispatch_and_join_on_pool_drop() -> Result<(), &'static str> {
    let pool = WorkPool::new(4);
    let batch = pool.try_batch(2, 1).ok_or("could not reserve a helper")?;
    assert!(pool.runtime.get().is_none());
    let caller = thread::current().id();
    let (exit, exited) = mpsc::channel();
    let (start, started) = mpsc::channel();
    let started = Mutex::new(started);
    let results = batch.run(1, move |claims| {
        claims.each(|index| {
            if thread::current().id() != caller {
                notify_on_exit(&exit);
                let _ = start.send(());
            } else if index == 0 {
                assert_eq!(
                    started
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .recv_timeout(Duration::from_secs(5)),
                    Ok(())
                );
            }
            index
        });
    });
    assert_eq!(results, [0, 1]);
    let runtime = pool.runtime.get().ok_or("runtime did not start")?;
    assert_eq!(runtime.shared.lock().helpers.len(), 1);
    assert_eq!(exited.try_recv(), Err(TryRecvError::Empty));
    drop(pool);
    assert_eq!(exited.try_recv(), Ok(()));
    Ok(())
}

#[test]
fn a_dispatch_lets_go_of_its_data_before_it_returns() -> Result<(), &'static str> {
    let pool = WorkPool::new(4);
    let data = Arc::new(());
    for round in 0..200 {
        let batch = pool.try_batch(4, 1).ok_or("the pool is busy")?;
        let work = Arc::clone(&data);
        let results = batch.run(1, move |claims| claims.each(|_| Arc::clone(&work)));
        // The results share the data, but no helper still does.
        assert_eq!(Arc::strong_count(&data), 1 + results.len(), "round {round}");
    }
    Ok(())
}

#[test]
fn a_panic_waits_for_the_helpers_and_releases_the_data() -> Result<(), &'static str> {
    let pool = WorkPool::new(4);
    // The barrier below needs all four threads: with fewer it would block
    // for good. Started helpers stay until the pool closes.
    let batch = pool.try_batch(4, 1).ok_or("the pool is busy")?;
    batch.run(1, |claims| claims.each(|_| ()));
    let runtime = pool.runtime.get().ok_or("runtime did not start")?;
    if runtime.shared.lock().helpers.len() != 3 {
        return Err("could not start three helpers");
    }
    let (data, running) = (Arc::new(()), Arc::new(AtomicUsize::new(0)));
    for round in 0..50 {
        let batch = pool.try_batch(4, 1).ok_or("the pool is busy")?;
        let (work, active) = (Arc::clone(&data), Arc::clone(&running));
        // Every thread claims one item before the first of them panics.
        let started = Barrier::new(4);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            batch.run(1, move |claims| {
                claims.each(|index| {
                    let _work = &work;
                    active.fetch_add(1, Ordering::SeqCst);
                    started.wait();
                    if index == round % 4 {
                        active.fetch_sub(1, Ordering::SeqCst);
                        std::panic::resume_unwind(Box::new("expected"));
                    }
                    thread::sleep(Duration::from_micros(200));
                    active.fetch_sub(1, Ordering::SeqCst);
                });
            })
        }));
        assert!(result.is_err());
        assert_eq!(running.load(Ordering::SeqCst), 0);
        assert_eq!(Arc::strong_count(&data), 1);
    }
    Ok(())
}

#[test]
fn a_batch_smaller_than_the_pool_needs_no_idle_helper() {
    let pool = WorkPool::new(8);
    assert!(pool.try_batch(0, 1).is_none());
    assert!(pool.try_batch(1, 1).is_none());
    assert!(pool.try_batch(63, 32).is_none());
    // One chunk is no work to share: the caller takes it alone.
    let caller = thread::current().id();
    let results = pool
        .try_batch(2, 1)
        .map(|batch| batch.run(8, move |claims| claims.each(|_| thread::current().id())));
    assert_eq!(results, Some(vec![caller; 2]));
    assert!(pool.try_batch(2, 1).is_some());
}

#[test]
fn many_small_batches_of_changing_size_keep_their_order() -> Result<(), &'static str> {
    let pool = WorkPool::new(4);
    for round in 0..2_000 {
        let items = 2 + round % 23;
        let chunk = 1 + round % 5;
        let batch = pool.try_batch(items, 1).ok_or("the pool is busy")?;
        let results = batch.run(chunk, move |claims| claims.each(|index| index * round));
        assert!(
            results
                .into_iter()
                .eq((0..items).map(|index| index * round))
        );
    }
    let runtime = pool.runtime.get().ok_or("runtime did not start")?;
    assert_eq!(runtime.shared.lock().helpers.len(), 3);
    Ok(())
}

#[test]
fn a_pool_closed_during_a_batch_ends_its_helpers_afterwards() -> Result<(), &'static str> {
    let pool = Arc::new(WorkPool::new(2));
    let (exit, exited) = mpsc::channel();
    let closed = Arc::new(AtomicBool::new(false));
    let (started, starts) = mpsc::channel();
    let render = {
        let (pool, closed) = (Arc::clone(&pool), Arc::clone(&closed));
        thread::spawn(move || {
            let caller = thread::current().id();
            let results = pool.try_batch(2, 1).map(|batch| {
                batch.run(1, move |claims| {
                    claims.each(|index| {
                        if thread::current().id() != caller {
                            notify_on_exit(&exit);
                        }
                        let _ = started.send(());
                        while !closed.load(Ordering::SeqCst) {
                            thread::yield_now();
                        }
                        index
                    });
                })
            });
            // The last owner of the pool: joins the helper.
            drop(pool);
            results
        })
    };
    for _ in 0..2 {
        starts
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "both threads take an item")?;
    }
    drop(pool);
    assert_eq!(exited.try_recv(), Err(TryRecvError::Empty));
    closed.store(true, Ordering::SeqCst);
    let results = render.join().map_err(|_| "the render panicked")?;
    assert_eq!(results, Some(vec![0, 1]));
    assert_eq!(exited.try_recv(), Ok(()));
    Ok(())
}
