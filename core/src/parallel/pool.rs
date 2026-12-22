//! A single admitted batch on lazily started, persistent render helpers.
//!
//! The helpers outlive every batch, so a batch owns what it works on: the
//! helpers share it through an [`Arc`] and have let go of it when the
//! dispatch returns.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};

use super::claims::{Claims, Slots};

/// The worker budget of an engine, including the calling thread.
pub(crate) struct WorkPool {
    threads: usize,
    busy: AtomicBool,
    runtime: OnceLock<Runtime>,
}

impl WorkPool {
    #[must_use]
    pub(crate) const fn new(threads: usize) -> Self {
        Self {
            threads,
            busy: AtomicBool::new(false),
            runtime: OnceLock::new(),
        }
    }

    #[must_use]
    pub(super) fn is_available(&self) -> bool {
        self.threads > 1 && !self.busy.load(Ordering::Acquire)
    }

    /// Reserve helpers without waiting or starting threads. Busy and nested
    /// dispatches can run on their own caller.
    pub(super) fn try_batch(&self, items: usize, minimum: usize) -> Option<Batch<'_>> {
        let workers = self.threads.min(items / minimum.max(1));
        if workers < 2 {
            return None;
        }
        self.busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Batch {
            pool: self,
            workers,
            items,
        })
    }
}

/// An exclusive reservation for one synchronous dispatch.
pub(super) struct Batch<'a> {
    pool: &'a WorkPool,
    workers: usize,
    items: usize,
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.pool.busy.store(false, Ordering::Release);
    }
}

impl Batch<'_> {
    /// Runs `work` on the caller and the helpers, each claiming small
    /// chunks of the batch until none is left, and returns the results in
    /// item order. Panics are propagated after all helpers have stopped.
    pub(super) fn run<R: Send + 'static>(
        self,
        chunk_size: usize,
        work: impl Fn(Claims<'_, R>) + Send + Sync + 'static,
    ) -> Vec<R> {
        let slots = Arc::new(Slots::new(self.items, chunk_size));
        let helpers = self.workers.min(slots.chunks()).saturating_sub(1);
        let shared = Arc::clone(&slots);
        let job: Job = Arc::new(move || work(shared.claims()));
        self.pool
            .runtime
            .get_or_init(Runtime::default)
            .run(helpers, &job);
        slots.take()
    }
}

/// The work of one batch and everything it owns.
type Job = Arc<dyn Fn() + Send + Sync>;
type Panic = Box<dyn Any + Send>;

#[derive(Default)]
struct Runtime {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    finished: Condvar,
}

#[derive(Default)]
struct State {
    helpers: Vec<Helper>,
    closed: bool,
    /// Helpers that have not finished their part of the current batch.
    pending: usize,
    panics: Vec<Panic>,
}

struct Helper {
    thread: JoinHandle<()>,
    ready: Arc<Condvar>,
    job: Option<Job>,
}

/// Waits for the helpers of a batch, also when the caller's part unwinds.
struct Scope<'a> {
    shared: Option<&'a Shared>,
}

impl Scope<'_> {
    fn finish(&mut self) -> Vec<Panic> {
        let Some(shared) = self.shared.take() else {
            return Vec::new();
        };
        let mut state = shared.lock();
        while state.pending != 0 {
            state = shared
                .finished
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        std::mem::take(&mut state.panics)
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        discard_panics(self.finish());
    }
}

fn discard_panics(panics: impl IntoIterator<Item = Panic>) {
    for payload in panics {
        // A panic payload can itself panic when dropped. A secondary
        // payload must not replace the primary panic or unwind a helper.
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
            std::mem::forget(payload);
        }
    }
}

impl Runtime {
    fn run(&self, helpers: usize, job: &Job) {
        let mut scope = Scope {
            shared: Some(&self.shared),
        };
        let mut state = self.shared.lock();
        while state.helpers.len() < helpers {
            let index = state.helpers.len();
            let shared = Arc::clone(&self.shared);
            let ready = Arc::new(Condvar::new());
            let waiter = Arc::clone(&ready);
            let started = thread::Builder::new()
                .name(format!("rentnerpdf-work-{index}"))
                .spawn(move || shared.run(index, &waiter));
            let Ok(thread) = started else {
                // The caller and any helpers already started claim all work.
                break;
            };
            state.helpers.push(Helper {
                thread,
                ready,
                job: None,
            });
        }
        let helpers = helpers.min(state.helpers.len());
        state.pending = helpers;
        for helper in &mut state.helpers[..helpers] {
            helper.job = Some(Arc::clone(job));
            helper.ready.notify_one();
        }
        drop(state);
        job();
        let mut panics = scope.finish().into_iter();
        if let Some(payload) = panics.next() {
            discard_panics(panics);
            resume_unwind(payload);
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.closed = true;
        let helpers = std::mem::take(&mut state.helpers);
        for helper in &helpers {
            helper.ready.notify_one();
        }
        drop(state);
        for helper in helpers {
            let _ = helper.thread.join();
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Jobs run, and jobs and panic payloads are destroyed, outside this
        // lock. The guarded updates only move internal state.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run(&self, index: usize, ready: &Condvar) {
        let mut state = self.lock();
        loop {
            let job = loop {
                if state.closed {
                    return;
                }
                if let Some(job) = state.helpers[index].job.take() {
                    break job;
                }
                state = ready.wait(state).unwrap_or_else(PoisonError::into_inner);
            };
            drop(state);
            let result = catch_unwind(AssertUnwindSafe(|| job()));
            // The caller still holds the job: this never destroys it, and
            // the caller is the only owner once the helpers have finished.
            drop(job);
            state = self.lock();
            if let Err(payload) = result {
                state.panics.push(payload);
            }
            state.pending -= 1;
            if state.pending == 0 {
                self.finished.notify_one();
            }
        }
    }
}

#[cfg(test)]
mod tests;
