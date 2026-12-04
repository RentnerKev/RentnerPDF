//! Greedy (first-fit) and balanced line breaking on the paragraph model; the
//! total-fit breaker lives in `optimal`.
//!
//! Lines break at UAX #14 opportunities, at hyphenation points (with the
//! hyphen's width added to the line) and after forced breaks. Hanging white
//! space at a line end does not count for its width. A word wider than the
//! line overflows it (CSS `overflow-wrap: normal`).

use std::ops::Range;

use super::discretionary::Discretionary;
use super::model::{Cluster, ShapedParagraph};

/// Widths may exceed the line width by this much (in points) and still fit,
/// so a line measured from the same advances never wraps through rounding.
pub(crate) const TOLERANCE: f32 = 1e-3;

/// Balanced breaking narrows the width until it is within this many points
/// of the narrowest width that keeps the line count.
const BALANCE_PRECISION: f32 = 0.01;

/// Bisection steps of balanced breaking at most. Beyond 131,072 pt the gap
/// between neighbouring `f32` values exceeds [`BALANCE_PRECISION`], so the
/// bisection must also stop on its own (Phase 7 review: it looped forever
/// on very wide lines); 64 halvings exhaust any `f32` range.
const MAX_BALANCE_STEPS: u32 = 64;

/// Prefix sums over the clusters of a paragraph.
pub(crate) struct Measure<'a> {
    pub(super) clusters: &'a [Cluster],
    pub(super) discretionary: Option<&'a Discretionary>,
    /// `advance[i]`: width of clusters `0..i`.
    advance: Vec<f32>,
    /// `visible[i]`: end of `0..i` without its trailing hanging clusters.
    visible: Vec<usize>,
    /// `hyphen[i]`: width of the hyphen a line ending before cluster `i`
    /// draws, if it draws one; empty without hyphenation points.
    hyphen: Vec<Option<f32>>,
}

impl<'a> Measure<'a> {
    pub(crate) fn new(paragraph: &'a ShapedParagraph) -> Self {
        Self::with_discretionary(paragraph, None)
    }

    pub(super) fn with_discretionary(
        paragraph: &'a ShapedParagraph,
        discretionary: Option<&'a Discretionary>,
    ) -> Self {
        let clusters = discretionary.map_or(paragraph.clusters.as_slice(), |words| &words.clusters);
        let mut advance = Vec::with_capacity(clusters.len() + 1);
        let mut visible = Vec::with_capacity(clusters.len() + 1);
        advance.push(0.0);
        visible.push(0);
        let (mut sum, mut end) = (0.0, 0);
        for (index, cluster) in clusters.iter().enumerate() {
            sum += cluster.advance;
            if !cluster.hanging {
                end = index + 1;
            }
            advance.push(sum);
            visible.push(end);
        }
        let hyphen = if paragraph.hyphens.is_empty() {
            Vec::new()
        } else {
            (0..clusters.len())
                .map(|index| {
                    if index == 0 || !clusters[index].break_before || !clusters[index].hyphen {
                        return None;
                    }
                    let run = clusters[index - 1].run;
                    let glyph = paragraph.hyphens.get(run).copied().flatten()?;
                    Some(glyph.advance * paragraph.runs[run].size)
                })
                .collect()
        };
        Self {
            clusters,
            discretionary,
            advance,
            visible,
            hyphen,
        }
    }

    /// End of the visible part of `start..end` (trailing hanging clusters removed).
    pub(crate) fn visible_end(&self, start: usize, end: usize) -> usize {
        self.visible[end].max(start)
    }

    /// Sum of the advances of `start..end`.
    pub(crate) fn advance(&self, start: usize, end: usize) -> f32 {
        self.advance[end] - self.advance[start]
    }

