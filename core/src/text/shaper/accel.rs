//! Immutable per-face OpenType shaping acceleration structures.
//!
//! Built lazily once per registered `Face` (via `OnceLock`) and shared
//! lock-free across all render threads:
//! - Cached SFNT table byte ranges (avoiding repeated directory scans)
//! - Pre-decoded `hmtx` advances for horizontal static / default-location runs
//! - Pre-decoded `GDEF` glyph classes (O(1) array load instead of binary search)
//! - Per-lookup 128-bit bloom + min/max glyph digests (including Format 3
//!   contextual subtables and 2nd-component digests for LigatureSub lookups)
//! - Precompiled O(1) horizontal PairPos kerning tables

use std::ops::Range;
use std::sync::{Arc, OnceLock};

use crate::fonts::sfnt::layout::{ClassDefinition, GlyphDefinitions, Layout, Lookup};
use crate::fonts::sfnt::{FontRef, GlyphId, Location, Tag};

use super::{Glyph, MAX_CONTEXT, Position, broken_definitions, i16_at, offset, u16_at};

/// Upper bounds for precompiled per-face lookup tables so pathological or
/// huge CJK fonts keep bounded memory and fall back to on-demand reads.
const MAX_GDEF_GLYPHS: usize = 65_536;
const MAX_COMPILED_PAIR_SPAN: usize = 16_384;
const MAX_COMPILED_PAIR_ENTRIES: usize = 32_768;
const MAX_LIGATURE_SCAN: usize = 16_384;

/// Compact glyph-set summary: exact `[min, max]` bounds plus two 64-bit bloom
/// filters keyed by `gid & 63` and `(gid >> 4) & 63`.
#[derive(Clone, Copy)]
pub(super) struct GlyphDigest {
    min: u16,
    max: u16,
    mask0: u64,
    mask1: u64,
}

impl GlyphDigest {
    pub(super) const EMPTY: Self = Self {
        min: u16::MAX,
        max: 0,
        mask0: 0,
        mask1: 0,
    };

    pub(super) const ALL: Self = Self {
        min: 0,
        max: u16::MAX,
        mask0: u64::MAX,
        mask1: u64::MAX,
    };

    #[inline(always)]
    pub(super) fn add(&mut self, gid: u16) {
        if gid < self.min {
            self.min = gid;
        }
        if gid > self.max {
            self.max = gid;
        }
        self.mask0 |= 1_u64 << (gid & 63);
        self.mask1 |= 1_u64 << ((gid >> 4) & 63);
    }

    pub(super) fn add_range(&mut self, start: u16, end: u16) {
        if start > end {
            return;
        }
        if start < self.min {
            self.min = start;
        }
        if end > self.max {
            self.max = end;
        }
        let span = usize::from(end - start);
        if span >= 63 {
            self.mask0 = u64::MAX;
            if span >= 1023 {
                self.mask1 = u64::MAX;
            } else {
                let lo = start >> 4;
                let hi = end >> 4;
                for bucket in lo..=hi {
                    self.mask1 |= 1_u64 << (bucket & 63);
                }
            }
        } else {
            for gid in start..=end {
                self.mask0 |= 1_u64 << (gid & 63);
                self.mask1 |= 1_u64 << ((gid >> 4) & 63);
            }
        }
    }

    #[inline(always)]
    pub(super) fn intersects(self, other: Self) -> bool {
        self.min <= other.max
            && other.min <= self.max
            && (self.mask0 & other.mask0) != 0
            && (self.mask1 & other.mask1) != 0
    }

    #[inline(always)]
    pub(super) fn may_contain(self, gid: u16) -> bool {
        gid >= self.min
            && gid <= self.max
            && (self.mask0 & (1_u64 << (gid & 63))) != 0
            && (self.mask1 & (1_u64 << ((gid >> 4) & 63))) != 0
    }
}

/// Precomputed acceleration metadata for a single GSUB or GPOS lookup.
pub(super) struct CompiledLookup {
    pub(super) subtable_count: u16,
    pub(super) reverse: bool,
    pub(super) first: GlyphDigest,
    /// If every subtable in this lookup requires a second glyph from a known
    /// set (for example, GSUB LigatureSub with `componentCount >= 2`), any run
    /// whose glyph set does not intersect `second` can skip the entire lookup.
    pub(super) second: Option<GlyphDigest>,
    /// Precompiled horizontal PairPos tables (`valueFormat1 == 4`, `valueFormat2 == 0`).
    pub(super) pairs: Option<Arc<CompiledPairLookup>>,
}

/// Precompiled horizontal PairPos lookup (`valueFormat1 == 4`, `valueFormat2 == 0`).
pub(super) struct CompiledPairLookup {
    pub(super) flags: u16,
    subtables: Vec<CompiledPairSubtable>,
}

enum CompiledPairSubtable {
    Format1 {
        min_gid: u16,
        /// `u16::MAX` means uncovered; otherwise index into `set_offsets`.
        cov: Box<[u16]>,
        /// Length = `num_sets + 1`, slicing `pairs`.
        set_offsets: Box<[u32]>,
        /// `(second_gid, x_advance)` in exact PairSet order.
        pairs: Box<[(u16, i16)]>,
    },
    Format2U8 {
        min_gid: u16,
        /// `u8::MAX` means uncovered or class1 >= class1_count.
        class1: Box<[u8]>,
        /// `u8::MAX` means class2 >= class2_count; beyond slice means class 0.
        class2: Box<[u8]>,
        class2_count: u16,
        values: Box<[i16]>,
    },
    Format2U16 {
        min_gid: u16,
        /// `u16::MAX` means uncovered or class1 >= class1_count.
        class1: Box<[u16]>,
        /// `u16::MAX` means class2 >= class2_count; beyond slice means class 0.
        class2: Box<[u16]>,
        class2_count: u16,
        values: Box<[i16]>,
    },
}

