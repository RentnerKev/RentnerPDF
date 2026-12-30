//! The paragraph model: RentnerPDF's own representation of shaped and broken
//! text. No third-party type appears here (D-04), so the shaping front end
//! can change without touching line breaking, layout or the PDF writer.

mod cluster;
mod small_one;
#[cfg(all(test, target_pointer_width = "64"))]
mod tests;

use std::ops::Range;
use std::sync::Arc;

pub use cluster::Cluster;
pub(super) use cluster::{ClusterFlags, CompactRange};
pub(crate) use small_one::SmallOne;

use super::analysis::{BidiParagraph, ScriptTag};
use super::breaking::TOLERANCE;
use super::discretionary::Discretionary;
use super::fonts::{FontId, FontInstance, Variation};
use super::justify::Spacing;
use super::truncate::Ellipsis;
use crate::ir::FontSynthesis;

/// A positioned glyph. Lengths are per em, so they scale with the run's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub(crate) id: u32,
    pub(crate) advance: f32,
    pub(crate) x_offset: f32,
    pub(crate) y_offset: f32,
}

impl Glyph {
    /// Glyph index in the run's font.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Horizontal advance per em.
    #[must_use]
    pub fn advance(&self) -> f32 {
        self.advance
    }
}

/// Text shaped with one font, size, bidi level and script.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub(crate) font: FontId,
    /// The variable font instance; empty for a static font.
    pub(crate) variation: Variation,
    pub(crate) synthesis: FontSynthesis,
    pub(crate) size: f32,
    /// Originating inline part (`u32::MAX` when not part of an inline run).
    inline_part: u32,
    /// Own resolved line height (`f32::NEG_INFINITY` when inheriting paragraph line height).
    line_height_pt: f32,
    pub(crate) level: u8,
    pub(crate) script: ScriptTag,
    /// Clusters of this run, in logical order.
    pub(crate) clusters: Range<usize>,
    /// Ascender and descender of the font at `size`, in points.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

impl Run {
    pub(crate) const NO_INLINE: u32 = u32::MAX;
    /// The inline part of an ellipsis, which belongs to the paragraph
    /// itself.
    pub(crate) const ELLIPSIS: u32 = u32::MAX - 1;
    const NO_LINE_HEIGHT: f32 = f32::NEG_INFINITY;

    pub(crate) fn inline_part(index: Option<u32>) -> u32 {
        index.unwrap_or(Self::NO_INLINE)
    }

    pub(crate) fn line_height_value(line_height: Option<f32>) -> f32 {
        line_height.unwrap_or(Self::NO_LINE_HEIGHT)
    }

    pub(crate) fn inline(&self) -> Option<u32> {
        (self.inline_part != Self::NO_INLINE).then_some(self.inline_part)
    }

    pub(crate) fn line_height(&self) -> Option<f32> {
        (self.line_height_pt != Self::NO_LINE_HEIGHT).then_some(self.line_height_pt)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        font: FontId,
        variation: Variation,
        synthesis: FontSynthesis,
        size: f32,
        inline: Option<u32>,
        line_height: Option<f32>,
        level: u8,
        script: ScriptTag,
        clusters: Range<usize>,
        ascent: f32,
        descent: f32,
    ) -> Self {
        Self {
            font,
            variation,
            synthesis,
            size,
            inline_part: Self::inline_part(inline),
            line_height_pt: Self::line_height_value(line_height),
            level,
            script,
            clusters,
            ascent,
            descent,
        }
    }

    /// This run of an ellipsis, moved by `offset` clusters, at the base
    /// level of a line.
    pub(super) fn as_ellipsis(&self, offset: usize, rtl: bool) -> Self {
        Self {
            inline_part: Self::ELLIPSIS,
            level: u8::from(rtl),
            clusters: self.clusters.start + offset..self.clusters.end + offset,
            ..self.clone()
        }
    }

    #[must_use]
    pub fn font(&self) -> FontId {
        self.font
    }

    /// The axis positions of a variable font's instance, for example
    /// `("wght", 650.0)`, sorted by tag; axes at their default value and
    /// static fonts have none.
    pub fn variations(&self) -> impl Iterator<Item = (&str, f32)> {
        self.variation.values().iter().map(|value| {
            (
                std::str::from_utf8(&value.tag).unwrap_or("????"),
                value.value,
            )
        })
    }