    /// Width of `start..end` without trailing hanging clusters.
    pub(crate) fn width(&self, start: usize, end: usize) -> f32 {
        let visible_end = self.visible_end(start, end);
        let width = self.advance(start, visible_end);
        if visible_end > start {
            // A line starting at a discretionary point uses its suffix's
            // shaped advance. The correction stays fixed at all later
            // endpoints, so content widths still grow monotonically.
            width
                + self
                    .discretionary
                    .and_then(|words| words.start_adjustments.get(start))
                    .copied()
                    .unwrap_or(0.0)
        } else {
            width
        }
    }

    /// Width of the hyphen a line ending before cluster `end` draws.
    pub(crate) fn hyphen(&self, end: usize) -> f32 {
        self.hyphen.get(end).copied().flatten().unwrap_or(0.0)
    }

    /// Whether a line ending before cluster `end` draws a hyphen.
    pub(crate) fn is_hyphenated(&self, end: usize) -> bool {
        self.hyphen.get(end).is_some_and(Option::is_some)
    }

    /// Width of the line `start..end`: its visible clusters and the hyphen
    /// it ends with, if any.
    pub(crate) fn line_width(&self, start: usize, end: usize) -> f32 {
        self.width(start, end) + self.hyphen(end)
    }
}

/// Breaks the paragraph into lines of at most `max_width` points; returns the
/// cluster range of every line in order. A forced break at the very end does
/// not open another, empty line.
///
/// Every line ends at the last opportunity whose line fits. Once the
/// content alone (without a hyphen) is wider than the line, no later
/// opportunity fits either; a hyphenation point whose hyphen does not fit
/// is skipped, as a later opportunity may still fit. When nothing fits, the
/// line overflows to its first opportunity: an overlong word, or a syllable
/// whose hyphen sticks out.
pub(crate) fn break_lines(measure: &Measure<'_>, max_width: f32) -> Vec<Range<usize>> {
    let clusters = measure.clusters;
    let count = clusters.len();
    let limit = max_width + TOLERANCE;
    let mut lines = Vec::new();
    let mut start = 0;
    while start < count {
        let mut last_fit = None;
        let mut first = None;
        let mut end = start + 1;
        let line_end = loop {
            let forced = clusters[end - 1].hard_break || end == count;
            let soft = end < count && clusters[end].break_before;
            if forced || soft {
                if measure.width(start, end) > limit {
                    break last_fit.or(first).unwrap_or(end);
                }
                if forced {
                    break end;
                }
                first.get_or_insert(end);
                if measure.line_width(start, end) <= limit {
                    last_fit = Some(end);
                }
            }
            end += 1;
        };
        lines.push(start..line_end);
        start = line_end;
    }
    lines
}

/// Balanced breaking (CSS `text-wrap-style: balance`): the greedy lines at
/// the narrowest width that does not need more lines than greedy breaking
/// at `max_width`, found by bisection.
pub(crate) fn break_balanced(measure: &Measure<'_>, max_width: f32) -> Vec<Range<usize>> {
    let greedy = break_lines(measure, max_width);
    if greedy.len() < 2 || !max_width.is_finite() {
        return greedy;
    }
    let count = greedy.len();
    let widest = |lines: &[Range<usize>]| {
        lines
            .iter()
            .map(|line| measure.line_width(line.start, line.end))
            .fold(0.0, f32::max)
    };
    // `high` always keeps the line count; `low` never does (or is the
    // narrowest unbreakable width, which every width keeps).
    let mut best = greedy;
    let mut high = widest(&best).min(max_width);
    let mut low = 0.0_f32;
    let mut steps = 0;
    while high - low > BALANCE_PRECISION && steps < MAX_BALANCE_STEPS {
        steps += 1;
        let middle = (low + high) / 2.0;
        if middle <= low || middle >= high {
            // `low` and `high` are neighbouring floats.
            break;
        }
        let lines = break_lines(measure, middle);
        if lines.len() <= count {
            high = widest(&lines).min(middle);
            best = lines;
        } else {
            low = middle;
        }
    }
    best
}
