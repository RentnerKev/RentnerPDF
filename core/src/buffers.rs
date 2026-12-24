//! Large byte buffers that an engine keeps from one render to the next.
//!
//! A PDF of a megabyte needs a buffer of that size in every render, and so do
//! the copies of its images. An allocator can return such buffers to the
//! operating system as soon as they are free. The next render then pays for
//! each of their memory pages again: on Linux up to a quarter of the time of
//! an image catalog. The engine therefore keeps them itself, up to
//! [`MAX_KEPT_BYTES`].
//!
//! WebAssembly memory never shrinks, so its allocator keeps them anyway.

use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Allocators keep smaller buffers themselves.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MIN_BYTES: usize = 128 * 1024;
/// The memory an engine holds between renders at most.
#[cfg(not(target_arch = "wasm32"))]
const MAX_KEPT_BYTES: usize = 16 * 1024 * 1024;
/// A buffer that this many renders did not need is freed, so that the
/// buffers of one large PDF do not stay for the small ones after it.
#[cfg(not(target_arch = "wasm32"))]
const MAX_IDLE_RENDERS: u64 = 256;

#[derive(Default)]
pub(crate) struct Buffers {
    /// Renders so far, the clock of `MAX_IDLE_RENDERS`.
    #[cfg(not(target_arch = "wasm32"))]
    renders: AtomicU64,
    /// The free buffers, the one used last at the end.
    #[cfg(not(target_arch = "wasm32"))]
    kept: Mutex<Vec<Kept>>,
}

#[cfg(not(target_arch = "wasm32"))]
struct Kept {
    bytes: Vec<u8>,
    /// The render that gave it back.
    render: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl Buffers {
    /// Counts a render and frees what none of the last ones needed.
    pub(crate) fn begin_render(&self) {
        let render = self.renders.fetch_add(1, Ordering::Relaxed) + 1;
        if render.is_multiple_of(MAX_IDLE_RENDERS / 4) {
            self.lock()
                .retain(|kept| render.saturating_sub(kept.render) <= MAX_IDLE_RENDERS);
        }
    }

    /// An empty buffer for at least `capacity` bytes. A kept one can be up
    /// to twice as large, so that a small PDF never holds a huge buffer.
    pub(crate) fn take(&self, capacity: usize) -> Vec<u8> {
        if capacity >= MIN_BYTES {
            let mut kept = self.lock();
            let fits = capacity..=capacity.saturating_mul(2);
            let best = (0..kept.len())
                .filter(|&index| fits.contains(&kept[index].bytes.capacity()))
                .min_by_key(|&index| kept[index].bytes.capacity());
            if let Some(index) = best {
                return kept.remove(index).bytes;
            }
        }
        Vec::with_capacity(capacity)
    }

    /// Keeps `bytes` for a later render. The buffers that waited longest
    /// make room for it.
    pub(crate) fn give(&self, mut bytes: Vec<u8>) {
        if !(MIN_BYTES..=MAX_KEPT_BYTES).contains(&bytes.capacity()) {
            return;
        }
        bytes.clear();
        let render = self.renders.load(Ordering::Relaxed);
        let mut kept = self.lock();
        kept.push(Kept { bytes, render });
        let mut total: usize = kept.iter().map(|kept| kept.bytes.capacity()).sum();
        let excess = kept
            .iter()
            .take_while(|kept| {
                let over = total > MAX_KEPT_BYTES;
                total -= kept.bytes.capacity();
                over
            })
            .count();
        let freed: Vec<_> = kept.drain(..excess).collect();
        // The system call that unmaps a buffer needs no lock.
        drop(kept);
        drop(freed);
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Buffers {
    /// Keeps the buffer of `bytes` if they are a copy.
    pub(crate) fn give_back(&self, bytes: Cow<'_, [u8]>) {
        if let Cow::Owned(bytes) = bytes {
            self.give(bytes);
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Buffers {
    pub(crate) fn begin_render(&self) {}

    pub(crate) fn take(&self, capacity: usize) -> Vec<u8> {
        Vec::with_capacity(capacity)
    }

    pub(crate) fn give(&self, _bytes: Vec<u8>) {}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{Buffers, MAX_IDLE_RENDERS, MAX_KEPT_BYTES, MIN_BYTES};

    fn capacities(buffers: &Buffers) -> Vec<usize> {
        let kept = buffers.lock();
        kept.iter().map(|kept| kept.bytes.capacity()).collect()
    }

    #[test]
    fn a_kept_buffer_is_reused_empty_and_only_for_similar_sizes() {
        let buffers = Buffers::default();
        buffers.give(vec![1; 4 * MIN_BYTES]);
        buffers.give(vec![1; 3 * MIN_BYTES]);

        // Too small a request leaves both, too large a one as well.
        assert!(buffers.take(MIN_BYTES).capacity() < 2 * MIN_BYTES);
        assert!(buffers.take(5 * MIN_BYTES).capacity() >= 5 * MIN_BYTES);
        assert_eq!(capacities(&buffers), [4 * MIN_BYTES, 3 * MIN_BYTES]);

        let best = buffers.take(2 * MIN_BYTES);
        assert_eq!((best.len(), best.capacity()), (0, 3 * MIN_BYTES));
        assert_eq!(capacities(&buffers), [4 * MIN_BYTES]);
    }

    #[test]
    fn the_buffers_used_last_stay_below_the_limit() {
        let buffers = Buffers::default();
        buffers.give(Vec::with_capacity(MIN_BYTES - 1));
        buffers.give(Vec::with_capacity(MAX_KEPT_BYTES + 1));
        assert!(capacities(&buffers).is_empty());

        let part = MAX_KEPT_BYTES / 4;
        for extra in 0..6 {
            buffers.give(Vec::with_capacity(part - extra));
        }
        assert_eq!(
            capacities(&buffers),
            [part - 2, part - 3, part - 4, part - 5]
        );
        buffers.give(Vec::with_capacity(MAX_KEPT_BYTES));
        assert_eq!(capacities(&buffers), [MAX_KEPT_BYTES]);
    }

    #[test]
    fn small_renders_free_the_buffers_of_a_large_one() {
        let buffers = Buffers::default();
        buffers.begin_render();
        buffers.give(Vec::with_capacity(MIN_BYTES));
        for _ in 0..MAX_IDLE_RENDERS / 2 {
            buffers.begin_render();
        }
        assert_eq!(capacities(&buffers), [MIN_BYTES]);
        for _ in 0..MAX_IDLE_RENDERS {
            buffers.begin_render();
        }
        assert!(capacities(&buffers).is_empty());
    }
}
