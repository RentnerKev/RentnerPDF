//! Greedy (first-fit) line breaking on the paragraph model.
//!
//! Lines break at UAX #14 opportunities and after forced breaks. Hanging
//! white space at a line end does not count for its width. A word wider than
//! the line overflows it (CSS `overflow-wrap: normal`). Hyphenation and an
//! optimal (Knuth–Plass) breaker come later on the same model.

use std::ops::Range;

use super::model::{Cluster, ShapedParagraph};

/// Widths may exceed the line width by this much (in points) and still fit,
/// so a line measured from the same advances never wraps through rounding.
const TOLERANCE: f32 = 1e-3;

/// Prefix sums over the clusters of a paragraph.
pub(crate) struct Measure {
    /// `advance[i]`: width of clusters `0..i`.
    advance: Vec<f32>,
    /// `visible[i]`: end of `0..i` without its trailing hanging clusters.
    visible: Vec<usize>,
}

impl Measure {
    pub(crate) fn new(clusters: &[Cluster]) -> Self {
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
        Self { advance, visible }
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
        self.advance[self.visible_end(start, end)] - self.advance[start]
    }
}

/// Breaks the paragraph into lines of at most `max_width` points; returns the
/// cluster range of every line in order. A forced break at the very end does
/// not open another, empty line.
pub(crate) fn break_lines(paragraph: &ShapedParagraph, max_width: f32) -> Vec<Range<usize>> {
    let clusters = &paragraph.clusters;
    let measure = Measure::new(clusters);
    let count = clusters.len();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut last_fit: Option<usize> = None;
    for end in 1..=count {
        let forced = clusters[end - 1].hard_break || end == count;
        let soft = end < count && clusters[end].break_before;
        if !(forced || soft) {
            continue;
        }
        let mut width = measure.width(start, end);
        if width > max_width + TOLERANCE
            && let Some(fit) = last_fit.take()
        {
            lines.push(start..fit);
            start = fit;
            width = measure.width(start, end);
        }
        if forced || width > max_width + TOLERANCE {
            // An overlong word overflows its own line.
            lines.push(start..end);
            start = end;
            last_fit = None;
        } else {
            last_fit = Some(end);
        }
    }
    lines
}
