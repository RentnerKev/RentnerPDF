//! Justification (CSS `text-align: justify` with `text-justify: auto`).
//!
//! A justified line stretches its word separators equally until the line
//! fills the line width; letters are never spaced apart, so a line without
//! separators stays start-aligned. Each separator keeps its own font's width
//! plus the same extra space, so runs of different fonts and sizes stretch
//! alike. Inter-character justification for scripts without word
//! separators (CJK, Thai) comes later.

use std::ops::Range;

use super::breaking::Measure;
use super::model::ShapedParagraph;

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
pub(crate) fn separators(paragraph: &ShapedParagraph, range: Range<usize>) -> usize {
    paragraph.clusters[range]
        .iter()
        .filter(|cluster| is_word_separator(&paragraph.text[cluster.text.clone()]))
        .count()
}

/// The extra space per word separator that makes the line `line` exactly
/// `box_width` wide, or `0.0` when it has no separator or does not fit.
/// Separators hanging at the line end do not count.
pub(crate) fn word_spacing(
    paragraph: &ShapedParagraph,
    measure: &Measure<'_>,
    line: &Range<usize>,
    box_width: f32,
) -> f32 {
    let free = box_width - measure.line_width(line.start, line.end);
    if free <= 0.0 {
        return 0.0;
    }
    let visible_end = measure.visible_end(line.start, line.end);
    match separators(paragraph, line.start..visible_end) {
        0 => 0.0,
        count => free / count as f32,
    }
}
