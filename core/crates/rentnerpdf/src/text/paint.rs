//! Turns laid-out lines into display-list glyph runs for the PDF writer.
//!
//! Glyphs are positioned absolutely, so the order of the runs on a page does
//! not change how it looks, but it is the order text extraction (copy and
//! paste, search, the text round trip) reads. Runs are therefore emitted in
//! logical order. A right-to-left fragment is split into words, emitted in
//! logical order with their glyphs in paint order: krilla marks such a run
//! as `/ReversedChars` (PDF 32000-1, §14.8.2.3.3), whose words must not
//! contain interior spaces. A cluster of several glyphs (an Arabic letter
//! with a mark, a ligature) becomes a run of its own, which krilla writes
//! with `/ActualText`.

use std::ops::Range;

use super::model::{Cluster, Line, LineFragment, Run, ShapedParagraph, ShapedText};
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
    /// The glyph runs of `line` (a line of this text) in logical order,
    /// with the paragraph's left edge at `x`, the line's baseline at
    /// `baseline` and the text color `fill`. Every run carries the text of
    /// its clusters, so right-to-left runs keep a logical text mapping while
    /// their glyphs are in paint order.
    pub(crate) fn glyph_runs(
        &self,
        line: &Line,
        x: f32,
        baseline: f32,
        fill: Fill,
    ) -> Vec<GlyphRun> {
        let shaped = &self.paragraph;
        let mut fragments: Vec<&LineFragment> = line.fragments.iter().collect();
        fragments.sort_by_key(|fragment| fragment.clusters.start);
        let mut runs = Vec::with_capacity(fragments.len());
        for fragment in fragments {
            let Some(run) = shaped.runs.get(fragment.run) else {
                continue;
            };
            let left = x + line.x + fragment.x;
            let clusters = fragment.clusters.clone();
            if !run.is_rtl() {
                runs.extend(glyph_run(shaped, run, clusters, left, baseline, fill));
                continue;
            }
            // Visually, the clusters after a word are left of it.
            let mut right = left + fragment.width;
            for word in rtl_words(shaped, clusters) {
                let width: f32 = shaped.clusters[word.clone()]
                    .iter()
                    .map(|cluster| cluster.advance)
                    .sum();
                right -= width;
                runs.extend(glyph_run(shaped, run, word, right, baseline, fill));
            }
        }
        runs
    }
}

/// The clusters of a right-to-left fragment in logical order, grouped into
/// words: spaces and clusters of several glyphs stand alone, other clusters
/// of one glyph join their neighbors.
fn rtl_words(shaped: &ShapedParagraph, clusters: Range<usize>) -> Vec<Range<usize>> {
    let alone = |cluster: &Cluster| cluster.hanging || cluster.glyphs.len() != 1;
    let mut words = Vec::new();
    let mut start = clusters.start;
    for index in clusters.clone() {
        if alone(&shaped.clusters[index]) {
            if start < index {
                words.push(start..index);
            }
            words.push(index..index + 1);
            start = index + 1;
        }
    }
    if start < clusters.end {
        words.push(start..clusters.end);
    }
    words
}

/// One glyph run of `clusters` (consecutive clusters of `run`) with its
/// left edge at `x`; `None` when they draw no glyphs.
fn glyph_run(
    shaped: &ShapedParagraph,
    run: &Run,
    clusters: Range<usize>,
    x: f32,
    baseline: f32,
    fill: Fill,
) -> Option<GlyphRun> {
    let first = shaped.clusters.get(clusters.start)?;
    let last = shaped.clusters.get(clusters.end.checked_sub(1)?)?;
    let text = first.text.start..last.text.end;
    let clusters = &shaped.clusters[clusters];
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
        return None;
    }
    Some(GlyphRun {
        font: run.instance(),
        size: run.size,
        x,
        baseline,
        fill,
        text: shaped.text[text].to_owned(),
        glyphs,
    })
}
