//! Line-granular paragraph fragmentation (D-03 region protocol).
//!
//! The continuation state of a paragraph is just the index of its next line,
//! because lines are our own objects in both variants.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// All remaining lines fit; they end at `end`.
    Full { end: usize },
    /// Lines up to `end` fit; continue at `end` in the next region.
    Partial { end: usize },
    /// Nothing may be placed here; move to the next region.
    Wrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FragmentRules {
    /// Minimum lines left at the bottom of a region before a break.
    pub orphans: usize,
    /// Minimum lines carried to the top of the next region.
    pub widows: usize,
}

impl Default for FragmentRules {
    fn default() -> Self {
        Self {
            orphans: 2,
            widows: 2,
        }
    }
}

/// Places lines `from..` into a region of height `available`.
pub fn place(heights: &[f32], from: usize, available: f32, rules: FragmentRules) -> Placement {
    let remaining = heights.len() - from;
    let mut used = 0.0;
    let mut fitting = 0;
    for &height in &heights[from..] {
        if used + height > available {
            break;
        }
        used += height;
        fitting += 1;
    }
    if fitting == remaining {
        return Placement::Full { end: heights.len() };
    }
    if remaining - fitting < rules.widows {
        fitting = remaining.saturating_sub(rules.widows);
    }
    if fitting == 0 || fitting < rules.orphans {
        return Placement::Wrap;
    }
    Placement::Partial {
        end: from + fitting,
    }
}

/// Splits a paragraph over pages. `first_available` is the space left on the
/// current page; later pages offer `page_height`. Guarantees progress: an
/// empty page always takes at least one line.
pub fn paginate(
    heights: &[f32],
    first_available: f32,
    page_height: f32,
    rules: FragmentRules,
) -> Vec<Range<usize>> {
    let mut fragments = Vec::new();
    let mut from = 0;
    let mut available = first_available;
    let mut page_is_empty = first_available >= page_height;
    while from < heights.len() {
        match place(heights, from, available, rules) {
            Placement::Full { end } => {
                fragments.push(from..end);
                from = end;
            }
            Placement::Partial { end } => {
                fragments.push(from..end);
                from = end;
                available = page_height;
                page_is_empty = true;
            }
            Placement::Wrap if page_is_empty => {
                // Rules cannot be met on an empty page: take what fits (at least one line).
                let relaxed = FragmentRules {
                    orphans: 1,
                    widows: 1,
                };
                let end = match place(heights, from, available, relaxed) {
                    Placement::Full { end } | Placement::Partial { end } => end,
                    Placement::Wrap => from + 1,
                };
                fragments.push(from..end);
                from = end;
                available = page_height;
            }
            Placement::Wrap => {
                fragments.push(from..from);
                available = page_height;
                page_is_empty = true;
            }
        }
    }
    fragments
}
