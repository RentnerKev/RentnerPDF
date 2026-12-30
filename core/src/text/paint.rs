//! Turns laid-out lines into display-list glyph runs for the PDF writer.
//!
//! Glyphs are positioned absolutely, so the order of the runs on a page does
//! not change how it looks, but it is the order text extraction (copy and
//! paste, search, the text round trip) reads. Runs are therefore emitted in
//! logical order. A right-to-left fragment is split into words, emitted in
//! logical order with their glyphs in paint order: the PDF output marks such a run
//! as `/ReversedChars` (PDF 32000-1, §14.8.2.3.3), whose words must not
//! contain interior spaces. A cluster of several glyphs (an Arabic letter
//! with a mark, a ligature) becomes a run of its own, which the PDF output writes
//! with `/ActualText`.
//!
//! The last glyph of a justified separator or of a cluster before an
//! expanded gap carries the extra advance. A hyphenated line ends with the
//! hyphen glyph, replacing a soft hyphen or mapping to an appended U+00AD.

#[cfg(test)]
mod tests;

use std::ops::Range;

use super::hyphenation::{SOFT_HYPHEN, is_soft_hyphen};
use super::justify::Spacing;
use super::model::{Cluster, CompactRange, Glyph, Line, LineFragment, Run, ShapedParagraph};
use super::shaping::is_hanging_space;
use crate::display::{DisplayItem, Fill, GlyphRun, PageGlyphs};
use crate::error::{Error, ErrorCode};

/// A positioned glyph; lengths are per em, so they scale with the font size.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShapedGlyph {
    pub(crate) id: u16,
    /// Byte range of the glyph's cluster in the run's text.
    text: CompactRange,
    pub(crate) advance: f32,
    pub(crate) x_offset: f32,
    pub(crate) y_offset: f32,
}

impl ShapedGlyph {
    fn new(glyph: Glyph, text: CompactRange) -> Result<Self, Error> {
        let id = u16::try_from(glyph.id).map_err(|_| {
            Error::new(
                ErrorCode::UnsupportedFont,
                "painted glyph ID exceeds the OpenType range",
            )
        })?;
        Ok(Self {
            id,
            text,
            advance: glyph.advance,
            x_offset: glyph.x_offset,
            y_offset: glyph.y_offset,
        })
    }

    pub(crate) fn text(&self) -> Range<usize> {
        self.text.get()
    }
}

fn text_range(range: &Range<usize>) -> Result<CompactRange, Error> {
    CompactRange::new(range).ok_or_else(|| {
        Error::new(
            ErrorCode::LimitExceeded,
            "painted text run exceeds the byte limit",
        )
    })
}

