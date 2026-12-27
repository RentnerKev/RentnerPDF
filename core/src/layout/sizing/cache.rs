//! Keeps the measurements of boxes and limits how often they are repeated.

use std::ops::Range;

use crate::layout::geometry::{LayoutInput, LayoutOutput, Margins, RequestedAxis, Size};

#[cfg(test)]
thread_local! {
    /// The work that this thread may still do, in the units of
    /// [`LayoutCaches::charge`]: tests of nested boxes read it from here.
    pub(in crate::layout) static WORK_BUDGET: std::cell::Cell<usize> =
        const { std::cell::Cell::new(usize::MAX) };
    /// Stands for [`EXTRA_WORK`]: without a limit, or none at all.
    pub(in crate::layout) static EXTRA_WORK_LIMIT: std::cell::Cell<ExtraWork> =
        const { std::cell::Cell::new(EXTRA_WORK) };
}

/// Measurements that a box with children gets in any case. Boxes in ordinary
/// documents need fewer than ten.
///
/// Some boxes, such as columns with a relative height and boxes with an
/// aspect ratio, measure a child at several sizes of their own. Nested in
/// each other, they can do so twice as often with every level, which only a
/// limit stops.
pub(in crate::layout) const BOX_MEASUREMENTS: usize = 64;

/// The work that a layout can put into measurements beyond
/// [`BOX_MEASUREMENTS`], in the units of [`LayoutCaches::charge`]. A few
/// boxes may need many measurements, and all of them are exact until this is
/// used up.
#[derive(Clone, Copy, Default)]
pub(in crate::layout) struct ExtraWork {
    /// For all boxes together. It does not depend on the size of the
    /// document, so other content next to these boxes changes nothing.
    pub(in crate::layout) shared: usize,
    /// For each box before it takes from there, so that many small groups of
    /// nested boxes, such as the rows of a table, are exact too.
    pub(in crate::layout) own: usize,
}

/// See [`ExtraWork`]: a layout that uses up the shared work takes a fraction
/// of a second longer.
pub(in crate::layout) const EXTRA_WORK: ExtraWork = ExtraWork {
    shared: 1_000_000,
    own: 4096,
};

/// What a grid and its children count in units of [`LayoutCaches::charge`]:
/// sizing the tracks takes longer than a line of boxes.
pub(super) const GRID_WEIGHT: usize = 4;

/// Measurements that every box can keep.
pub(super) const KEPT_MEASUREMENTS: usize = 8;

/// Measurements that boxes can keep beyond [`KEPT_MEASUREMENTS`], all
/// together: enough for nested boxes, and little memory next to that of a
/// large document. A box with children keeps up to [`BOX_MEASUREMENTS`].
const SPARE_MEASUREMENTS: usize = 1 << 16;

/// A query and its answer.
pub(super) struct Measurement {
    pub(super) input: LayoutInput,
    pub(super) size: Size<f32>,
    pub(super) before: Margins,
    pub(super) after: Margins,
    pub(super) through: bool,
    pub(super) baseline: Option<f32>,
}

impl Measurement {
    pub(super) fn new(input: LayoutInput, output: &LayoutOutput) -> Self {
        Self {
            input,
            size: output.size,
            before: output.before,
            after: output.after,
            through: output.through,
            baseline: output.baseline,
        }
    }

    /// The answer. Only placements pass on absolute descendants.
    fn output(&self) -> LayoutOutput {
        LayoutOutput {
            size: self.size,
            before: self.before,
            after: self.after,
            through: self.through,
            baseline: self.baseline,
            oof_candidates: Vec::new(),
        }
    }
}

/// Intrinsic and cross-axis measurements may be requested several times by
/// ancestors. Only measurement queries are cached. Placement always writes
/// the complete subtree for its chosen dimensions.
#[derive(Default)]
pub(super) struct MeasurementCache {
    pub(super) entries: Vec<Measurement>,
    /// How many of its [`BOX_MEASUREMENTS`] the box had.
    pub(super) measured: u8,
    /// How much of its own [`EXTRA_WORK`] the box used.
    pub(super) used: u16,
}

impl MeasurementCache {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn clear(&mut self) {
        if self.entries.capacity() > KEPT_MEASUREMENTS {
            self.entries = Vec::new();
        }
        self.entries.clear();
        self.measured = 0;
        self.used = 0;
    }