impl CompiledPairLookup {
    #[inline]
    pub(super) fn subtable_count(&self) -> usize {
        self.subtables.len()
    }

    /// Evaluates the first matching subtable for `(g1, g2)`, returning the
    /// `x_advance` adjustment (including `Some(0)` when a subtable matches
    /// with a zero adjustment so later subtables are not consulted).
    #[inline(always)]
    pub(super) fn kern(&self, g1: u16, g2: u16) -> Option<i16> {
        for sub in &self.subtables {
            if let Some(adj) = sub.lookup(g1, g2) {
                return Some(adj);
            }
        }
        None
    }

    /// Applies horizontal kerning across an entire contiguous run when no
    /// glyphs can be skipped by the lookup filter.
    pub(super) fn apply_slice(&self, items: &[Glyph], pos: &mut [Position]) {
        let last = items.len().min(pos.len()).saturating_sub(1);
        if last == 0 {
            return;
        }
        let pos = &mut pos[..last];
        match self.subtables.as_slice() {
            [
                CompiledPairSubtable::Format1 {
                    min_gid: f1_min,
                    cov: f1_cov,
                    set_offsets: f1_offsets,
                    pairs: f1_pairs,
                },
                CompiledPairSubtable::Format2U8 {
                    min_gid: f2_min,
                    class1: f2_c1,
                    class2: f2_c2,
                    class2_count: f2_c2_count,
                    values: f2_vals,
                },
            ] => {
                let f1_min = *f1_min;
                let f2_min = *f2_min;
                let f2_c2_count = usize::from(*f2_c2_count);
                let mut g1 = items[0].id;
                for (i, slot) in pos.iter_mut().enumerate() {
                    let g2 = items[i + 1].id;
                    let adj = lookup_format1(f1_min, f1_cov, f1_offsets, f1_pairs, g1, g2).or_else(
                        || lookup_format2_u8(f2_min, f2_c1, f2_c2, f2_c2_count, f2_vals, g1, g2),
                    );
                    if let Some(adj) = adj
                        && adj != 0
                    {
                        slot.x_advance = slot.x_advance.saturating_add(i32::from(adj));
                    }
                    g1 = g2;
                }
            }
            [
                CompiledPairSubtable::Format2U8 {
                    min_gid,
                    class1,
                    class2,
                    class2_count,
                    values,
                },
            ] => {
                let min_gid = *min_gid;
                let c2_count = usize::from(*class2_count);
                let mut g1 = items[0].id;
                for (i, slot) in pos.iter_mut().enumerate() {
                    let g2 = items[i + 1].id;
                    if let Some(adj) =
                        lookup_format2_u8(min_gid, class1, class2, c2_count, values, g1, g2)
                        && adj != 0
                    {
                        slot.x_advance = slot.x_advance.saturating_add(i32::from(adj));
                    }
                    g1 = g2;
                }
            }
            [
                CompiledPairSubtable::Format1 {
                    min_gid,
                    cov,
                    set_offsets,
                    pairs,
                },
            ] => {
                let min_gid = *min_gid;
                let mut g1 = items[0].id;
                for (i, slot) in pos.iter_mut().enumerate() {
                    let g2 = items[i + 1].id;
                    if let Some(adj) = lookup_format1(min_gid, cov, set_offsets, pairs, g1, g2)
                        && adj != 0
                    {
                        slot.x_advance = slot.x_advance.saturating_add(i32::from(adj));
                    }
                    g1 = g2;
                }
            }
            _ => {
                let mut g1 = items[0].id;
                for (i, slot) in pos.iter_mut().enumerate() {
                    let g2 = items[i + 1].id;
                    if let Some(adj) = self.kern(g1, g2)
                        && adj != 0
                    {
                        slot.x_advance = slot.x_advance.saturating_add(i32::from(adj));
                    }
                    g1 = g2;
                }
            }
        }
    }
}

#[inline(always)]
fn lookup_format1(
    min_gid: u16,
    cov: &[u16],
    set_offsets: &[u32],
    pairs: &[(u16, i16)],
    g1: u16,
    g2: u16,
) -> Option<i16> {
    let idx = usize::from(g1.wrapping_sub(min_gid));
    let set = *cov.get(idx)?;
    if set == u16::MAX {
        return None;
    }
    let set = usize::from(set);
    let start = *set_offsets.get(set)? as usize;
    let end = *set_offsets.get(set + 1)? as usize;
    let slice = pairs.get(start..end)?;
    let mut low = 0;
    let mut high = slice.len();
    while low < high {
        let mid = low + (high - low) / 2;
        let (second, adj) = slice[mid];
        match second.cmp(&g2) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => return Some(adj),
        }
    }
    None
}

#[inline(always)]
fn lookup_format2_u8(
    min_gid: u16,
    class1: &[u8],
    class2: &[u8],
    class2_count: usize,
    values: &[i16],
    g1: u16,
    g2: u16,
) -> Option<i16> {
    let idx = usize::from(g1.wrapping_sub(min_gid));
    let c1 = *class1.get(idx)?;
    if c1 == u8::MAX {
        return None;
    }
    let c2 = class2.get(usize::from(g2)).copied().unwrap_or(0);
    if c2 == u8::MAX {
        return None;
    }
    values
        .get(usize::from(c1) * class2_count + usize::from(c2))
        .copied()
}

