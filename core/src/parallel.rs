//! Work units of one render (concurrency model).
//!
//! A native engine admits one parallel dispatch at a time. The caller
//! and persistent helpers share the work and synchronize before returning
//! ordered results. Overlapping renders and WebAssembly map serially.
//!
//! The helpers outlive a render, so the work they get owns its data: it
//! shares what is large through `Arc`s and copies the rest.

#[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "maps serially"))]
mod claims;
#[cfg(not(target_arch = "wasm32"))]
mod pool;

use std::sync::Arc;

use claims::Claims;
#[cfg(not(target_arch = "wasm32"))]
use pool::Batch;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use pool::WorkPool;

#[cfg(not(target_arch = "wasm32"))]
use crate::engine::Engine;

/// Keep enough shaping jobs per worker to amortize waking parked helpers.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SHAPING_ITEMS_PER_WORKER: usize = 32;
#[cfg(not(target_arch = "wasm32"))]
const SHAPING_CHUNK_SIZE: usize = 8;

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
    pub(crate) fn map_expensive<T, R>(
        self,
        jobs: &Arc<Vec<T>>,
        f: impl Fn(&T) -> R + Send + Sync + 'static,
    ) -> Vec<R>
    where
        T: Send + Sync + 'static,
        R: Send + 'static,
    {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(batch) = self.batch(jobs.len(), 1) {
            let jobs = Arc::clone(jobs);
            return batch.run(1, move |claims| claims.each(|index| f(&jobs[index])));
        }
        jobs.iter().map(f).collect()
    }

    /// Maps `items` small jobs in input order: with `serial` on the caller,
    /// which can borrow everything, or with the work that `shared` returns
    /// on several threads. Each of them runs that work once and claims its
    /// share of the items.
    pub(crate) fn map<R, W>(
        self,
        items: usize,
        serial: impl FnOnce() -> Vec<R>,
        shared: impl FnOnce() -> W,
    ) -> Vec<R>
    where
        R: Send + 'static,
        W: Fn(Claims<'_, R>) + Send + Sync + 'static,
    {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(batch) = self.batch(items, SHAPING_ITEMS_PER_WORKER) {
            return batch.run(SHAPING_CHUNK_SIZE, shared());
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (items, shared);
        serial()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
