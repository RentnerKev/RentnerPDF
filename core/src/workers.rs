//! The engine's render threads (concurrency model, native only): at most
//! `threads` jobs run at a time, the others wait in arrival order.
//!
//! Threads start on demand and stay until the engine is dropped; a job
//! that panics leaves its thread running. They are separate from the work
//! helpers: a render that waits for its work units (see `parallel`) blocks
//! instead of picking up another queued render, so renders never nest on
//! one stack and a short render never waits behind a long one it stole.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Stack of a render thread: layout recurses per nesting level, and the
/// parsers' fixed depth bounds keep it far below this.
const STACK_BYTES: usize = 8 * 1024 * 1024;

type Job = Box<dyn FnOnce() + Send>;

pub(crate) struct Workers {
    shared: Arc<Shared>,
    max_threads: usize,
}

struct Shared {
    state: Mutex<State>,
    ready: Condvar,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Job>,
    threads: usize,
    idle: usize,
    closed: bool,
}

impl Workers {
    pub(crate) fn new(max_threads: usize) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                ready: Condvar::new(),
            }),
            max_threads: max_threads.max(1),
        }
    }

    /// Queues `job` and returns at once. If no render thread exists and
    /// none can be started (the system is out of threads), `job` runs on
    /// the calling thread instead, so it always runs.
    pub(crate) fn spawn(&self, job: Job) {
        let mut state = self.shared.lock();
        state.queue.push_back(job);
        // Woken threads leave `idle` only once they run, so compare with
        // the queue: every queued job needs a thread of its own.
        if state.queue.len() <= state.idle || state.threads >= self.max_threads {
            drop(state);
            self.shared.ready.notify_one();
            return;
        }
        state.threads += 1;
        let index = state.threads;
        drop(state);
        let shared = Arc::clone(&self.shared);
        let started = std::thread::Builder::new()
            .name(format!("rentnerpdf-render-{index}"))
            .stack_size(STACK_BYTES)
            .spawn(move || run(&shared));
        if started.is_err() {
            self.start_failed();
        }
    }

    /// A render thread `spawn` counted did not start. Without any thread,
    /// nothing else takes queued jobs (other callers may have queued some
    /// while this one started), so the caller runs them in arrival order
    /// until another caller starts a thread.
    fn start_failed(&self) {
        let mut state = self.shared.lock();
        state.threads -= 1;
        while state.threads == 0 {
            let Some(job) = state.queue.pop_front() else {
                break;
            };
            drop(state);
            let _ = catch_unwind(AssertUnwindSafe(job));
            state = self.shared.lock();
        }
    }

    /// Jobs waiting for a render thread.
    pub(crate) fn queued(&self) -> usize {
        self.shared.lock().queue.len()
    }
}

impl Drop for Workers {
    /// Threads finish the queued jobs, then exit; they are not joined, as
    /// the last engine handle may be dropped by a job on a render thread.
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.ready.notify_all();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Jobs run outside the lock, so it is never poisoned by them.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn run(shared: &Shared) {
    let mut state = shared.lock();
    loop {
        if let Some(job) = state.queue.pop_front() {
            drop(state);
            // A job reports its own panics; this keeps the thread alive.
            let _ = catch_unwind(AssertUnwindSafe(job));
            state = shared.lock();
            continue;
        }
        if state.closed {
            state.threads -= 1;
            return;
        }
        state.idle += 1;
        state = shared
            .ready
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner);
        state.idle -= 1;
    }
}

#[cfg(test)]
mod tests;