impl CompiledPairSubtable {
    #[inline(always)]
    fn lookup(&self, g1: u16, g2: u16) -> Option<i16> {
        match self {
            Self::Format1 {
                min_gid,
                cov,
                set_offsets,
                pairs,
            } => lookup_format1(*min_gid, cov, set_offsets, pairs, g1, g2),
            Self::Format2U8 {
                min_gid,
                class1,
                class2,
                class2_count,
                values,
            } => lookup_format2_u8(
                *min_gid,
                class1,
                class2,
                usize::from(*class2_count),
                values,
                g1,
                g2,
            ),
            Self::Format2U16 {
                min_gid,
                class1,
                class2,
                class2_count,
                values,
            } => {
                let idx = usize::from(g1.wrapping_sub(*min_gid));
                let c1 = *class1.get(idx)?;
                if c1 == u16::MAX {
                    return None;
                }
                let c2 = class2.get(usize::from(g2)).copied().unwrap_or(0);
                if c2 == u16::MAX {
                    return None;
                }
                values
                    .get(usize::from(c1) * usize::from(*class2_count) + usize::from(c2))
                    .copied()
            }
        }
    }
}

/// Per-face shaping accelerator owned by `Face` behind a `OnceLock`.
pub(crate) struct ShapingFace {
    gdef: Option<Range<usize>>,
    gsub: Option<Range<usize>>,
    gpos: Option<Range<usize>>,
    kern: Option<Range<usize>>,
    has_variations: bool,
    glyph_count: u32,
    hmtx_advances: Box<[u16]>,
    gdef_classes: Option<Box<[u8]>>,
    gsub_lookups: Box<[OnceLock<Arc<CompiledLookup>>]>,
    gpos_lookups: Box<[OnceLock<Arc<CompiledLookup>>]>,
}

impl ShapingFace {
    pub(crate) fn new(data: &[u8]) -> Option<Self> {
        let font = FontRef::from_index(data, 0).ok()?;
        let base = data.as_ptr().addr();
        let range = |tag: &[u8; 4]| -> Option<Range<usize>> {
            let slice = font.table_data(Tag::new(tag))?;
            let start = slice.as_ptr().addr().checked_sub(base)?;
            let end = start.checked_add(slice.len())?;
            (end <= data.len()).then_some(start..end)
        };
        let gsub = range(b"GSUB");
        let gpos = range(b"GPOS");
        let length = |table: &Option<Range<usize>>| table.as_ref().map_or(0, Range::len);
        let gdef = range(b"GDEF").filter(|gdef| {
            !broken_definitions::are_broken(gdef.len(), length(&gsub), length(&gpos))
        });
        let kern = range(b"kern");
        let has_variations = font.table_data(Tag::new(b"HVAR")).is_some()
            || font.table_data(Tag::new(b"VVAR")).is_some()
            || font.table_data(Tag::new(b"gvar")).is_some()
            || font.table_data(Tag::new(b"MVAR")).is_some();
        let glyph_count = font.num_glyphs();

        let hmtx_advances = font
            .hmtx()
            .ok()
            .map(|hmtx| {
                let count = hmtx.long_metric_count();
                let mut advances = Vec::with_capacity(count);
                for index in 0..count {
                    advances.push(hmtx.advance(index).unwrap_or(0));
                }
                advances.into_boxed_slice()
            })
            .unwrap_or_default();

        let gdef_classes = gdef
            .as_ref()
            .and_then(|r| GlyphDefinitions::read(&data[r.clone()]).ok())
            .and_then(GlyphDefinitions::glyph_classes)
            .and_then(|class_def| decode_gdef_classes(class_def, glyph_count));

        let gsub_count = gsub
            .as_ref()
            .and_then(|r| Layout::read_gsub(&data[r.clone()]).ok())
            .map_or(0, Layout::lookup_count);
        let gpos_count = gpos
            .as_ref()
            .and_then(|r| Layout::read_gpos(&data[r.clone()]).ok())
            .map_or(0, Layout::lookup_count);

        Some(Self {
            gdef,
            gsub,
            gpos,
            kern,
            has_variations,
            glyph_count,
            hmtx_advances,
            gdef_classes,
            gsub_lookups: (0..gsub_count).map(|_| OnceLock::new()).collect(),
            gpos_lookups: (0..gpos_count).map(|_| OnceLock::new()).collect(),
        })
    }

