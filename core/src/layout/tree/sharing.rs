//! Shares the shaping of equal texts: only the first of them is shaped.

use std::hash::Hasher;

use crate::hash::FxHasher;
use crate::layout::text::PreparedParagraph;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShapeReuse {
    Independent,
    GeneratedCell,
}

/// Group short repeats among the generated cells of large data tables.
/// A bounded 2-way set-associative table reuses hot repeats without wiping the
/// working set on unique IDs and stays O(1) even under adversarial inputs.
pub(super) const SHAPE_SHARE_MIN_JOBS: usize = 128;
pub(super) const SHAPE_SHARE_MAX_BYTES: usize = 128;
const SHAPE_SHARE_MAX_BUCKETS: usize = 4096;

#[derive(Clone, Copy)]
struct ShapeShareSlot<'a> {
    pub(super) style: *const PreparedParagraph,
    pub(super) text: &'a str,
    job: usize,
    hits: u8,
}

impl Default for ShapeShareSlot<'_> {
    fn default() -> Self {
        Self {
            style: std::ptr::null(),
            text: "",
            job: 0,
            hits: 0,
        }
    }
}

pub(super) struct ShapeShareCache<'a> {
    slots: Vec<ShapeShareSlot<'a>>,
    bucket_mask: usize,
}

impl<'a> ShapeShareCache<'a> {
    pub(super) fn new(expected_keys: usize) -> Self {
        let buckets = (expected_keys / 2)
            .next_power_of_two()
            .clamp(128, SHAPE_SHARE_MAX_BUCKETS);
        Self {
            slots: vec![ShapeShareSlot::default(); buckets * 2],
            bucket_mask: buckets - 1,
        }
    }

    #[inline]
    pub(super) fn lookup_or_insert(
        &mut self,
        style: *const PreparedParagraph,
        text: &'a str,
        next_job: usize,
    ) -> Option<usize> {
        let mut hasher = FxHasher::default();
        hasher.write_usize(style as usize);
        hasher.write(text.as_bytes());
        let base = ((hasher.finish() as usize) & self.bucket_mask) * 2;
        let first = &mut self.slots[base];
        if first.style == style && first.text == text {
            first.hits = first.hits.saturating_add(1);
            return Some(first.job);
        }
        if first.style.is_null() {
            *first = ShapeShareSlot {
                style,
                text,
                job: next_job,
                hits: 0,
            };
            return None;
        }
        let second = &mut self.slots[base + 1];
        if second.style == style && second.text == text {
            second.hits = second.hits.saturating_add(1);
            return Some(second.job);
        }
        if second.style.is_null() {
            *second = ShapeShareSlot {
                style,
                text,
                job: next_job,
                hits: 0,
            };
            return None;
        }
        // Evict the colder way and gently age the survivor so chronological
        // repeats (like dates across a year) turn over without evicting hot
        // descriptions or accounts on single-use IDs.
        let (victim, survivor) = if self.slots[base].hits < self.slots[base + 1].hits {
            (base, base + 1)
        } else {
            (base + 1, base)
        };
        self.slots[survivor].hits = self.slots[survivor].hits.saturating_sub(1);
        self.slots[victim] = ShapeShareSlot {
            style,
            text,
            job: next_job,
            hits: 0,
        };
        None
    }
}