    pub(super) fn get(&self, input: LayoutInput) -> Option<LayoutOutput> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.input == input)
            .map(Measurement::output)
    }

    /// Keeps `entry`, in place of the oldest one without room for more,
    /// which comes from `spare` if there is any.
    pub(super) fn store(&mut self, entry: Measurement, spare: Option<&mut usize>) {
        let len = self.entries.len();
        if len >= KEPT_MEASUREMENTS && len == self.entries.capacity() {
            if len < BOX_MEASUREMENTS
                && let Some(spare) = spare
                && len <= *spare
            {
                *spare -= len;
                self.entries.reserve_exact(len);
            } else {
                self.entries.remove(0);
            }
        }
        self.entries.push(entry);
    }

    /// The last answer to a query like `input` at another size, if any
    /// tells the size along the requested axis.
    pub(super) fn latest(&self, input: LayoutInput) -> Option<LayoutOutput> {
        let answers = |entry: &&Measurement| {
            entry.input.axis == input.axis || entry.input.axis == RequestedAxis::Both
        };
        let alike = |entry: &&Measurement| {
            let key = &entry.input;
            // The size of the content, or one that was given.
            key.run_mode == input.run_mode
                && key.known_dimensions.width.is_some() == input.known_dimensions.width.is_some()
                && key.known_dimensions.height.is_some() == input.known_dimensions.height.is_some()
                && key.own_sizes == input.own_sizes
                && key.collapse == input.collapse
                && std::mem::discriminant(&key.available_space.width)
                    == std::mem::discriminant(&input.available_space.width)
        };
        let mut entries = self.entries.iter().rev().filter(answers);
        entries
            .clone()
            .find(alike)
            .or_else(|| entries.next())
            .map(Measurement::output)
    }
}

// Linear WebAssembly memory cannot shrink. Small blocks can reuse free
// space between prior allocations instead of growing memory for one arena.
#[cfg(any(target_arch = "wasm32", test))]
pub(super) const CACHE_BLOCK_LEN: usize = 1024;

#[cfg(not(any(target_arch = "wasm32", test)))]
pub(super) type CacheEntries = Vec<MeasurementCache>;

#[derive(Default)]
pub(in crate::layout) struct LayoutCaches {
    /// Dense cache slots in tree order when any node skips caching.
    pub(super) slots: Option<Vec<u32>>,
    /// First node in the cache (zero during document layout).
    pub(super) first_node: usize,
    pub(super) region_only: bool,
    /// What is left of [`EXTRA_WORK`], and what each box had.
    pub(super) extra_work: ExtraWork,
    /// Whether the box that is measured now takes its work from there, as
    /// it or one around it had its [`BOX_MEASUREMENTS`].
    pub(super) is_extra: bool,
    /// What is left to that box of its own.
    pub(super) own_work: usize,
    /// What is left of [`SPARE_MEASUREMENTS`].
    pub(super) spare: usize,
    pub(super) entries: CacheEntries,
}

impl LayoutCaches {
    pub(super) const SKIPPED: u32 = u32::MAX;

    pub(super) fn new(node_count: usize, mut slots: Option<Vec<u32>>) -> Self {
        let count = if let Some(slots) = &mut slots {
            // BoxId bounds the number of tree nodes to u32::MAX.
            let mut count = 0;
            for slot in slots {
                if *slot != Self::SKIPPED {
                    *slot = count;
                    count += 1;
                }
            }
            count as usize
        } else {
            node_count
        };
        #[cfg(not(any(target_arch = "wasm32", test)))]
        let entries = std::iter::repeat_with(MeasurementCache::new)
            .take(count)
            .collect();
        #[cfg(any(target_arch = "wasm32", test))]
        let entries = CacheEntries::new(count);
        Self {
            slots,
            first_node: 0,
            region_only: false,
            extra_work: ExtraWork::default(),
            is_extra: false,
            own_work: 0,
            spare: 0,
            entries,
        }
    }

    /// Starts one of `layouts` layouts that share [`EXTRA_WORK`], without
    /// kept measurements. Nested boxes with aspect ratios soon use up what
    /// they get, so a document `with_content_sizes` has no work for each box
    /// and keeps all answers.
    pub(super) fn start(&mut self, layouts: usize, with_content_sizes: bool) {
        #[cfg(not(test))]
        let work = EXTRA_WORK;
        #[cfg(test)]
        let work = EXTRA_WORK_LIMIT.get();
        let share = |work: usize| work / layouts.max(1);
        (self.extra_work.own, self.spare) = if with_content_sizes {
            (0, usize::MAX)
        } else {
            (share(work.own), SPARE_MEASUREMENTS)
        };
        self.extra_work.shared = share(work.shared);
    }