    #[inline]
    pub(super) fn gdef<'a>(&self, data: &'a [u8]) -> Option<GlyphDefinitions<'a>> {
        let range = self.gdef.as_ref()?;
        GlyphDefinitions::read(data.get(range.clone())?).ok()
    }

    #[inline]
    pub(super) fn gsub<'a>(&self, data: &'a [u8]) -> Option<Layout<'a>> {
        let range = self.gsub.as_ref()?;
        Layout::read_gsub(data.get(range.clone())?).ok()
    }

    #[inline]
    pub(super) fn gpos<'a>(&self, data: &'a [u8]) -> Option<Layout<'a>> {
        let range = self.gpos.as_ref()?;
        Layout::read_gpos(data.get(range.clone())?).ok()
    }

    #[inline]
    pub(super) fn kern<'a>(&self, data: &'a [u8]) -> Option<&'a [u8]> {
        let range = self.kern.as_ref()?;
        data.get(range.clone())
    }

    #[inline]
    pub(super) fn gdef_classes(&self) -> Option<&[u8]> {
        self.gdef_classes.as_deref()
    }

    #[inline]
    pub(super) fn use_fast_horizontal_metrics(&self, location: &Location) -> bool {
        !self.has_variations || location.effective_coords().is_empty()
    }

    #[inline(always)]
    pub(super) fn horizontal_advance(&self, gid: u16) -> i32 {
        let id = u32::from(gid);
        if id >= self.glyph_count || self.hmtx_advances.is_empty() {
            return 0;
        }
        let idx = usize::from(gid).min(self.hmtx_advances.len() - 1);
        i32::from(self.hmtx_advances[idx])
    }

    pub(super) fn compiled_gsub(&self, data: &[u8], index: u16) -> Option<Arc<CompiledLookup>> {
        let slot = self.gsub_lookups.get(usize::from(index))?;
        Some(Arc::clone(slot.get_or_init(|| {
            let compiled = self
                .gsub(data)
                .and_then(|layout| layout.lookup(index))
                .map_or_else(CompiledLookup::fallback, |lookup| {
                    compile_lookup(lookup, true, self.gdef_classes.is_some())
                });
            Arc::new(compiled)
        })))
    }

    pub(super) fn compiled_gpos(&self, data: &[u8], index: u16) -> Option<Arc<CompiledLookup>> {
        let slot = self.gpos_lookups.get(usize::from(index))?;
        Some(Arc::clone(slot.get_or_init(|| {
            let compiled = self
                .gpos(data)
                .and_then(|layout| layout.lookup(index))
                .map_or_else(CompiledLookup::fallback, |lookup| {
                    compile_lookup(lookup, false, self.gdef_classes.is_some())
                });
            Arc::new(compiled)
        })))
    }
}

impl CompiledLookup {
    fn fallback() -> Self {
        Self {
            subtable_count: 0,
            reverse: false,
            first: GlyphDigest::ALL,
            second: None,
            pairs: None,
        }
    }
}

/// Compiles one lookup directly from a `Lookup` (also used by `Plan::new`
/// without a `ShapingFace`, e.g., in unit tests).
pub(super) fn compile_lookup(
    lookup: Lookup<'_>,
    gsub: bool,
    has_gdef_classes: bool,
) -> CompiledLookup {
    let subtable_count = lookup.subtable_count();
    let flags = lookup.flags();
    let reverse =
        gsub && (lookup.lookup_type() == 8 || lookup.subtable(0).is_some_and(|(op, _)| op == 8));

    let mut first = GlyphDigest::EMPTY;
    let mut all_have_second = subtable_count > 0;
    let mut second = GlyphDigest::EMPTY;
    let mut scanned_rules = 0usize;

    for sub in 0..subtable_count {
        let Some((op, data)) = lookup.subtable(sub as u16) else {
            first = GlyphDigest::ALL;
            all_have_second = false;
            continue;
        };
        match first_input_coverage(op, data, gsub) {
            CoverageResult::Table(cov) => {
                if !collect_coverage_digest(cov, &mut first) {
                    first = GlyphDigest::ALL;
                }
            }
            CoverageResult::Empty => {}
            CoverageResult::Unknown => {
                first = GlyphDigest::ALL;
            }
        }
        if all_have_second {
            let ok = if gsub && op == 4 {
                collect_ligature_second_digest(data, &mut second, &mut scanned_rules)
            } else if (gsub && (op == 5 || op == 6)) || (!gsub && (op == 7 || op == 8)) {
                let chain = (gsub && op == 6) || (!gsub && op == 8);
                collect_context_second_digest(data, chain, &mut second, &mut scanned_rules)
            } else {
                false
            };
            if !ok {
                all_have_second = false;
            }
        }
    }

    let has_exclusions = flags & 0xFF1E != 0;
    let stable_classes = has_gdef_classes || !has_exclusions;
    let pairs = if !gsub && stable_classes && (1..=4).contains(&subtable_count) {
        compile_pair_lookup(lookup, flags).map(Arc::new)
    } else {
        None
    };

    CompiledLookup {
        subtable_count: u16::try_from(subtable_count).unwrap_or(u16::MAX),
        reverse,
        first,
        second: all_have_second.then_some(second),
        pairs,
    }
}

enum CoverageResult<'a> {
    Table(&'a [u8]),
    Empty,
    Unknown,
}

fn first_input_coverage(op: u16, data: &[u8], gsub: bool) -> CoverageResult<'_> {
    let (is_context, is_chain) = if gsub {
        (op == 5, op == 6)
    } else {
        (op == 7, op == 8)
    };
    if is_context || is_chain {
        let Some(format) = u16_at(data, 0) else {
            return CoverageResult::Empty;
        };
        match format {
            1 | 2 => match offset(data, 2) {
                Some(cov) => CoverageResult::Table(cov),
                None => CoverageResult::Empty,
            },
            3 => {
                if is_chain {
                    let Some(backtrack) = u16_at(data, 2) else {
                        return CoverageResult::Empty;
                    };
                    let input_at = 4 + usize::from(backtrack) * 2;
                    let Some(input_count) = u16_at(data, input_at) else {
                        return CoverageResult::Empty;
                    };
                    if input_count == 0 {
                        return CoverageResult::Empty;
                    }
                    match offset(data, input_at + 2) {
                        Some(cov) => CoverageResult::Table(cov),
                        None => CoverageResult::Empty,
                    }
                } else {
                    let Some(input_count) = u16_at(data, 2) else {
                        return CoverageResult::Empty;
                    };
                    if input_count == 0 {
                        return CoverageResult::Empty;
                    }
                    match offset(data, 6) {
                        Some(cov) => CoverageResult::Table(cov),
                        None => CoverageResult::Empty,
                    }
                }
            }
            _ => CoverageResult::Empty,
        }
    } else if (gsub && matches!(op, 1..=4 | 8)) || (!gsub && matches!(op, 1..=6)) {
        match offset(data, 2) {
            Some(cov) => CoverageResult::Table(cov),
            None => CoverageResult::Empty,
        }
    } else {
        CoverageResult::Unknown
    }
}

