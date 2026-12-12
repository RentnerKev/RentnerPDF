//! Work units of one render (concurrency model).
//!
//! A native engine admits one parallel dispatch at a time. The caller
//! and persistent helpers share the work and synchronize before returning
//! ordered results. Overlapping renders and WebAssembly map serially.

#[cfg(not(target_arch = "wasm32"))]
mod pool;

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
    pub(crate) fn map_expensive<T: Sync, R: Send>(
        self,
        items: &[T],
        f: impl Fn(&T) -> R + Sync + Send,
    ) -> Vec<R> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(batch) = self.batch(items.len(), 1) {
            return batch.map(items, 1, || (), |(), item| f(item));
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
            return batch.map(items, SHAPING_CHUNK_SIZE, init, f);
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