    pub(crate) fn instance(&self) -> FontInstance {
        FontInstance {
            id: self.font,
            variation: self.variation.clone(),
        }
    }

    /// Resolved bidi embedding level.
    #[must_use]
    pub fn level(&self) -> u8 {
        self.level
    }

    #[must_use]
    pub fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }

    /// ISO 15924 script tag, for example `Latn` or `Arab`.
    #[must_use]
    pub fn script(&self) -> &str {
        std::str::from_utf8(&self.script).unwrap_or("Zzzz")
    }

    /// Indices of the run's clusters in [`Paragraph::clusters`].
    #[must_use]
    pub fn clusters(&self) -> Range<usize> {
        self.clusters.clone()
    }
}

/// Shaping output before line breaking.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ShapedParagraph {
    pub(crate) text: String,
    /// Runs in logical order; their clusters tile `text` without gaps.
    pub(crate) runs: SmallOne<Run>,
    pub(crate) clusters: Vec<Cluster>,
    pub(crate) glyphs: Vec<Glyph>,
    pub(crate) paragraphs: SmallOne<BidiParagraph>,
    /// Characters no font of the fallback chain covers, sorted and without
    /// duplicates; they draw as `.notdef`.
    pub(crate) missing: Vec<char>,
    /// The hyphen glyph of each run's font, by run index; empty when the
    /// paragraph has no hyphenation point.
    pub(crate) hyphens: Vec<Option<Glyph>>,
}

impl ShapedParagraph {
    /// The glyphs of one cluster, in paint order.
    pub(crate) fn cluster_glyphs(&self, cluster: &Cluster) -> &[Glyph] {
        self.glyphs.get(cluster.glyphs()).unwrap_or(&[])
    }

    /// The hyphen that ends a line hyphenated after `cluster`: the glyph of
    /// the cluster's font.
    pub(crate) fn hyphen_after(&self, cluster: usize) -> Option<Glyph> {
        let run = self.clusters.get(cluster)?.run();
        self.hyphens.get(run).copied().flatten()
    }

    pub(super) fn without_clusters(&self) -> Self {
        Self {
            text: self.text.clone(),
            runs: self.runs.clone(),
            clusters: Vec::with_capacity(self.clusters.len()),
            glyphs: Vec::with_capacity(self.glyphs.len()),
            paragraphs: self.paragraphs.clone(),
            missing: self.missing.clone(),
            hyphens: self.hyphens.clone(),
        }
    }

    pub(super) fn append_clusters(&mut self, clusters: &[Cluster], glyphs: &[Glyph]) {
        for cluster in clusters {
            let start = self.glyphs.len();
            self.glyphs.extend_from_slice(&glyphs[cluster.glyphs()]);
            self.clusters.push(cluster.relocate(
                cluster.text(),
                start..self.glyphs.len(),
                cluster.run(),
            ));
        }
    }

    pub(super) fn rebuild_run_ranges(&mut self) {
        let mut end = 0;
        for (index, run) in self.runs.iter_mut().enumerate() {
            let start = end;
            while self
                .clusters
                .get(end)
                .is_some_and(|cluster| cluster.run() == index)
            {
                end += 1;
            }
            run.clusters = start..end;
        }
    }
}

/// A shaped paragraph that layout breaks into lines at any width: shaping
/// does not depend on the line width, so measuring min-content, max-content
/// and heights for many widths shapes the text once.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ShapedText {
    pub(crate) paragraph: ShapedParagraph,
    pub(super) discretionary: Option<Box<Discretionary>>,
    pub(super) overflow: Option<Box<OverflowShape>>,
    /// Ascent and descent of the paragraph's primary font per em: the strut
    /// every line box encloses.
    pub(crate) strut_ascent: f32,
    pub(crate) strut_descent: f32,
    /// Precomputed single-line fast-path hint set during intrinsic sizing:
    /// `0` = unknown, `u32::MAX` = ineligible, otherwise `visible_end + 1`.
    pub(super) single_line_hint: u32,
    /// Cuts lines that are too long or too many.
    pub(crate) ellipsis: Option<Arc<Ellipsis>>,
    /// The first line is indented for a list marker, after which it can end.
    /// The marker reaches this far below the baseline.
    pub(crate) marker_below: Option<f32>,
    /// The end of the text before each note, as a byte offset in the text of
    /// the paragraph.
    pub(crate) notes: Option<Box<[usize]>>,
    /// The ends of the spans with a box, in the order of their clusters; at
    /// the same cluster, those of outer spans come first.
    pub(crate) edges: Option<Box<[SpanEdge]>>,
}