    /// Counts a measurement of the box with children at `index`. Returns
    /// false if it is one beyond [`BOX_MEASUREMENTS`].
    pub(super) fn count(&mut self, index: usize) -> bool {
        self.get_mut(index).is_some_and(|cache| {
            let counts = usize::from(cache.measured) < BOX_MEASUREMENTS;
            cache.measured += u8::from(counts);
            counts
        })
    }

    /// Starts a measurement of the box at `index` beyond its
    /// [`BOX_MEASUREMENTS`]. Returns false if no [`EXTRA_WORK`] is left.
    pub(super) fn start_extra(&mut self, index: usize) -> bool {
        if !self.is_extra {
            let used = self.get(index).map_or(0, |cache| cache.used);
            self.own_work = self.extra_work.own.saturating_sub(used.into());
            self.is_extra = true;
        }
        self.own_work > 0 || self.extra_work.shared > 0
    }

    /// Ends what [`Self::start_extra`] started for the box at `index`.
    pub(super) fn end_extra(&mut self, index: usize) {
        self.is_extra = false;
        let used = self.extra_work.own - self.own_work;
        if let Some(cache) = self.get_mut(index) {
            cache.used = used.try_into().unwrap_or(u16::MAX);
        }
    }

    /// Takes work from [`EXTRA_WORK`] within a measurement that does so. One
    /// unit is a box or a child that it asks, a table cell, or a line or so
    /// of text; each takes about as long.
    #[inline]
    pub(in crate::layout) fn charge(&mut self, work: impl FnOnce() -> usize) {
        if !cfg!(test) && !self.is_extra {
            return;
        }
        let work = work();
        #[cfg(test)]
        {
            let left = WORK_BUDGET.get();
            assert!(left >= work, "the work budget of the test is used up");
            WORK_BUDGET.set(left - work);
        }
        if self.is_extra {
            let own = self.own_work.min(work);
            self.own_work -= own;
            self.extra_work.shared = self.extra_work.shared.saturating_sub(work - own);
        }
    }

    pub(in crate::layout) fn is_skipped(&self, index: usize) -> bool {
        self.slots.as_ref().and_then(|slots| slots.get(index)) == Some(&Self::SKIPPED)
    }

    fn slot(&self, index: usize) -> Option<usize> {
        match &self.slots {
            Some(slots) => slots.get(index).map(|&slot| slot as usize),
            None => index.checked_sub(self.first_node),
        }
    }

    pub(super) fn get(&self, index: usize) -> Option<&MeasurementCache> {
        self.entries.get(self.slot(index)?)
    }

    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut MeasurementCache> {
        let slot = self.slot(index)?;
        self.entries.get_mut(slot)
    }

    pub(super) fn clear_range(&mut self, range: Range<usize>) {
        #[cfg(not(any(target_arch = "wasm32", test)))]
        if self.slots.is_none() {
            let local = range.start.saturating_sub(self.first_node)
                ..range.end.saturating_sub(self.first_node);
            for cache in self.entries.get_mut(local).unwrap_or(&mut []) {
                cache.clear();
            }
            return;
        }
        for index in range {
            if let Some(cache) = self.get_mut(index) {
                cache.clear();
            }
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Default)]
pub(super) struct CacheEntries {
    pub(super) first: Box<[MeasurementCache]>,
    pub(super) rest: Vec<Box<[MeasurementCache]>>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl CacheEntries {
    pub(super) fn new(count: usize) -> Self {
        let block = |len| {
            std::iter::repeat_with(MeasurementCache::new)
                .take(len)
                .collect()
        };
        let first = count.min(CACHE_BLOCK_LEN);
        let remaining = count - first;
        Self {
            first: block(first),
            rest: (0..remaining)
                .step_by(CACHE_BLOCK_LEN)
                .map(|start| block((remaining - start).min(CACHE_BLOCK_LEN)))
                .collect(),
        }
    }

    pub(super) fn get(&self, index: usize) -> Option<&MeasurementCache> {
        if index < CACHE_BLOCK_LEN {
            return self.first.get(index);
        }
        self.rest
            .get(index / CACHE_BLOCK_LEN - 1)?
            .get(index % CACHE_BLOCK_LEN)
    }

    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut MeasurementCache> {
        if index < CACHE_BLOCK_LEN {
            return self.first.get_mut(index);
        }
        self.rest
            .get_mut(index / CACHE_BLOCK_LEN - 1)?
            .get_mut(index % CACHE_BLOCK_LEN)
    }

    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut MeasurementCache> {
        self.first.iter_mut().chain(self.rest.iter_mut().flatten())
    }
}
