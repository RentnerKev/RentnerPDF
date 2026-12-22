//! How the threads of one batch divide its items and hand in the results.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// The results of one batch, a chunk of consecutive items per slot.
pub(super) struct Slots<R> {
    items: usize,
    chunk_size: usize,
    chunks: Vec<Mutex<Vec<R>>>,
    next: AtomicUsize,
    /// A thread panicked: the others stop after their current chunk.
    cancelled: AtomicBool,
}

impl<R> Slots<R> {
    pub(super) fn new(items: usize, chunk_size: usize) -> Self {
        let chunk_size = chunk_size.max(1);
        Self {
            items,
            chunk_size,
            chunks: (0..items.div_ceil(chunk_size))
                .map(|_| Mutex::default())
                .collect(),
            next: AtomicUsize::new(0),
            cancelled: AtomicBool::new(false),
        }
    }

    pub(super) fn chunks(&self) -> usize {
        self.chunks.len()
    }

    /// One thread's access to the batch.
    pub(super) fn claims(&self) -> Claims<'_, R> {
        Claims(self)
    }

    /// The results in item order, once every thread has finished.
    pub(super) fn take(&self) -> Vec<R> {
        let mut results = Vec::with_capacity(self.items);
        for chunk in &self.chunks {
            results.append(&mut chunk.lock().unwrap_or_else(PoisonError::into_inner));
        }
        debug_assert_eq!(results.len(), self.items);
        results
    }
}

/// The items a thread works on: small chunks, claimed one after another, so
/// that no thread waits for the slowest one longer than a chunk takes.
pub(crate) struct Claims<'a, R>(&'a Slots<R>);

impl<R> Claims<'_, R> {
    /// Calls `f` with the index of every item this thread claims.
    pub(crate) fn each(self, mut f: impl FnMut(usize) -> R) {
        let slots = self.0;
        let _cancel_on_panic = CancelOnPanic(&slots.cancelled);
        while !slots.cancelled.load(Ordering::Relaxed) {
            let chunk = slots.next.fetch_add(1, Ordering::Relaxed);
            let Some(slot) = slots.chunks.get(chunk) else {
                break;
            };
            let start = chunk * slots.chunk_size;
            let end = slots.items.min(start + slots.chunk_size);
            let results = (start..end).map(&mut f).collect();
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = results;
        }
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