impl ShapedParagraph {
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
    ) -> Result<Vec<GlyphRun>, Error> {
        let mut sorted: Vec<&LineFragment>;
        let single;
        let fragments = match line.fragments.as_slice() {
            [] => return Ok(Vec::new()),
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
        let visible_end = fragments.last().map_or(0, |fragment| fragment.clusters.end);
        let mut runs = Vec::with_capacity(fragments.len());
        for &fragment in fragments {
            self.fragment_glyph_runs(line, fragment, (x, baseline), fill, visible_end, &mut runs)?;
        }
        Ok(runs)
    }

    pub(crate) fn fragment_glyph_runs(
        &self,
        line: &Line,
        fragment: &LineFragment,
        (x, baseline): (f32, f32),
        fill: Fill,
        visible_end: usize,
        runs: &mut Vec<GlyphRun>,
    ) -> Result<(), Error> {
        let Some(run) = self.runs.get(fragment.run) else {
            return Ok(());
        };
        let hyphen = (line.hyphenated && fragment.clusters.end == line.clusters.end)
            .then(|| self.hyphen_after(fragment.clusters.end - 1))
            .flatten();
        let paint = Paint {
            shaped: self,
            run,
            baseline,
            fill,
            spacing: line.spacing,
            visible_end,
        };
        let left = x + line.x + fragment.x;
        if !run.is_rtl() {
            runs.extend(paint.run(fragment.clusters.clone(), left, hyphen)?);
            return Ok(());
        }
        // The words after a word appear to its left; the hyphen ends the
        // logically last word at its left edge.
        let words = rtl_words(self, fragment.clusters.clone());
        let last = words.len().saturating_sub(1);
        let mut right = left + fragment.width;
        for (index, word) in words.into_iter().enumerate() {
            let hyphen = hyphen.filter(|_| index == last);
            right -= paint.width(word.clone(), hyphen);
            runs.extend(paint.run(word, right, hyphen)?);
        }
        Ok(())
    }

    /// Appends the glyph runs of `line` directly into `page_glyphs` and
    /// `items` without per-line intermediate `Vec` or `String` allocations.
    pub(crate) fn emit_glyph_runs(
        &self,
        line: &Line,
        x: f32,
        baseline: f32,
        fill: Fill,
        page_glyphs: &mut PageGlyphs,
        items: &mut Vec<DisplayItem>,
    ) -> Result<(), Error> {
        let mut sorted: Vec<&LineFragment>;
        let single;
        let fragments = match line.fragments.as_slice() {
            [] => return Ok(()),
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
        let visible_end = fragments.last().map_or(0, |fragment| fragment.clusters.end);
        for &fragment in fragments {
            self.emit_fragment_glyph_runs(
                line,
                fragment,
                (x, baseline),
                fill,
                visible_end,
                page_glyphs,
                items,
            )?;
        }
        Ok(())
    }

    /// The width of `clusters` in `line`, whose text ends at `visible_end`.
    pub(crate) fn width_in(&self, line: &Line, clusters: Range<usize>, visible_end: usize) -> f32 {
        self.painted_width(clusters, line.spacing, visible_end)
    }

    /// The width of the hyphen that `line` ends with, if there is one.
    pub(crate) fn hyphen_width(&self, line: &Line) -> f32 {
        let last = line.clusters.end.checked_sub(1);
        let Some(last) = last.filter(|_| line.hyphenated) else {
            return 0.0;
        };
        let size = self.clusters.get(last).and_then(|last| {
            let run = self.runs.get(last.run())?;
            Some(run.size)
        });
        self.hyphen_after(last)
            .map_or(0.0, |hyphen| hyphen.advance * size.unwrap_or(0.0))
    }

    /// The width of `clusters` in a line whose text ends at `visible_end`.
    fn painted_width(&self, clusters: Range<usize>, spacing: Spacing, visible_end: usize) -> f32 {
        clusters
            .map(|index| {
                self.clusters[index].advance + spacing.extra_after(self, index, visible_end)
            })
            .sum()
    }

    /// Appends the glyph runs of one `fragment` directly into `page_glyphs`
    /// and `items`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_fragment_glyph_runs(
        &self,
        line: &Line,
        fragment: &LineFragment,
        (x, baseline): (f32, f32),
        fill: Fill,
        visible_end: usize,
        page_glyphs: &mut PageGlyphs,
        items: &mut Vec<DisplayItem>,
    ) -> Result<(), Error> {
        let Some(run) = self.runs.get(fragment.run) else {
            return Ok(());
        };
        let hyphen = (line.hyphenated && fragment.clusters.end == line.clusters.end)
            .then(|| self.hyphen_after(fragment.clusters.end - 1))
            .flatten();
        let paint = Paint {
            shaped: self,
            run,
            baseline,
            fill,
            spacing: line.spacing,
            visible_end,
        };
        let left = x + line.x + fragment.x;
        if !run.is_rtl() {
            paint.emit_run(fragment.clusters.clone(), left, hyphen, page_glyphs, items)?;
            return Ok(());
        }
        let words = rtl_words(self, fragment.clusters.clone());
        let last = words.len().saturating_sub(1);
        let mut right = left + fragment.width;
        for (index, word) in words.into_iter().enumerate() {
            let hyphen = hyphen.filter(|_| index == last);
            right -= paint.width(word.clone(), hyphen);
            paint.emit_run(word, right, hyphen, page_glyphs, items)?;
        }
        Ok(())
    }
}

/// The clusters of a right-to-left fragment in logical order, grouped into
/// words: spaces and clusters of several glyphs stand alone, other clusters
/// of one glyph join their neighbors.
fn rtl_words(shaped: &ShapedParagraph, clusters: Range<usize>) -> Vec<Range<usize>> {
    // Preserved spaces in text that does not wrap do not hang, but they
    // still separate words.
    let alone = |cluster: &Cluster| {
        cluster.is_hanging()
            || cluster.glyphs().len() != 1
            || shaped.text[cluster.text()].chars().all(is_hanging_space)
    };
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
    spacing: Spacing,
    visible_end: usize,
}