/// The left or the right end of a span with a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpanEdge {
    /// A byte of the cluster beside it.
    pub(crate) offset: usize,
    pub(crate) is_right: bool,
    /// The style of the span.
    pub(crate) span: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct OverflowShape {
    pub(super) alternative: ShapedParagraph,
    splits: Vec<LigatureSplit>,
}

#[derive(Debug, Clone, PartialEq)]
struct LigatureSplit {
    original: usize,
    pieces: Range<usize>,
}

impl OverflowShape {
    pub(super) fn new(base: &ShapedParagraph, alternative: ShapedParagraph) -> Option<Box<Self>> {
        let mut splits = Vec::new();
        let mut end = 0;
        for (index, original) in base.clusters.iter().enumerate() {
            let start = end;
            let text = original.text();
            while alternative
                .clusters
                .get(end)
                .is_some_and(|cluster| cluster.text().end <= text.end)
            {
                end += 1;
            }
            let pieces = &alternative.clusters[start..end];
            if let [first, rest @ .., last] = pieces
                && first.text().start == text.start
                && last.text().end == text.end
                && (last.emergency_before() || rest.iter().any(Cluster::emergency_before))
                && pieces.iter().all(|cluster| cluster.run() == original.run())
            {
                splits.push(LigatureSplit {
                    original: index,
                    pieces: start..end,
                });
            }
        }
        (!splits.is_empty()).then(|| {
            Box::new(Self {
                alternative,
                splits,
            })
        })
    }

    /// Replace only optional ligatures that cannot fit on a line by themselves.
    pub(super) fn at_width(
        &self,
        base: &ShapedParagraph,
        width: f32,
    ) -> Option<Box<ShapedParagraph>> {
        let mut splits = self
            .splits
            .iter()
            .filter(|split| base.clusters[split.original].advance() > width + TOLERANCE)
            .peekable();
        splits.peek()?;
        let mut output = base.without_clusters();
        if output.hyphens.is_empty() {
            output.hyphens.clone_from(&self.alternative.hyphens);
        }
        let mut start = 0;
        for split in splits {
            output.append_clusters(&base.clusters[start..split.original], &base.glyphs);
            output.append_clusters(
                &self.alternative.clusters[split.pieces.clone()],
                &self.alternative.glyphs,
            );
            start = split.original + 1;
        }
        output.append_clusters(&base.clusters[start..], &base.glyphs);
        output.rebuild_run_ranges();
        Some(Box::new(output))
    }
}

/// The lines of a [`ShapedText`] at one line width.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LineLayout {
    pub(crate) lines: SmallOne<Line>,
    /// Alternate glyphs and clusters if a break split a shaped cluster or a
    /// line ends with an ellipsis.
    pub(crate) paragraph: Option<Box<ShapedParagraph>>,
    /// Width of the widest line without hanging white space, with the indent
    /// of the first line.
    pub(crate) width: f32,
    /// Sum of the line heights.
    pub(crate) height: f32,
}

/// A run's part of a line, positioned in visual order.
#[derive(Debug, Clone, PartialEq)]
pub struct LineFragment {
    pub(crate) run: usize,
    /// Clusters in logical order; right-to-left runs paint them reversed.
    pub(crate) clusters: Range<usize>,
    /// Left edge relative to the line's left edge, in points.
    pub(crate) x: f32,
    pub(crate) width: f32,
}

impl LineFragment {
    /// Index of the fragment's run in [`Paragraph::runs`].
    #[must_use]
    pub fn run(&self) -> usize {
        self.run
    }

    /// Indices of the fragment's clusters, in logical order.
    #[must_use]
    pub fn clusters(&self) -> Range<usize> {
        self.clusters.clone()
    }

    /// Left edge relative to [`Line::x`], in points.
    #[must_use]
    pub fn x(&self) -> f32 {
        self.x
    }

    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }
}

