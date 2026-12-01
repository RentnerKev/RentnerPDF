//! Turns laid-out lines into display-list glyph runs for the PDF writer.

use std::ops::Range;

use super::justify::is_word_separator;
use super::model::{Cluster, Line, ShapedText};
use crate::display::{Fill, GlyphRun};

/// The text of an inserted hyphen: PDF represents a hyphen added at a line
/// break as U+00AD SOFT HYPHEN, so text extraction can join the word.
const SOFT_HYPHEN: &str = "\u{AD}";

/// A positioned glyph; lengths are per em, so they scale with the font size.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShapedGlyph {
    pub(crate) id: u32,
    /// Byte range of the glyph's cluster in the run's text.
    pub(crate) text: Range<usize>,
    pub(crate) advance: f32,
    pub(crate) x_offset: f32,
    pub(crate) y_offset: f32,
}

impl ShapedText {
    /// One glyph run per visible fragment of `line` (a line of this text), in
    /// visual order, with the paragraph's left edge at `x`, the line's
    /// baseline at `baseline` and the text color `fill`.
    /// Every run carries the text of its clusters, so right-to-left runs keep
    /// a logical text mapping while their glyphs are in paint order. Word
    /// separators of a justified line carry the extra space; a hyphenated
    /// line ends with the hyphen glyph, which replaces a soft hyphen's
    /// invisible glyph or maps to an appended U+00AD.
    pub(crate) fn glyph_runs(
        &self,
        line: &Line,
        x: f32,
        baseline: f32,
        fill: Fill,
    ) -> Vec<GlyphRun> {
        let shaped = &self.paragraph;
        let mut runs = Vec::with_capacity(line.fragments.len());
        for fragment in &line.fragments {
            let (Some(run), Some(first), Some(last)) = (
                shaped.runs.get(fragment.run),
                shaped.clusters.get(fragment.clusters.start),
                fragment
                    .clusters
                    .end
                    .checked_sub(1)
                    .and_then(|last| shaped.clusters.get(last)),
            ) else {
                continue;
            };
            let mut text = shaped.text[first.text.start..last.text.end].to_owned();
            let hyphen = (line.hyphenated && fragment.clusters.end == line.clusters.end)
                .then(|| shaped.hyphen_after(fragment.clusters.end - 1))
                .flatten();
            let spacing = line.word_spacing / run.size;
            let clusters = &shaped.clusters[fragment.clusters.clone()];
            let mut glyphs = Vec::new();
            let mut push_cluster = |cluster: &Cluster| {
                let range =
                    cluster.text.start - first.text.start..cluster.text.end - first.text.start;
                let start = glyphs.len();
                glyphs.extend(
                    shaped
                        .cluster_glyphs(cluster)
                        .iter()
                        .map(|glyph| ShapedGlyph {
                            id: glyph.id,
                            text: range.clone(),
                            advance: glyph.advance,
                            x_offset: glyph.x_offset,
                            y_offset: glyph.y_offset,
                        }),
                );
                if spacing != 0.0
                    && is_word_separator(&shaped.text[cluster.text.clone()])
                    && let Some(glyph) = glyphs[start..].last_mut()
                {
                    glyph.advance += spacing;
                }
            };
            if run.is_rtl() {
                clusters.iter().rev().for_each(&mut push_cluster);
            } else {
                clusters.iter().for_each(&mut push_cluster);
            }
            // Hyphens only end left-to-right runs, so the hyphen follows the
            // last cluster in paint order.
            if let Some(hyphen) = hyphen {
                // A soft hyphen's invisible glyph (with any letter spacing)
                // gives way to the hyphen, which keeps its advance, so the
                // painted line is as wide as the measured one.
                let mut advance = hyphen.advance;
                let range = if shaped.text.get(last.text.clone()) == Some(SOFT_HYPHEN) {
                    let range =
                        last.text.start - first.text.start..last.text.end - first.text.start;
                    glyphs.retain(|glyph| {
                        let soft_hyphen = glyph.text == range;
                        if soft_hyphen {
                            advance += glyph.advance;
                        }
                        !soft_hyphen
                    });
                    range
                } else {
                    text.push_str(SOFT_HYPHEN);
                    text.len() - SOFT_HYPHEN.len()..text.len()
                };
                glyphs.push(ShapedGlyph {
                    id: hyphen.id,
                    text: range,
                    advance,
                    x_offset: 0.0,
                    y_offset: 0.0,
                });
            }
            if glyphs.is_empty() {
                continue;
            }
            runs.push(GlyphRun {
                font: run.font,
                size: run.size,
                x: x + line.x + fragment.x,
                baseline,
                fill,
                text,
                glyphs,
            });
        }
        runs
    }
}