impl Paint<'_> {
    /// The painted width of `clusters` and of a hyphen after them, in
    /// points (a soft hyphen's advance moves to the hyphen glyph).
    fn width(&self, clusters: Range<usize>, hyphen: Option<Glyph>) -> f32 {
        let width = self
            .shaped
            .painted_width(clusters, self.spacing, self.visible_end);
        width + hyphen.map_or(0.0, |hyphen| hyphen.advance * self.run.size)
    }

    /// One glyph run of `clusters` (consecutive clusters of the run) with
    /// its left edge at `x`, ending in `hyphen`; `None` when they draw no
    /// glyphs.
    fn run(
        &self,
        clusters: Range<usize>,
        x: f32,
        hyphen: Option<Glyph>,
    ) -> Result<Option<GlyphRun>, Error> {
        let shaped = self.shaped;
        let Some(first) = shaped.clusters.get(clusters.start) else {
            return Ok(None);
        };
        let Some(last) = clusters
            .end
            .checked_sub(1)
            .and_then(|index| shaped.clusters.get(index))
        else {
            return Ok(None);
        };
        let text_start = first.text().start;
        let text_end = last.text().end;
        let mut text = shaped.text[text_start..text_end].to_owned();
        let rtl = self.run.is_rtl();
        let glyph_count = last.glyphs().end - first.glyphs().start;
        let mut glyphs = Vec::with_capacity(glyph_count + usize::from(hyphen.is_some()));
        let mut push_cluster = |index: usize| -> Result<(), Error> {
            let cluster = &shaped.clusters[index];
            let range = cluster.text();
            let range = text_range(&(range.start - text_start..range.end - text_start))?;
            let start = glyphs.len();
            for &glyph in shaped.cluster_glyphs(cluster) {
                glyphs.push(ShapedGlyph::new(glyph, range)?);
            }
            let spacing = self.spacing.extra_after(shaped, index, self.visible_end);
            if spacing > 0.0
                && let Some(glyph) = glyphs[start..].last_mut()
            {
                glyph.advance += spacing / self.run.size;
            }
            Ok(())
        };
        if rtl {
            for index in clusters.rev() {
                push_cluster(index)?;
            }
        } else {
            for index in clusters {
                push_cluster(index)?;
            }
        }
        if let Some(hyphen) = hyphen {
            // A soft hyphen's invisible glyph (with any letter spacing)
            // gives way to the hyphen, which keeps its advance, so the
            // painted line is as wide as the measured one.
            let mut advance = hyphen.advance;
            let range = if is_soft_hyphen(&shaped.text, last) {
                let range = text_range(&(last.text().start - text_start..text_end - text_start))?;
                glyphs.retain(|glyph| {
                    let soft_hyphen = glyph.text == range;
                    if soft_hyphen {
                        advance += glyph.advance;
                    }
                    !soft_hyphen
                });
                range
            } else {
                text.push(SOFT_HYPHEN);
                text_range(&(text.len() - SOFT_HYPHEN.len_utf8()..text.len()))?
            };
            let glyph = ShapedGlyph::new(
                Glyph {
                    advance,
                    x_offset: 0.0,
                    y_offset: 0.0,
                    ..hyphen
                },
                range,
            )?;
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
            return Ok(None);
        }
        Ok(Some(GlyphRun {
            font: self.run.instance(),
            synthesis: self.run.synthesis,
            size: self.run.size,
            x,
            baseline: self.baseline,
            fill: self.fill,
            text,
            glyphs,
        }))
    }

    /// Writes one glyph run of `clusters` directly into `page_glyphs` and
    /// pushes the resulting [`DisplayItem::Glyphs`] into `items`.
    fn emit_run(
        &self,
        clusters: Range<usize>,
        x: f32,
        hyphen: Option<Glyph>,
        page_glyphs: &mut PageGlyphs,
        items: &mut Vec<DisplayItem>,
    ) -> Result<(), Error> {
        let shaped = self.shaped;
        let Some(first) = shaped.clusters.get(clusters.start) else {
            return Ok(());
        };
        let Some(last) = clusters
            .end
            .checked_sub(1)
            .and_then(|index| shaped.clusters.get(index))
        else {
            return Ok(());
        };
        let text_start = first.text().start;
        let text_end = last.text().end;
        let text_slice = &shaped.text[text_start..text_end];
        let rtl = self.run.is_rtl();
        let soft_hyphen_last = hyphen.is_some() && is_soft_hyphen(&shaped.text, last);
        let append_char = (hyphen.is_some() && !soft_hyphen_last).then_some(SOFT_HYPHEN);
        let glyph_count = last.glyphs().end - first.glyphs().start;
        let has_spacing = self.spacing != Spacing::default();
        let packed = page_glyphs.push_run_with(
            self.run.font,
            &self.run.variation,
            self.run.synthesis,
            self.run.size,
            x,
            self.baseline,
            self.fill,
            text_slice,
            append_char,
            glyph_count + usize::from(hyphen.is_some()),
            |glyphs, base| {
                if !rtl
                    && !has_spacing
                    && hyphen.is_none()
                    && text_end - text_start <= u32::MAX as usize
                {
                    let all_glyphs = shaped.glyphs.as_slice();
                    for cluster in &shaped.clusters[clusters] {
                        let range = cluster.text();
                        let compact = CompactRange::from_u32(
                            (range.start - text_start) as u32,
                            (range.end - text_start) as u32,
                        );
                        let g_range = cluster.glyphs();
                        if let Some(slice) = all_glyphs.get(g_range) {
                            for &glyph in slice {
                                if glyph.id > u32::from(u16::MAX) {
                                    return Err(Error::new(
                                        ErrorCode::UnsupportedFont,
                                        "painted glyph ID exceeds the OpenType range",
                                    ));
                                }
                                glyphs.push(ShapedGlyph {
                                    id: glyph.id as u16,
                                    text: compact,
                                    advance: glyph.advance,
                                    x_offset: glyph.x_offset,
                                    y_offset: glyph.y_offset,
                                });
                            }
                        }
                    }
                    return Ok(());
                }
                let mut push_cluster = |index: usize| -> Result<(), Error> {
                    let cluster = &shaped.clusters[index];
                    let range = cluster.text();
                    let range = text_range(&(range.start - text_start..range.end - text_start))?;
                    let start = glyphs.len();
                    for &glyph in shaped.cluster_glyphs(cluster) {
                        glyphs.push(ShapedGlyph::new(glyph, range)?);
                    }
                    if has_spacing {
                        let spacing = self.spacing.extra_after(shaped, index, self.visible_end);
                        if spacing > 0.0
                            && let Some(glyph) = glyphs[start..].last_mut()
                        {
                            glyph.advance += spacing / self.run.size;
                        }
                    }
                    Ok(())
                };
                if rtl {
                    for index in clusters.rev() {
                        push_cluster(index)?;
                    }
                } else {
                    for index in clusters {
                        push_cluster(index)?;
                    }
                }
                if let Some(hyphen) = hyphen {
                    let mut advance = hyphen.advance;
                    let range = if soft_hyphen_last {
                        let range =
                            text_range(&(last.text().start - text_start..text_end - text_start))?;
                        let mut write = base;
                        for read in base..glyphs.len() {
                            if glyphs[read].text == range {
                                advance += glyphs[read].advance;
                            } else {
                                if write != read {
                                    glyphs.swap(write, read);
                                }
                                write += 1;
                            }
                        }
                        glyphs.truncate(write);
                        range
                    } else {
                        let len = text_slice.len() + SOFT_HYPHEN.len_utf8();
                        text_range(&(len - SOFT_HYPHEN.len_utf8()..len))?
                    };
                    let glyph = ShapedGlyph::new(
                        Glyph {
                            advance,
                            x_offset: 0.0,
                            y_offset: 0.0,
                            ..hyphen
                        },
                        range,
                    )?;
                    if rtl {
                        glyphs.insert(base, glyph);
                    } else {
                        glyphs.push(glyph);
                    }
                }
                Ok(())
            },
        )?;
        if let Some(packed) = packed {
            items.push(DisplayItem::Glyphs(packed));
        }
        Ok(())
    }
}
