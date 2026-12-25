//! Pair adjustments (kerning), compiled into tables that are indexed by glyph.

use crate::fonts::sfnt::GlyphId;
use crate::fonts::sfnt::layout::{ClassDefinition, Lookup};
use crate::text::shaper::{Glyph, Position, i16_at, offset, u16_at};

const MAX_COMPILED_PAIR_SPAN: usize = 16_384;
const MAX_COMPILED_PAIR_ENTRIES: usize = 32_768;

/// Precompiled horizontal PairPos lookup (`valueFormat1 == 4`, `valueFormat2 == 0`).
pub(in crate::text::shaper) struct CompiledPairLookup {
    pub(in crate::text::shaper) flags: u16,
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
    pub(in crate::text::shaper) fn subtable_count(&self) -> usize {
        self.subtables.len()
    }

    /// Evaluates the first matching subtable for `(g1, g2)`, returning the
    /// `x_advance` adjustment (including `Some(0)` when a subtable matches
    /// with a zero adjustment so later subtables are not consulted).
    #[inline(always)]
    pub(in crate::text::shaper) fn kern(&self, g1: u16, g2: u16) -> Option<i16> {
        for sub in &self.subtables {
            if let Some(adj) = sub.lookup(g1, g2) {
                return Some(adj);
            }
        }
        None
    }

    /// Applies horizontal kerning across an entire contiguous run when no
    /// glyphs can be skipped by the lookup filter.
    pub(in crate::text::shaper) fn apply_slice(&self, items: &[Glyph], pos: &mut [Position]) {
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
    pub(super) fn lookup(&self, g1: u16, g2: u16) -> Option<i16> {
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

pub(super) fn compile_pair_lookup(lookup: Lookup<'_>, flags: u16) -> Option<CompiledPairLookup> {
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
