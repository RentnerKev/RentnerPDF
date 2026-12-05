//! Work units of one render on the engine's thread pool (concurrency model).
//!
//! Native engines with more than one thread own a rayon pool, created on
//! first use. A sole render hands independent, ordered work to it (shaping every
//! paragraph before layout); results come back in input order, so the
//! output is the same for every thread count. Whole renders never run as
//! rayon jobs: a render thread that waits for its work units blocks instead
//! of picking up another render (see `workers`). WebAssembly has no pool
//! and maps sequentially.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use crate::engine::Engine;

/// Fewer items are mapped on the calling thread: handing them to the pool
/// costs more than it saves.
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_ITEMS: usize = 64;

/// Items one pool thread takes at a time.
#[cfg(not(target_arch = "wasm32"))]
const MIN_CHUNK: usize = 16;

/// Where a render's work units run: the engine's pool, or the calling
/// thread.
#[derive(Clone, Copy, Default)]
pub(crate) struct Parallel<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    engine: Option<&'a Engine>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pool: Option<&'a rayon::ThreadPool>,
    #[cfg(target_arch = "wasm32")]
    _pool: std::marker::PhantomData<&'a ()>,
}

impl<'a> Parallel<'a> {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn new(pool: Option<&'a rayon::ThreadPool>) -> Self {
        Self {
            engine: None,
            pool,
        }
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
    fn pool(self) -> Option<&'a rayon::ThreadPool> {
        if let Some(engine) = self.engine {
            return engine.parallel_pool();
        }
        #[cfg(test)]
        return self.pool;
        #[cfg(not(test))]
        None
    }

    pub(crate) fn is_enabled(self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.pool().is_some();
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
        if items.len() > 1
            && let Some(pool) = self.pool()
        {
            return pool.install(|| items.par_iter().map(&f).collect());
        }
        items.iter().map(f).collect()
    }

    /// `f` applied to every item, in item order. Each thread of the pool
    /// gets its own state from `init` (for example a typesetter with its
    /// scratch buffers).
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
        if items.len() >= MIN_PARALLEL_ITEMS
            && let Some(pool) = self.pool()
            && pool.current_num_threads() > 1
        {
            return pool.install(|| {
                items
                    .par_iter()
                    .with_min_len(MIN_CHUNK)
                    .map_init(&init, |state, item| f(state, item))
                    .collect()
            });
        }
        let mut state = init();
        items.iter().map(|item| f(&mut state, item)).collect()
    }
}