fn collect_coverage_digest(cov: &[u8], digest: &mut GlyphDigest) -> bool {
    let Some(format) = u16_at(cov, 0) else {
        return false;
    };
    let Some(count) = u16_at(cov, 2) else {
        return false;
    };
    match format {
        1 => {
            let entries = usize::from(count).min(cov.len().saturating_sub(4) / 2);
            for i in 0..entries {
                if let Some(gid) = u16_at(cov, 4 + i * 2) {
                    digest.add(gid);
                }
            }
            true
        }
        2 => {
            let entries = usize::from(count).min(cov.len().saturating_sub(4) / 6);
            for i in 0..entries {
                let at = 4 + i * 6;
                if let (Some(start), Some(end)) = (u16_at(cov, at), u16_at(cov, at + 2)) {
                    digest.add_range(start, end);
                }
            }
            true
        }
        _ => false,
    }
}

fn collect_ligature_second_digest(
    data: &[u8],
    digest: &mut GlyphDigest,
    total_ligs: &mut usize,
) -> bool {
    if u16_at(data, 0) != Some(1) {
        return false;
    }
    let Some(set_count) = u16_at(data, 4) else {
        return false;
    };
    let sets = usize::from(set_count).min(data.len().saturating_sub(6) / 2);
    for row in 0..sets {
        let Some(options) = offset(data, 6 + row * 2) else {
            continue;
        };
        let Some(size) = u16_at(options, 0) else {
            continue;
        };
        let count = usize::from(size).min(options.len().saturating_sub(2) / 2);
        *total_ligs = total_ligs.saturating_add(count);
        if *total_ligs > MAX_LIGATURE_SCAN {
            return false;
        }
        for i in 0..count {
            let Some(lig) = offset(options, 2 + i * 2) else {
                continue;
            };
            let Some(components) = u16_at(lig, 2) else {
                continue;
            };
            // A 1-component ligature needs no second glyph in the run.
            if components < 2 {
                return false;
            }
            let Some(second_gid) = u16_at(lig, 4) else {
                continue;
            };
            digest.add(second_gid);
        }
    }
    true
}

