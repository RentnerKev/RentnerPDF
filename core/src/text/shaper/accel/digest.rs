//! Digests of the glyphs a lookup can apply to, so that most texts skip it.

use crate::fonts::sfnt::layout::ClassDefinition;
use crate::text::shaper::{MAX_CONTEXT, offset, u16_at};

const MAX_LIGATURE_SCAN: usize = 16_384;

/// Compact glyph-set summary: exact `[min, max]` bounds plus two 64-bit bloom
/// filters keyed by `gid & 63` and `(gid >> 4) & 63`.
#[derive(Clone, Copy)]
pub(in crate::text::shaper) struct GlyphDigest {
    min: u16,
    max: u16,
    mask0: u64,
    mask1: u64,
}

impl GlyphDigest {
    pub(in crate::text::shaper) const EMPTY: Self = Self {
        min: u16::MAX,
        max: 0,
        mask0: 0,
        mask1: 0,
    };

    pub(in crate::text::shaper) const ALL: Self = Self {
        min: 0,
        max: u16::MAX,
        mask0: u64::MAX,
        mask1: u64::MAX,
    };

    #[inline(always)]
    pub(in crate::text::shaper) fn add(&mut self, gid: u16) {
        if gid < self.min {
            self.min = gid;
        }
        if gid > self.max {
            self.max = gid;
        }
        self.mask0 |= 1_u64 << (gid & 63);
        self.mask1 |= 1_u64 << ((gid >> 4) & 63);
    }

    pub(in crate::text::shaper) fn add_range(&mut self, start: u16, end: u16) {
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
    pub(in crate::text::shaper) fn intersects(self, other: Self) -> bool {
        self.min <= other.max
            && other.min <= self.max
            && (self.mask0 & other.mask0) != 0
            && (self.mask1 & other.mask1) != 0
    }

    #[inline(always)]
    pub(in crate::text::shaper) fn may_contain(self, gid: u16) -> bool {
        gid >= self.min
            && gid <= self.max
            && (self.mask0 & (1_u64 << (gid & 63))) != 0
            && (self.mask1 & (1_u64 << ((gid >> 4) & 63))) != 0
    }
}

pub(super) enum CoverageResult<'a> {
    Table(&'a [u8]),
    Empty,
    Unknown,
}

pub(super) fn first_input_coverage(op: u16, data: &[u8], gsub: bool) -> CoverageResult<'_> {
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

pub(super) fn collect_coverage_digest(cov: &[u8], digest: &mut GlyphDigest) -> bool {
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

pub(super) fn collect_ligature_second_digest(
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
pub(super) fn collect_context_second_digest(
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
