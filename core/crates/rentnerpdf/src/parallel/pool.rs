//! A single admitted batch on lazily started, persistent render helpers.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};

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
        })
    }
}

/// An exclusive reservation for one synchronous map.
pub(super) struct Batch<'a> {
    pool: &'a WorkPool,
    workers: usize,
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.pool.busy.store(false, Ordering::Release);
    }
}

impl Batch<'_> {
    /// Dispatch independent work with one scratch state per participating
    /// thread. Workers claim small batches and write to their output slots
    /// in input order. Panics are propagated after all helpers have stopped.
    pub(super) fn map<T: Sync, S, R: Send>(
        self,
        items: &[T],
        chunk_size: usize,
        init: impl Fn() -> S + Sync,
        f: impl Fn(&mut S, &T) -> R + Sync,
    ) -> Vec<R> {
        let chunk_size = chunk_size.max(1);
        let mut results: Vec<_> = (0..items.len()).map(|_| None).collect();
        let slots: Vec<_> = results
            .chunks_mut(chunk_size)
            .map(|slots| Mutex::new(Some(slots)))
            .collect();
        let next = AtomicUsize::new(0);
        let cancelled = AtomicBool::new(false);
        let runtime = self.pool.runtime.get_or_init(Runtime::default);
        runtime.run(self.workers.min(slots.len()).saturating_sub(1), &|| {
            let _cancel_on_panic = CancelOnPanic(&cancelled);
            let mut scratch = None;
            while !cancelled.load(Ordering::Relaxed) {
                let chunk = next.fetch_add(1, Ordering::Relaxed);
                let Some(slot) = slots.get(chunk) else {
                    break;
                };
                let output = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(output) = output {
                    let scratch = scratch.get_or_insert_with(&init);
                    let start = chunk * chunk_size;
                    for (result, item) in output.iter_mut().zip(&items[start..]) {
                        *result = Some(f(scratch, item));
                    }
                }
            }
        });
        drop(slots);
        // A successful dispatch filled every slot. On unwind the
        // initialized results are dropped only after its helpers finish.
        debug_assert!(results.iter().all(Option::is_some));
        results.into_iter().flatten().collect()
    }
}

struct CancelOnPanic<'a>(&'a AtomicBool);

impl Drop for CancelOnPanic<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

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
    job: Option<Job>,
    pending: usize,
    panics: Vec<Panic>,
}

struct Helper {
    thread: JoinHandle<()>,
    ready: Arc<Condvar>,
    assigned: bool,
}

#[derive(Clone, Copy)]
struct Job {
    data: *const (),
    call: unsafe fn(*const ()),
}

// SAFETY: Scope::publish constructs the job from an immutable reference
// to a Sync callback. The publishing scope waits for every assignment to
// finish before its callback reference can expire.
#[allow(unsafe_code)]
unsafe impl Send for Job {}

struct Scope<'a, F> {
    shared: Option<&'a Shared>,
    work: &'a F,
}

impl<F: Fn() + Sync> Scope<'_, F> {
    fn publish(&self, state: &mut State, helpers: usize) {
        // SAFETY: The guard is created before the lock holding this
        // assignment. On both return and unwind it waits for all helpers,
        // then clears the job under the same lock before releasing `work`.
        state.job = Some(Job {
            data: std::ptr::from_ref(self.work).cast(),
            call: call::<F>,
        });
        state.pending = helpers;
        for helper in &mut state.helpers[..helpers] {
            helper.assigned = true;
            helper.ready.notify_one();
        }
    }
}

impl<F> Scope<'_, F> {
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
        state.job = None;
        std::mem::take(&mut state.panics)
    }
}

impl<F> Drop for Scope<'_, F> {
    fn drop(&mut self) {
        discard_panics(self.finish());
    }
}

#[allow(unsafe_code)]
unsafe fn call<F: Fn()>(data: *const ()) {
    // SAFETY: The type agrees with the erased callback, which is borrowed
    // by the scope until after this call returns or unwinds.
    unsafe { (&*data.cast::<F>())() }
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
    fn run(&self, helpers: usize, work: &(impl Fn() + Sync)) {
        let mut scope = Scope {
            shared: Some(&self.shared),
            work,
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
                assigned: false,
            });
        }
        let helpers = helpers.min(state.helpers.len());
        scope.publish(&mut state, helpers);
        drop(state);
        work();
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
        // Callback execution and panic payload destruction are outside
        // this lock. The guarded updates only move internal state.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run(&self, index: usize, ready: &Condvar) {
        let mut state = self.lock();
        loop {
            while !state.closed && !state.helpers[index].assigned {
                state = ready.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
            if state.closed {
                return;
            }
            state.helpers[index].assigned = false;
            let job = state.job;
            drop(state);
            let result = catch_unwind(AssertUnwindSafe(|| {
                if let Some(job) = job {
                    // SAFETY: The scope cannot clear this job or return
                    // until this helper decrements its pending count.
                    #[allow(unsafe_code)]
                    unsafe {
                        (job.call)(job.data)
                    };
                }
            }));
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
