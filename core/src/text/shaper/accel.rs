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

mod digest;
mod pairs;

use std::ops::Range;
use std::sync::{Arc, OnceLock};

pub(super) use digest::GlyphDigest;
use digest::{
    CoverageResult, collect_context_second_digest, collect_coverage_digest,
    collect_ligature_second_digest, first_input_coverage,
};
pub(super) use pairs::CompiledPairLookup;
use pairs::compile_pair_lookup;

use super::broken_definitions;
use crate::fonts::sfnt::layout::{ClassDefinition, GlyphDefinitions, Layout, Lookup};
use crate::fonts::sfnt::{FontRef, GlyphId, Location, Tag};

/// Upper bounds for precompiled per-face lookup tables so pathological or
/// huge CJK fonts keep bounded memory and fall back to on-demand reads.
const MAX_GDEF_GLYPHS: usize = 65_536;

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
