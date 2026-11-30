//! Turns laid-out lines into display-list glyph runs for the PDF writer.

use std::ops::Range;

use super::model::{Cluster, Line, ShapedText};
use crate::display::{Fill, GlyphRun};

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
    /// a logical text mapping while their glyphs are in paint order.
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
            let text = first.text.start..last.text.end;
            let clusters = &shaped.clusters[fragment.clusters.clone()];
            let mut glyphs = Vec::new();
            let mut push_cluster = |cluster: &Cluster| {
                let range = cluster.text.start - text.start..cluster.text.end - text.start;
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
            };
            if run.is_rtl() {
                clusters.iter().rev().for_each(&mut push_cluster);
            } else {
                clusters.iter().for_each(&mut push_cluster);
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
                text: shaped.text[text].to_owned(),
                glyphs,
            });
        }
        runs
    }
}