/// One line box. Vertical positions are relative to the paragraph's top.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Clusters in logical order, including hanging spaces and the break.
    pub(crate) clusters: Range<usize>,
    pub(crate) text: Range<usize>,
    /// Left edge of the content after alignment.
    pub(crate) x: f32,
    /// Width of the content without hanging white space.
    pub(crate) width: f32,
    pub(crate) top: f32,
    pub(crate) height: f32,
    /// Distance from the line's top to its baseline.
    pub(crate) baseline: f32,
    pub(crate) rtl: bool,
    /// The line ends at a hyphenation point and draws a hyphen after its
    /// last cluster; `width` includes it.
    pub(crate) hyphenated: bool,
    /// Extra spacing included in the line and fragment widths.
    pub(super) spacing: Spacing,
    /// Visible content in visual (left-to-right) order.
    pub(crate) fragments: SmallOne<LineFragment>,
}

impl ShapedText {
    pub(crate) fn has_alternate_shape(&self) -> bool {
        self.discretionary.is_some() || self.overflow.is_some()
    }

    /// Characters no font of the fallback chain covers.
    pub(crate) fn missing(&self) -> &[char] {
        &self.paragraph.missing
    }
}

impl Line {
    /// Indices of the line's clusters in logical order, including trailing
    /// white space and a closing forced break.
    #[must_use]
    pub fn clusters(&self) -> Range<usize> {
        self.clusters.clone()
    }

    /// Byte range of the line in [`Paragraph::text`].
    #[must_use]
    pub fn text(&self) -> Range<usize> {
        self.text.clone()
    }

    /// Left edge of the content after alignment, in points from the
    /// paragraph's left edge.
    #[must_use]
    pub fn x(&self) -> f32 {
        self.x
    }

    /// Width of the content without hanging white space, in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Top of the line box, in points from the paragraph's top.
    #[must_use]
    pub fn top(&self) -> f32 {
        self.top
    }

    /// Height of the line box in points.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Distance from the top of the line box to the baseline, in points.
    #[must_use]
    pub fn baseline(&self) -> f32 {
        self.baseline
    }

    /// Whether the line's bidi paragraph is right-to-left.
    #[must_use]
    pub fn is_rtl(&self) -> bool {
        self.rtl
    }

    /// Whether the line ends at a hyphenation point and draws a hyphen
    /// after its last cluster.
    #[must_use]
    pub fn is_hyphenated(&self) -> bool {
        self.hyphenated
    }

    /// Extra space after every word separator of a justified line, in
    /// points; `0.0` for other lines.
    #[must_use]
    pub fn word_spacing(&self) -> f32 {
        self.spacing.word
    }

    /// Visible content in visual order.
    #[must_use]
    pub fn fragments(&self) -> &[LineFragment] {
        &self.fragments
    }
}

/// A shaped paragraph broken into lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub(crate) shaped: ShapedParagraph,
    pub(crate) lines: SmallOne<Line>,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Paragraph {
    pub(crate) fn new(shaped: ShapedParagraph, layout: LineLayout) -> Self {
        Self {
            shaped: layout.paragraph.map_or(shaped, |paragraph| *paragraph),
            lines: layout.lines,
            width: layout.width,
            height: layout.height,
        }
    }

    /// The text after white space processing; ranges index into it.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.shaped.text
    }

    /// Runs in logical order.
    #[must_use]
    pub fn runs(&self) -> &[Run] {
        &self.shaped.runs
    }

    /// Clusters in logical order; their text ranges tile [`Paragraph::text`].
    #[must_use]
    pub fn clusters(&self) -> &[Cluster] {
        &self.shaped.clusters
    }

    #[must_use]
    pub fn glyphs(&self) -> &[Glyph] {
        &self.shaped.glyphs
    }

    /// The glyphs of one cluster, in paint order.
    #[must_use]
    pub fn cluster_glyphs(&self, cluster: &Cluster) -> &[Glyph] {
        self.shaped.cluster_glyphs(cluster)
    }

    #[must_use]
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// Characters no registered font covers, sorted and without duplicates;
    /// they draw as `.notdef` and a render reports them as `MISSING_GLYPH`.
    #[must_use]
    pub fn missing_characters(&self) -> &[char] {
        &self.shaped.missing
    }

    /// Width of the widest line without hanging white space, in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Sum of the line heights in points.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }
}
