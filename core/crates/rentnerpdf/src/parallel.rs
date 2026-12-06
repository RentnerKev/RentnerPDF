//! Work units of one render (concurrency model).
//!
//! A native engine admits one parallel dispatch at a time. The calling
//! thread processes one chunk and joins its helpers before returning the
//! ordered results. Overlapping renders and WebAssembly map serially.

#[cfg(not(target_arch = "wasm32"))]
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

#[cfg(not(target_arch = "wasm32"))]
use crate::engine::Engine;

/// Keep enough shaping jobs per worker to amortize starting scoped threads.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SHAPING_ITEMS_PER_WORKER: usize = 96;

/// The shared budget for native work units on one engine.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct WorkPool {
    threads: usize,
    busy: AtomicBool,
}

#[cfg(not(target_arch = "wasm32"))]
impl WorkPool {
    pub(crate) const fn new(threads: usize) -> Self {
        Self {
            threads,
            busy: AtomicBool::new(false),
        }
    }

    fn is_available(&self) -> bool {
        self.threads > 1 && !self.busy.load(Ordering::Acquire)
    }

    /// Reserve all helpers for this dispatch. Busy and nested dispatches can
    /// run serially without waiting for another caller or a helper.
    fn try_batch(&self, items: usize, minimum: usize) -> Option<Batch<'_>> {
        let workers = self.threads.min(items / minimum);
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

#[cfg(not(target_arch = "wasm32"))]
struct Batch<'a> {
    pool: &'a WorkPool,
    workers: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.pool.busy.store(false, Ordering::Release);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Batch<'_> {
    fn map<T: Sync, S, R: Send>(
        self,
        items: &[T],
        init: impl Fn() -> S + Sync,
        f: impl Fn(&mut S, &T) -> R + Sync,
    ) -> Vec<R> {
        thread::scope(|scope| {
            let mut workers = Vec::new();
            let mut remaining = items;
            let (init, f) = (&init, &f);
            for index in 0..self.workers - 1 {
                let length = remaining.len().div_ceil(self.workers - index);
                let (chunk, tail) = remaining.split_at(length);
                let started = thread::Builder::new()
                    .name(format!("rentnerpdf-work-{index}"))
                    .spawn_scoped(scope, move || map_chunk(chunk, init, f));
                let Ok(worker) = started else {
                    // The caller handles the entire unstarted suffix.
                    break;
                };
                workers.push(worker);
                remaining = tail;
            }

            if workers.is_empty() {
                return map_chunk(remaining, init, f);
            }
            // Join every helper, including when the caller's chunk unwinds.
            let last = catch_unwind(AssertUnwindSafe(|| map_chunk(remaining, init, f)));
            let mut results = Vec::with_capacity(items.len());
            let mut panic = None;
            for worker in workers {
                match worker.join() {
                    Ok(mut chunk) => results.append(&mut chunk),
                    Err(payload) => {
                        panic.get_or_insert(payload);
                    }
                }
            }
            let mut last = last.unwrap_or_else(|payload| resume_unwind(payload));
            if let Some(payload) = panic {
                resume_unwind(payload);
            }
            results.append(&mut last);
            results
        })
    }
}

/// Where a render's work units run.
#[derive(Clone, Copy, Default)]
pub(crate) struct Parallel<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    engine: Option<&'a Engine>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pool: Option<&'a WorkPool>,
    #[cfg(target_arch = "wasm32")]
    _pool: std::marker::PhantomData<&'a ()>,
}

impl<'a> Parallel<'a> {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn new(pool: Option<&'a WorkPool>) -> Self {
        Self { engine: None, pool }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn for_engine(engine: &'a Engine) -> Self {
        Self {
            engine: Some(engine),
            #[cfg(test)]
            pool: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pool(self) -> Option<&'a WorkPool> {
        if let Some(engine) = self.engine {
            return engine.parallel_pool();
        }
        #[cfg(test)]
        return self.pool;
        #[cfg(not(test))]
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn batch(self, items: usize, minimum: usize) -> Option<Batch<'a>> {
        let batch = self.pool()?.try_batch(items, minimum)?;
        // A second render can start between selecting the pool and reserving
        // it. Confirm eligibility before starting any helper.
        self.pool()?;
        Some(batch)
    }

    /// A preview for callers that collect batches before dispatching.
    pub(crate) fn is_enabled(self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.pool().is_some_and(WorkPool::is_available);
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// Maps independent, individually expensive jobs in input order.
    pub(crate) fn map_expensive<T: Sync, R: Send>(
        self,
        items: &[T],
        f: impl Fn(&T) -> R + Sync + Send,
    ) -> Vec<R> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(batch) = self.batch(items.len(), 1) {
            return batch.map(items, || (), |(), item| f(item));
        }
        items.iter().map(f).collect()
    }

    /// Maps in input order with one scratch state per worker or serial chunk.
    pub(crate) fn map<T, S, R>(
        self,
        items: &[T],
        init: impl Fn() -> S + Sync + Send,
        f: impl Fn(&mut S, &T) -> R + Sync + Send,
    ) -> Vec<R>
    where
        T: Sync,
        R: Send,
    {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(batch) = self.batch(items.len(), SHAPING_ITEMS_PER_WORKER) {
            return batch.map(items, init, f);
        }
        map_chunk(items, init, f)
    }
}

fn map_chunk<T, S, R>(items: &[T], init: impl Fn() -> S, f: impl Fn(&mut S, &T) -> R) -> Vec<R> {
    let mut state = init();
    items.iter().map(|item| f(&mut state, item)).collect()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
