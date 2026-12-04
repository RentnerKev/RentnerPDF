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
//!
//! Word separators of a justified line carry the extra space in either
//! direction; a hyphenated line ends with the hyphen glyph, which replaces a
//! soft hyphen's invisible glyph or maps to an appended U+00AD.

use std::ops::Range;

use super::justify::is_word_separator;
use super::model::{Cluster, Glyph, Line, LineFragment, Run, ShapedParagraph, ShapedText};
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
        let mut sorted: Vec<&LineFragment>;
        let single;
        let fragments = match line.fragments.as_slice() {
            [] => return Vec::new(),
            [fragment] => {
                single = [fragment];
                &single[..]
            }
            fragments => {
                sorted = fragments.iter().collect();
                sorted.sort_by_key(|fragment| fragment.clusters.start);
                &sorted
            }
        };
        let mut runs = Vec::with_capacity(fragments.len());
        for &fragment in fragments {
            let Some(run) = shaped.runs.get(fragment.run) else {
                continue;
            };
            let hyphen = (line.hyphenated && fragment.clusters.end == line.clusters.end)
                .then(|| shaped.hyphen_after(fragment.clusters.end - 1))
                .flatten();
            let paint = Paint {
                shaped,
                run,
                baseline,
                fill,
                word_spacing: line.word_spacing,
            };
            let left = x + line.x + fragment.x;
            if !run.is_rtl() {
                runs.extend(paint.run(fragment.clusters.clone(), left, hyphen));
                continue;
            }
            // Visually, the words after a word are left of it; the hyphen
            // ends the logically last word, at its left.
            let words = rtl_words(shaped, fragment.clusters.clone());
            let last = words.len().saturating_sub(1);
            let mut right = left + fragment.width;
            for (index, word) in words.into_iter().enumerate() {
                let hyphen = hyphen.filter(|_| index == last);
                right -= paint.width(word.clone(), hyphen);
                runs.extend(paint.run(word, right, hyphen));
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

/// What the glyph runs of one fragment share.
struct Paint<'a> {
    shaped: &'a ShapedParagraph,
    run: &'a Run,
    baseline: f32,
    fill: Fill,
    /// Extra space per word separator of a justified line, in points.
    word_spacing: f32,
}

impl Paint<'_> {
    fn is_separator(&self, cluster: &Cluster) -> bool {
        is_word_separator(&self.shaped.text[cluster.text.clone()])
    }

    /// The painted width of `clusters` and of a hyphen after them, in
    /// points (a soft hyphen's advance moves to the hyphen glyph).
    fn width(&self, clusters: Range<usize>, hyphen: Option<Glyph>) -> f32 {
        let width: f32 = self.shaped.clusters[clusters]
            .iter()
            .map(|cluster| {
                let spacing = if self.word_spacing != 0.0 && self.is_separator(cluster) {
                    self.word_spacing
                } else {
                    0.0
                };
                cluster.advance + spacing
            })
            .sum();
        width + hyphen.map_or(0.0, |hyphen| hyphen.advance * self.run.size)
    }

    /// One glyph run of `clusters` (consecutive clusters of the run) with
    /// its left edge at `x`, ending in `hyphen`; `None` when they draw no
    /// glyphs.
    fn run(&self, clusters: Range<usize>, x: f32, hyphen: Option<Glyph>) -> Option<GlyphRun> {
        let shaped = self.shaped;
        let first = shaped.clusters.get(clusters.start)?;
        let last = shaped.clusters.get(clusters.end.checked_sub(1)?)?;
        let mut text = shaped.text[first.text.start..last.text.end].to_owned();
        let rtl = self.run.is_rtl();
        let spacing = self.word_spacing / self.run.size;
        let glyph_count = last.glyphs.end - first.glyphs.start;
        let mut glyphs = Vec::with_capacity(glyph_count + usize::from(hyphen.is_some()));
        let mut push_cluster = |cluster: &Cluster| {
            let range = cluster.text.start - first.text.start..cluster.text.end - first.text.start;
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
                && self.is_separator(cluster)
                && let Some(glyph) = glyphs[start..].last_mut()
            {
                glyph.advance += spacing;
            }
        };
        let clusters = &shaped.clusters[clusters];
        if rtl {
            clusters.iter().rev().for_each(&mut push_cluster);
        } else {
            clusters.iter().for_each(&mut push_cluster);
        }
        if let Some(hyphen) = hyphen {
            // A soft hyphen's invisible glyph (with any letter spacing)
            // gives way to the hyphen, which keeps its advance, so the
            // painted line is as wide as the measured one.
            let mut advance = hyphen.advance;
            let range = if shaped.text.get(last.text.clone()) == Some(SOFT_HYPHEN) {
                let range = last.text.start - first.text.start..last.text.end - first.text.start;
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
            let glyph = ShapedGlyph {
                id: hyphen.id,
                text: range,
                advance,
                x_offset: 0.0,
                y_offset: 0.0,
            };
            // The hyphen follows the last cluster in reading order: at the
            // right end of a left-to-right run, at the left of a
            // right-to-left one.
            if rtl {
                glyphs.insert(0, glyph);
            } else {
                glyphs.push(glyph);
            }
        }
        if glyphs.is_empty() {
            return None;
        }
        Some(GlyphRun {
            font: self.run.instance(),
            synthesis: self.run.synthesis,
            size: self.run.size,
            x,
            baseline: self.baseline,
            fill: self.fill,
            text,
            glyphs,
        })
    }
}
