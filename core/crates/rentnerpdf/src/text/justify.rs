//! Justification (CSS `text-align: justify` with `text-justify: auto`).
//!
//! A justified line stretches its word separators equally. On lines without
//! word separators, eligible gaps between Han, kana or Thai clusters can stretch.
//! Lines without either opportunity stay start-aligned.

use std::ops::Range;

use super::breaking::{LineBreak, Measure};
use super::model::{Cluster, ShapedParagraph};

/// Whether a cluster's text is a word separator (CSS Text 3, §7.1): the
/// space, the no-break space and the separators of Ethiopic, Aegean,
/// Ugaritic and Phoenician. Fixed-width spaces (U+2000–U+200A) do not
/// stretch.
pub(crate) fn is_word_separator(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            matches!(
                c,
                ' ' | '\u{A0}' | '\u{1361}' | '\u{10100}' | '\u{10101}' | '\u{1039F}' | '\u{1091F}'
            )
        })
}

/// The number of word separators among the clusters `range`.
fn separators(paragraph: &ShapedParagraph, range: Range<usize>) -> usize {
    paragraph.clusters[range]
        .iter()
        .filter(|cluster| is_word_separator(&paragraph.text[cluster.text()]))
        .count()
}

/// Counts gaps owned by the preceding cluster, up to the visible line end.
fn gaps(clusters: &[Cluster], owners: Range<usize>, visible_end: usize) -> usize {
    let start = (owners.start + 1).min(visible_end);
    let end = (owners.end + 1).min(visible_end);
    clusters[start..end]
        .iter()
        .filter(|cluster| cluster.gap_before())
        .count()
}

/// The extra space at each opportunity of the chosen kind, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Spacing {
    pub(super) word: f32,
    gap: f32,
}

impl Spacing {
    pub(super) fn for_line(
        paragraph: &ShapedParagraph,
        measure: &Measure<'_>,
        line: &LineBreak,
        box_width: f32,
    ) -> Self {
        let free = box_width - measure.broken_line_width(line);
        if free <= 0.0 {
            return Self::default();
        }
        let start = line.clusters.start;
        let visible_end = measure.visible_end(start, line.clusters.end);
        let separators = separators(paragraph, start..visible_end);
        if separators > 0 {
            return Self {
                word: free / separators as f32,
                gap: 0.0,
            };
        }
        let gap_count = gaps(&paragraph.clusters, start..visible_end, visible_end);
        if gap_count > 0 {
            return Self {
                word: 0.0,
                gap: free / gap_count as f32,
            };
        }
        Self::default()
    }

    pub(super) fn extra_for_range(
        self,
        paragraph: &ShapedParagraph,
        clusters: Range<usize>,
        visible_end: usize,
    ) -> f32 {
        if self.word > 0.0 {
            self.word * separators(paragraph, clusters) as f32
        } else if self.gap > 0.0 {
            self.gap * gaps(&paragraph.clusters, clusters, visible_end) as f32
        } else {
            0.0
        }
    }

    pub(super) fn extra_after(
        self,
        paragraph: &ShapedParagraph,
        index: usize,
        visible_end: usize,
    ) -> f32 {
        if self.word > 0.0 && is_word_separator(&paragraph.text[paragraph.clusters[index].text()]) {
            self.word
        } else if self.gap > 0.0
            && index + 1 < visible_end
            && paragraph.clusters[index + 1].gap_before()
        {
            self.gap
        } else {
            0.0
        }
    }
}