/// Collects a required secondary glyph digest for a contextual or chaining
/// contextual subtable (Formats 1, 2, 3). Every matchable rule must require
/// at least one glyph beyond `input[0]` from a known non-zero class or
/// coverage; otherwise returns `false`.
fn collect_context_second_digest(
    data: &[u8],
    chain: bool,
    digest: &mut GlyphDigest,
    scanned_rules: &mut usize,
) -> bool {
    let Some(format) = u16_at(data, 0) else {
        return true;
    };
    match format {
        3 => {
            if chain {
                let Some(bc) = u16_at(data, 2).map(usize::from) else {
                    return true;
                };
                if bc > MAX_CONTEXT {
                    return true;
                }
                let ba = 4usize;
                let Some(cursor) = ba.checked_add(bc * 2) else {
                    return true;
                };
                let Some(ic) = u16_at(data, cursor).map(usize::from) else {
                    return true;
                };
                if ic == 0 || ic > MAX_CONTEXT {
                    return true;
                }
                let ia = cursor + 2;
                let Some(cursor) = ia.checked_add(ic * 2) else {
                    return true;
                };
                let Some(ac) = u16_at(data, cursor).map(usize::from) else {
                    return true;
                };
                if ac > MAX_CONTEXT {
                    return true;
                }
                let aa = cursor + 2;
                let Some(cursor) = aa.checked_add(ac * 2) else {
                    return true;
                };
                let Some(sc) = u16_at(data, cursor).map(usize::from) else {
                    return true;
                };
                if sc > MAX_CONTEXT {
                    return true;
                }
                let cov_at = if ac >= 1 {
                    aa
                } else if ic >= 2 {
                    ia + 2
                } else if bc >= 1 {
                    ba
                } else {
                    return false;
                };
                match offset(data, cov_at) {
                    Some(cov) => collect_coverage_digest(cov, digest),
                    None => true,
                }
            } else {
                let Some(ic) = u16_at(data, 2).map(usize::from) else {
                    return true;
                };
                let Some(sc) = u16_at(data, 4).map(usize::from) else {
                    return true;
                };
                if ic == 0 || ic > MAX_CONTEXT || sc > MAX_CONTEXT {
                    return true;
                }
                if ic < 2 {
                    return false;
                }
                match offset(data, 8) {
                    Some(cov) => collect_coverage_digest(cov, digest),
                    None => true,
                }
            }
        }
        1 | 2 => {
            // Mirror `matching::contextual`: missing header tables prevent any match.
            let (set_count_at, class_tables) = if format == 1 {
                (4, None)
            } else if chain {
                let (Some(b), Some(i), Some(l)) =
                    (offset(data, 4), offset(data, 6), offset(data, 8))
                else {
                    return true;
                };
                if ClassDefinition::read(b).is_err()
                    || ClassDefinition::read(i).is_err()
                    || ClassDefinition::read(l).is_err()
                {
                    return true;
                }
                (10, Some([b, i, l]))
            } else {
                let Some(i) = offset(data, 4) else {
                    return true;
                };
                if ClassDefinition::read(i).is_err() {
                    return true;
                }
                (6, Some([i, i, i]))
            };
            let Some(set_count) = u16_at(data, set_count_at).map(usize::from) else {
                return true;
            };
            let sets = set_count.min(data.len().saturating_sub(set_count_at + 2) / 2);
            let mut needed_classes: [Vec<u16>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            for row in 0..sets {
                let Some(rules) = offset(data, set_count_at + 2 + row * 2) else {
                    continue;
                };
                let Some(rule_count) = u16_at(rules, 0).map(usize::from) else {
                    continue;
                };
                let count = rule_count.min(rules.len().saturating_sub(2) / 2);
                *scanned_rules = scanned_rules.saturating_add(count);
                if *scanned_rules > MAX_LIGATURE_SCAN {
                    return false;
                }
                for item in 0..count {
                    let Some(rule_data) = offset(rules, 2 + item * 2) else {
                        continue;
                    };
                    let Some((ba, bc, ia, ic, aa, ac)) =
                        parse_segment_rule_bounds(rule_data, chain)
                    else {
                        continue;
                    };
                    if format == 1 {
                        let gid = if ac >= 1 {
                            u16_at(rule_data, aa)
                        } else if ic >= 1 {
                            u16_at(rule_data, ia)
                        } else if bc >= 1 {
                            u16_at(rule_data, ba)
                        } else {
                            return false;
                        };
                        let Some(gid) = gid else {
                            continue;
                        };
                        digest.add(gid);
                    } else {
                        let picked = if ac >= 1
                            && let Some(c) = u16_at(rule_data, aa)
                            && c != 0
                        {
                            Some((2usize, c))
                        } else if ic >= 1
                            && let Some(c) = u16_at(rule_data, ia)
                            && c != 0
                        {
                            Some((1usize, c))
                        } else if bc >= 1
                            && let Some(c) = u16_at(rule_data, ba)
                            && c != 0
                        {
                            Some((0usize, c))
                        } else {
                            None
                        };
                        let Some((which, class_id)) = picked else {
                            return false;
                        };
                        needed_classes[which].push(class_id);
                    }
                }
            }
            if let Some(tables) = class_tables {
                for (which, mut classes) in needed_classes.into_iter().enumerate() {
                    if classes.is_empty() {
                        continue;
                    }
                    classes.sort_unstable();
                    classes.dedup();
                    if !collect_class_def_digest(tables[which], &classes, digest) {
                        return false;
                    }
                }
            }
            true
        }
        _ => true,
    }
}

fn parse_segment_rule_bounds(
    data: &[u8],
    chain: bool,
) -> Option<(usize, usize, usize, usize, usize, usize)> {
    let (ba, bc, ia, ic, aa, ac, actions_at, sc) = if chain {
        let bc = usize::from(u16_at(data, 0)?);
        if bc > MAX_CONTEXT {
            return None;
        }
        let ba = 2usize;
        let cursor = ba.checked_add(bc * 2)?;
        let ic = usize::from(u16_at(data, cursor)?.checked_sub(1)?);
        if ic > MAX_CONTEXT {
            return None;
        }
        let ia = cursor + 2;
        let cursor = ia.checked_add(ic * 2)?;
        let ac = usize::from(u16_at(data, cursor)?);
        if ac > MAX_CONTEXT {
            return None;
        }
        let aa = cursor + 2;
        let cursor = aa.checked_add(ac * 2)?;
        let sc = usize::from(u16_at(data, cursor)?);
        if sc > MAX_CONTEXT {
            return None;
        }
        (ba, bc, ia, ic, aa, ac, cursor + 2, sc)
    } else {
        let ic = usize::from(u16_at(data, 0)?.checked_sub(1)?);
        let sc = usize::from(u16_at(data, 2)?);
        if ic > MAX_CONTEXT || sc > MAX_CONTEXT {
            return None;
        }
        let ia = 4usize;
        let actions_at = ia.checked_add(ic * 2)?;
        (0, 0, ia, ic, 0, 0, actions_at, sc)
    };
    let actions_end = actions_at.checked_add(sc * 4)?;
    data.get(actions_at..actions_end)?;
    Some((ba, bc, ia, ic, aa, ac))
}

fn collect_class_def_digest(cd: &[u8], sorted_classes: &[u16], digest: &mut GlyphDigest) -> bool {
    let Some(format) = u16_at(cd, 0) else {
        return false;
    };
    let contains = |c: u16| sorted_classes.binary_search(&c).is_ok();
    match format {
        1 => {
            let Some(first) = u16_at(cd, 2) else {
                return false;
            };
            let Some(count) = u16_at(cd, 4) else {
                return false;
            };
            let entries = usize::from(count).min(cd.len().saturating_sub(6) / 2);
            for i in 0..entries {
                if let Some(c) = u16_at(cd, 6 + i * 2)
                    && c != 0
                    && contains(c)
                    && let Ok(gid) = u16::try_from(usize::from(first) + i)
                {
                    digest.add(gid);
                }
            }
            true
        }
        2 => {
            let Some(count) = u16_at(cd, 2) else {
                return false;
            };
            let entries = usize::from(count).min(cd.len().saturating_sub(4) / 6);
            for i in 0..entries {
                let at = 4 + i * 6;
                if let (Some(start), Some(end), Some(c)) =
                    (u16_at(cd, at), u16_at(cd, at + 2), u16_at(cd, at + 4))
                    && start <= end
                    && c != 0
                    && contains(c)
                {
                    digest.add_range(start, end);
                }
            }
            true
        }
        _ => false,
    }
}

fn decode_gdef_classes(class_def: ClassDefinition<'_>, glyph_count: u32) -> Option<Box<[u8]>> {
    let count = usize::try_from(glyph_count).ok()?;
    if count == 0 || count > MAX_GDEF_GLYPHS {
        return None;
    }
    let mut table = vec![0_u8; count];
    for (gid, slot) in table.iter_mut().enumerate() {
        let class = class_def.class(GlyphId::new(gid as u32));
        *slot = class.min(4) as u8;
    }
    Some(table.into_boxed_slice())
}

fn compile_pair_lookup(lookup: Lookup<'_>, flags: u16) -> Option<CompiledPairLookup> {
    let count = lookup.subtable_count();
    if !(1..=4).contains(&count) {
        return None;
    }
    let mut subtables = Vec::with_capacity(count);
    let mut total_entries = 0usize;
    for sub in 0..count {
        let (op, data) = lookup.subtable(sub as u16)?;
        if op != 2 || u16_at(data, 4) != Some(4) || u16_at(data, 6) != Some(0) {
            return None;
        }
        subtables.push(compile_pair_subtable(data, &mut total_entries)?);
    }
    Some(CompiledPairLookup { flags, subtables })
}

fn compile_pair_subtable(data: &[u8], total_entries: &mut usize) -> Option<CompiledPairSubtable> {
    let format = u16_at(data, 0)?;
    let cov_bytes = offset(data, 2)?;
    let (min_gid, max_gid) = coverage_bounds(cov_bytes)?;
    let span = usize::from(max_gid).checked_sub(usize::from(min_gid))? + 1;
    if span > MAX_COMPILED_PAIR_SPAN {
        return None;
    }
    match format {
        1 => {
            let set_count = usize::from(u16_at(data, 8)?);
            let mut cov = vec![u16::MAX; span];
            fill_coverage_indices(cov_bytes, min_gid, set_count, &mut cov)?;
            let mut set_offsets = Vec::with_capacity(set_count + 1);
            let mut pairs = Vec::new();
            for row in 0..set_count {
                set_offsets.push(u32::try_from(pairs.len()).ok()?);
                if let Some(set) = offset(data, 10 + row * 2)
                    && let Some(len) = u16_at(set, 0)
                {
                    let width = 4usize;
                    let len = usize::from(len).min(set.len().saturating_sub(2) / width);
                    *total_entries = total_entries.saturating_add(len);
                    if *total_entries > MAX_COMPILED_PAIR_ENTRIES {
                        return None;
                    }
                    for i in 0..len {
                        let at = 2 + i * width;
                        let second = u16_at(set, at)?;
                        let adj = i16_at(set, at + 2)?;
                        pairs.push((second, adj));
                    }
                }
            }
            set_offsets.push(u32::try_from(pairs.len()).ok()?);
            Some(CompiledPairSubtable::Format1 {
                min_gid,
                cov: cov.into_boxed_slice(),
                set_offsets: set_offsets.into_boxed_slice(),
                pairs: pairs.into_boxed_slice(),
            })
        }
        2 => {
            let c1_bytes = offset(data, 8)?;
            let c2_bytes = offset(data, 10)?;
            let c1_def = ClassDefinition::read(c1_bytes).ok()?;
            let c1_count = usize::from(u16_at(data, 12)?);
            let c2_count = usize::from(u16_at(data, 14)?);
            let matrix_len = c1_count.checked_mul(c2_count)?;
            *total_entries = total_entries.saturating_add(matrix_len);
            if *total_entries > MAX_COMPILED_PAIR_ENTRIES {
                return None;
            }
            if data.len() < 16usize.checked_add(matrix_len.checked_mul(2)?)? {
                return None;
            }
            let mut values = Vec::with_capacity(matrix_len);
            for i in 0..matrix_len {
                values.push(i16_at(data, 16 + i * 2)?);
            }
            let c2_max_gid = class_def_max_gid(c2_bytes)?;
            let c2_len = c2_max_gid.map_or(0, |m| usize::from(m) + 1);
            if c2_len > MAX_COMPILED_PAIR_SPAN {
                return None;
            }
            let c2_def = ClassDefinition::read(c2_bytes).ok()?;
            let mut cov_tmp = vec![u16::MAX; span];
            fill_coverage_indices(cov_bytes, min_gid, usize::from(u16::MAX), &mut cov_tmp)?;
            if c1_count < usize::from(u8::MAX) && c2_count < usize::from(u8::MAX) {
                let mut class1 = vec![u8::MAX; span];
                for (i, &cov_idx) in cov_tmp.iter().enumerate() {
                    if cov_idx != u16::MAX {
                        let gid = min_gid + i as u16;
                        let cls = usize::from(c1_def.class(GlyphId::new(u32::from(gid))));
                        if cls < c1_count {
                            class1[i] = cls as u8;
                        }
                    }
                }
                let mut class2 = vec![0_u8; c2_len];
                for (gid, slot) in class2.iter_mut().enumerate() {
                    let cls = usize::from(c2_def.class(GlyphId::new(gid as u32)));
                    *slot = if cls < c2_count { cls as u8 } else { u8::MAX };
                }
                // If class2_count == 0, even unassigned glyphs (class 0) cannot match.
                if c2_count == 0 {
                    class1.fill(u8::MAX);
                }
                Some(CompiledPairSubtable::Format2U8 {
                    min_gid,
                    class1: class1.into_boxed_slice(),
                    class2: class2.into_boxed_slice(),
                    class2_count: c2_count as u16,
                    values: values.into_boxed_slice(),
                })
            } else {
                let mut class1 = vec![u16::MAX; span];
                for (i, &cov_idx) in cov_tmp.iter().enumerate() {
                    if cov_idx != u16::MAX {
                        let gid = min_gid + i as u16;
                        let cls = usize::from(c1_def.class(GlyphId::new(u32::from(gid))));
                        if cls < c1_count && cls < usize::from(u16::MAX) {
                            class1[i] = cls as u16;
                        }
                    }
                }
                let mut class2 = vec![0_u16; c2_len];
                for (gid, slot) in class2.iter_mut().enumerate() {
                    let cls = usize::from(c2_def.class(GlyphId::new(gid as u32)));
                    *slot = if cls < c2_count && cls < usize::from(u16::MAX) {
                        cls as u16
                    } else {
                        u16::MAX
                    };
                }
                if c2_count == 0 {
                    class1.fill(u16::MAX);
                }
                Some(CompiledPairSubtable::Format2U16 {
                    min_gid,
                    class1: class1.into_boxed_slice(),
                    class2: class2.into_boxed_slice(),
                    class2_count: c2_count as u16,
                    values: values.into_boxed_slice(),
                })
            }
        }
        _ => None,
    }
}

fn coverage_bounds(cov: &[u8]) -> Option<(u16, u16)> {
    let format = u16_at(cov, 0)?;
    let count = usize::from(u16_at(cov, 2)?);
    if count == 0 {
        return None;
    }
    match format {
        1 => {
            let entries = count.min(cov.len().saturating_sub(4) / 2);
            if entries == 0 {
                return None;
            }
            let mut min = u16::MAX;
            let mut max = 0u16;
            for i in 0..entries {
                let g = u16_at(cov, 4 + i * 2)?;
                min = min.min(g);
                max = max.max(g);
            }
            Some((min, max))
        }
        2 => {
            let entries = count.min(cov.len().saturating_sub(4) / 6);
            if entries == 0 {
                return None;
            }
            let mut min = u16::MAX;
            let mut max = 0u16;
            for i in 0..entries {
                let start = u16_at(cov, 4 + i * 6)?;
                let end = u16_at(cov, 6 + i * 6)?;
                if start > end {
                    return None;
                }
                min = min.min(start);
                max = max.max(end);
            }
            Some((min, max))
        }
        _ => None,
    }
}

fn fill_coverage_indices(cov: &[u8], min_gid: u16, limit: usize, out: &mut [u16]) -> Option<()> {
    let format = u16_at(cov, 0)?;
    let count = usize::from(u16_at(cov, 2)?);
    match format {
        1 => {
            let entries = count.min(cov.len().saturating_sub(4) / 2);
            let mut prev: Option<u16> = None;
            for i in 0..entries {
                let g = u16_at(cov, 4 + i * 2)?;
                // Bail out on unsorted coverage so binary-search parity stays exact.
                if prev.is_some_and(|p| g <= p) {
                    return None;
                }
                prev = Some(g);
                if i < limit && i < usize::from(u16::MAX) {
                    out[usize::from(g - min_gid)] = i as u16;
                }
            }
            Some(())
        }
        2 => {
            let entries = count.min(cov.len().saturating_sub(4) / 6);
            let mut prev_end: Option<u16> = None;
            for i in 0..entries {
                let start = u16_at(cov, 4 + i * 6)?;
                let end = u16_at(cov, 6 + i * 6)?;
                let base_idx = u16_at(cov, 8 + i * 6)?;
                if start > end || prev_end.is_some_and(|p| start <= p) {
                    return None;
                }
                prev_end = Some(end);
                for g in start..=end {
                    let idx = base_idx.checked_add(g - start)?;
                    if usize::from(idx) < limit && idx < u16::MAX {
                        out[usize::from(g - min_gid)] = idx;
                    }
                }
            }
            Some(())
        }
        _ => None,
    }
}

fn class_def_max_gid(cd: &[u8]) -> Option<Option<u16>> {
    let format = u16_at(cd, 0)?;
    match format {
        1 => {
            let first = u16_at(cd, 2)?;
            let count = usize::from(u16_at(cd, 4)?).min(cd.len().saturating_sub(6) / 2);
            if count == 0 {
                return Some(None);
            }
            let max = usize::from(first).checked_add(count - 1)?;
            Some(u16::try_from(max).ok())
        }
        2 => {
            let count = usize::from(u16_at(cd, 2)?).min(cd.len().saturating_sub(4) / 6);
            if count == 0 {
                return Some(None);
            }
            let mut max = 0u16;
            for i in 0..count {
                let start = u16_at(cd, 4 + i * 6)?;
                let end = u16_at(cd, 6 + i * 6)?;
                if start > end {
                    return None;
                }
                max = max.max(end);
            }
            Some(Some(max))
        }
        _ => None,
    }
}
