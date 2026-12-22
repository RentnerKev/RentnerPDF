//! The engine's render threads (concurrency model, native only): at most
//! `threads` jobs run at a time, the others wait in arrival order.
//!
//! Checks are jobs of about a millisecond that a render needs before it can
//! be queued, such as the validation of an invoice. They have a queue of
//! their own, so that this render does not wait in line twice. Render
//! threads without a render take them, and while all of them render, one
//! more thread does. It takes nothing else, so that neither many checks can
//! hold up renders nor long renders a check.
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
    /// Wakes a render thread.
    ready: Condvar,
    /// Wakes the thread for checks.
    checks_ready: Condvar,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Job>,
    checks: VecDeque<Job>,
    threads: usize,
    idle: usize,
    /// Whether the thread for checks runs.
    checker: bool,
    closed: bool,
}

/// What a thread takes from the queues.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Role {
    /// Renders, and checks while no render waits.
    Render,
    /// Checks alone.
    Check,
}

impl State {
    fn next(&mut self, role: Role) -> Option<Job> {
        match role {
            Role::Render => self.queue.pop_front().or_else(|| self.checks.pop_front()),
            Role::Check => self.checks.pop_front(),
        }
    }
}

impl Workers {
    pub(crate) fn new(max_threads: usize) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                ready: Condvar::new(),
                checks_ready: Condvar::new(),
            }),
            max_threads: max_threads.max(1),
        }
    }

    /// Queues `job` and returns at once. If no render thread exists and
    /// none can be started (the system is out of threads), `job` runs on
    /// the calling thread instead, so it always runs.
    pub(crate) fn spawn(&self, job: Job) {
        self.queue(|state| state.queue.push_back(job));
    }

    /// Like [`Self::spawn`] for a check (see the module), which does not
    /// wait for the queued renders.
    #[cfg(any(test, rentnerpdf_napi))]
    pub(crate) fn spawn_check(&self, job: Job) {
        self.queue(|state| state.checks.push_back(job));
    }

    fn queue(&self, push: impl FnOnce(&mut State)) {
        let mut state = self.shared.lock();
        push(&mut state);
        // Woken threads leave `idle` only once they run, so compare with
        // the queues: every queued job needs a thread of its own.
        if state.queue.len() + state.checks.len() <= state.idle {
            drop(state);
            self.shared.ready.notify_one();
            return;
        }
        if state.threads < self.max_threads {
            state.threads += 1;
            let index = state.threads;
            drop(state);
            if !self.start(&format!("rentnerpdf-render-{index}"), Role::Render) {
                self.start_failed();
            }
            return;
        }
        // Also after a new render: it may take the thread woken for a check.
        let checks = !state.checks.is_empty();
        let has_checker = state.checker;
        state.checker |= checks;
        drop(state);
        self.shared.ready.notify_one();
        if !checks {
            return;
        }
        if has_checker {
            self.shared.checks_ready.notify_one();
        } else if !self.start("rentnerpdf-check", Role::Check) {
            // The render threads run the check once they have rendered.
            self.shared.lock().checker = false;
        }
    }

    fn start(&self, name: &str, role: Role) -> bool {
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name(name.to_owned())
            .stack_size(STACK_BYTES)
            .spawn(move || run(&shared, role))
            .is_ok()
    }

    /// A render thread `spawn` counted did not start. Without any thread,
    /// nothing else takes queued jobs (other callers may have queued some
    /// while this one started), so the caller runs them in arrival order
    /// until another caller starts a thread.
    fn start_failed(&self) {
        let mut state = self.shared.lock();
        state.threads -= 1;
        while state.threads == 0 {
            let Some(job) = state.next(Role::Render) else {
                break;
            };
            drop(state);
            let _ = catch_unwind(AssertUnwindSafe(job));
            state = self.shared.lock();
        }
    }

    /// Renders waiting for a render thread.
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
        self.shared.checks_ready.notify_all();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Jobs run outside the lock, so it is never poisoned by them.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn run(shared: &Shared, role: Role) {
    let renders = role == Role::Render;
    let ready = if renders {
        &shared.ready
    } else {
        &shared.checks_ready
    };
    let mut state = shared.lock();
    loop {
        if let Some(job) = state.next(role) {
            drop(state);
            // A job reports its own panics; this keeps the thread alive.
            let _ = catch_unwind(AssertUnwindSafe(job));
            state = shared.lock();
            continue;
        }
        if state.closed {
            state.threads -= usize::from(renders);
            return;
        }
        state.idle += usize::from(renders);
        state = ready.wait(state).unwrap_or_else(PoisonError::into_inner);
        state.idle -= usize::from(renders);
    }
}

#[cfg(test)]
mod tests;
