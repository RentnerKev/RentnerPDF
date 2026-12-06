use std::cell::RefCell;
use std::sync::mpsc::{self, TryRecvError};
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

#[test]
fn helpers_start_on_dispatch_and_join_on_pool_drop() -> Result<(), &'static str> {
    let pool = WorkPool::new(4);
    let batch = pool.try_batch(2, 1).ok_or("could not reserve a helper")?;
    assert!(pool.runtime.get().is_none());
    let caller = thread::current().id();
    let (exit, exited) = mpsc::channel();
    let (start, started) = mpsc::channel();
    let started = Mutex::new(started);
    let results = batch.map(
        &[0, 1],
        1,
        || (),
        |(), &index| {
            if thread::current().id() != caller {
                EXIT.with(|notify| {
                    if notify.borrow().is_none() {
                        *notify.borrow_mut() = Some(NotifyOnExit(exit.clone()));
                    }
                });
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
        },
    );
    assert_eq!(results, [0, 1]);
    let runtime = pool.runtime.get().ok_or("runtime did not start")?;
    assert_eq!(runtime.shared.lock().helpers.len(), 1);
    assert_eq!(exited.try_recv(), Err(TryRecvError::Empty));
    drop(pool);
    assert_eq!(exited.try_recv(), Ok(()));
    Ok(())
}
