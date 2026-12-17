//! Cutting text with an ellipsis: CSS `text-overflow: ellipsis` and
//! `line-clamp`.
//!
//! Text is cut in reading order, so the lines keep the start of the text.
//! The ellipsis then takes the end of the line: the right edge, or the left
//! one in a right-to-left paragraph. CSS cuts at the edge instead, which can
//! hide the first words of a right-to-left phrase in left-to-right text.
//!
//! A cut never splits a grapheme cluster or a ligature. White space before
//! the ellipsis goes, and so does the hyphen of a line that ended within a
//! word. The first cluster of a line always stays, even without room for
//! the ellipsis.

use std::ops::Range;

use super::breaking::{LineBreak, Measure, TOLERANCE};
use super::model::{Cluster, Run, ShapedParagraph};

/// Which lines of a text end with an ellipsis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Truncation {
    /// Lines wider than the box.
    pub(crate) overflowing: bool,
    /// The lines to keep. The last one ends with an ellipsis if more text
    /// follows.
    pub(crate) max_lines: Option<u16>,
}

impl Truncation {
    pub(crate) fn is_active(self) -> bool {
        self != Self::default()
    }
}

/// The ellipsis of a paragraph style, shaped once, and when it applies.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ellipsis {
    rules: Truncation,
    shape: ShapedParagraph,
    width: f32,
}

impl Ellipsis {
    pub(super) fn new(rules: Truncation, shape: ShapedParagraph) -> Self {
        Self {
            rules,
            width: shape.clusters.iter().map(Cluster::advance).sum(),
            shape,
        }
    }

    pub(crate) fn width(&self) -> f32 {
        self.width
    }

    pub(super) fn runs(&self) -> &[Run] {
        &self.shape.runs
    }

    /// Whether a line can be narrower than its text.
    pub(crate) fn shortens_lines(&self) -> bool {
        self.rules.overflowing
    }

    pub(super) fn max_lines(&self) -> Option<usize> {
        self.rules.max_lines.map(usize::from)
    }

    /// Whether the forced breaks of `text` alone make too many lines.
    pub(super) fn drops_lines(&self, text: &ShapedParagraph) -> bool {
        self.max_lines().is_some_and(|max_lines| {
            let before_last = text.clusters.len().saturating_sub(1);
            text.clusters[..before_last]
                .iter()
                .filter(|cluster| cluster.is_hard_break())
                .nth(max_lines - 1)
                .is_some()
        })
    }

    /// Where the clusters of each line end before an ellipsis; `None` for a
    /// line without one. `lines` are the lines that stay.
    pub(super) fn cuts<'a>(
        &'a self,
        measure: &'a Measure<'_>,
        lines: &'a [LineBreak],
        max_width: f32,
    ) -> impl Iterator<Item = Option<usize>> + 'a {
        lines.iter().enumerate().map(move |(index, line)| {
            let is_last = index + 1 == lines.len();
            let continues =
                self.rules.max_lines.is_some() && is_last && line.end() < measure.clusters.len();
            let overflows =
                self.rules.overflowing && measure.broken_line_width(line) > max_width + TOLERANCE;
            (continues || overflows).then(|| self.cut(measure, line, max_width))
        })
    }

    fn cut(&self, measure: &Measure<'_>, line: &LineBreak, max_width: f32) -> usize {
        let start = line.start();
        let visible_end = measure.visible_end(start, line.end());
        let is_boundary = |end: usize| {
            measure
                .clusters
                .get(end)
                .is_none_or(|next| !next.is_within_grapheme())
        };
        let mut first = visible_end;
        for end in (start + 1..=visible_end)
            .rev()
            .filter(|&end| is_boundary(end))
        {
            if measure.width(start, end) + self.width <= max_width + TOLERANCE {
                return measure.visible_end(start, end);
            }
            first = end;
        }
        first
    }

    /// Adds the ellipsis to `paragraph` for a line of the given direction
    /// and returns its clusters.
    pub(super) fn append_to(&self, paragraph: &mut ShapedParagraph, rtl: bool) -> Range<usize> {
        let text = paragraph.text.len();
        let glyphs = paragraph.glyphs.len();
        let runs = paragraph.runs.len();
        let start = paragraph.clusters.len();
        paragraph.text.push_str(&self.shape.text);
        paragraph.glyphs.extend_from_slice(&self.shape.glyphs);
        for run in &self.shape.runs {
            paragraph.runs.push(run.as_ellipsis(start, rtl));
        }
        let moved = |range: Range<usize>, by: usize| range.start + by..range.end + by;
        paragraph
            .clusters
            .extend(self.shape.clusters.iter().map(|cluster| {
                cluster.relocate(
                    moved(cluster.text(), text),
                    moved(cluster.glyphs(), glyphs),
                    cluster.run() + runs,
                )
            }));
        for &character in &self.shape.missing {
            if let Err(index) = paragraph.missing.binary_search(&character) {
                paragraph.missing.insert(index, character);
            }
        }
        start..paragraph.clusters.len()
    }
}
