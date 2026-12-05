//! The paragraph model: RentnerPDF's own representation of shaped and broken
//! text. No third-party type appears here (D-04), so the shaping front end
//! can change without touching line breaking, layout or the PDF writer.

use std::ops::Range;

use super::analysis::{BidiParagraph, ScriptTag};
use super::discretionary::Discretionary;
use super::fonts::{FontId, FontInstance, Variation};
use super::justify::Spacing;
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

    /// Horizontal offset per em.
    #[must_use]
    pub fn x_offset(&self) -> f32 {
        self.x_offset
    }

    /// Vertical offset per em; positive moves up.
    #[must_use]
    pub fn y_offset(&self) -> f32 {
        self.y_offset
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
    pub(crate) level: u8,
    pub(crate) script: ScriptTag,
    /// Clusters of this run, in logical order.
    pub(crate) clusters: Range<usize>,
    /// Ascender and descender of the font at `size`, in points.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

impl Run {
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

    /// Font size in points.
    #[must_use]
    pub fn size(&self) -> f32 {
        self.size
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

/// The smallest unit placed on a line: a contiguous text range and the glyphs
/// shaped from it (a grapheme cluster, or several for a ligature). The text
/// range of every glyph feeds ToUnicode and ActualText in the PDF.
#[derive(Debug, Clone, PartialEq)]
pub struct Cluster {
    indices: ClusterIndices,
    /// Advance in points.
    pub(crate) advance: f32,
    flags: ClusterFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CompactRange {
    start: u32,
    end: u32,
}

impl CompactRange {
    pub(super) fn new(range: &Range<usize>) -> Option<Self> {
        Some(Self {
            start: u32::try_from(range.start).ok()?,
            end: u32::try_from(range.end).ok()?,
        })
    }

    pub(super) fn get(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }

    #[cfg(target_pointer_width = "32")]
    fn from_usize_range(range: Range<usize>) -> Self {
        Self {
            start: range.start as u32,
            end: range.end as u32,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ClusterIndices {
    Compact {
        text: CompactRange,
        glyphs: CompactRange,
        run: u32,
    },
    /// Custom limits may allow positions beyond the compact range.
    #[cfg(not(target_pointer_width = "32"))]
    Wide(Box<WideIndices>),
}

#[cfg(not(target_pointer_width = "32"))]
#[derive(Debug, Clone, PartialEq)]
struct WideIndices {
    text: Range<usize>,
    glyphs: Range<usize>,
    run: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ClusterFlags(u8);

impl ClusterFlags {
    pub(super) const BREAK_BEFORE: Self = Self(1);
    pub(super) const GAP_BEFORE: Self = Self(2);
    pub(super) const HARD_BREAK: Self = Self(4);
    pub(super) const HANGING: Self = Self(8);
    pub(super) const HYPHEN: Self = Self(16);

    pub(super) fn with(self, flag: Self, enabled: bool) -> Self {
        Self(if enabled {
            self.0 | flag.0
        } else {
            self.0 & !flag.0
        })
    }

    fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }
}

impl Cluster {
    pub(super) fn new(
        text: Range<usize>,
        glyphs: Range<usize>,
        run: usize,
        advance: f32,
        flags: ClusterFlags,
    ) -> Self {
        // On 32-bit targets the full range of usize fits in the compact fields.
        #[cfg(target_pointer_width = "32")]
        let indices = ClusterIndices::Compact {
            text: CompactRange::from_usize_range(text),
            glyphs: CompactRange::from_usize_range(glyphs),
            run: run as u32,
        };
        #[cfg(not(target_pointer_width = "32"))]
        let indices = match (
            CompactRange::new(&text),
            CompactRange::new(&glyphs),
            u32::try_from(run),
        ) {
            (Some(text), Some(glyphs), Ok(run)) => ClusterIndices::Compact { text, glyphs, run },
            _ => ClusterIndices::Wide(Box::new(WideIndices { text, glyphs, run })),
        };
        Self {
            indices,
            advance,
            flags,
        }
    }

    pub(super) fn relocate(&self, text: Range<usize>, glyphs: Range<usize>, run: usize) -> Self {
        Self::new(text, glyphs, run, self.advance, self.flags)
    }

    pub(super) fn set_flag(&mut self, flag: ClusterFlags, enabled: bool) {
        self.flags = self.flags.with(flag, enabled);
    }

    pub(super) fn gap_before(&self) -> bool {
        self.flags.contains(ClusterFlags::GAP_BEFORE)
    }

    /// Byte range in [`Paragraph::text`].
    #[must_use]
    pub fn text(&self) -> Range<usize> {
        match &self.indices {
            ClusterIndices::Compact { text, .. } => text.get(),
            #[cfg(not(target_pointer_width = "32"))]
            ClusterIndices::Wide(indices) => indices.text.clone(),
        }
    }

    /// Indices of the cluster's glyphs in [`Paragraph::glyphs`], paint order.
    #[must_use]
    pub fn glyphs(&self) -> Range<usize> {
        match &self.indices {
            ClusterIndices::Compact { glyphs, .. } => glyphs.get(),
            #[cfg(not(target_pointer_width = "32"))]
            ClusterIndices::Wide(indices) => indices.glyphs.clone(),
        }
    }

    /// Advance in points.
    #[must_use]
    pub fn advance(&self) -> f32 {
        self.advance
    }

    /// Index of the cluster's run in [`Paragraph::runs`].
    #[must_use]
    pub fn run(&self) -> usize {
        match &self.indices {
            ClusterIndices::Compact { run, .. } => *run as usize,
            #[cfg(not(target_pointer_width = "32"))]
            ClusterIndices::Wide(indices) => indices.run,
        }
    }

    /// Whether a line may wrap before this cluster: a UAX #14 soft wrap
    /// opportunity or a hyphenation opportunity
    /// ([`Cluster::is_hyphenation_point`]); a line always ends after a
    /// forced break.
    #[must_use]
    pub fn break_before(&self) -> bool {
        self.flags.contains(ClusterFlags::BREAK_BEFORE)
    }

    /// Whether a line that wraps before this cluster ends with a hyphen:
    /// a hyphenation point or the opportunity after a soft hyphen.
    #[must_use]
    pub fn is_hyphenation_point(&self) -> bool {
        self.flags.contains(ClusterFlags::HYPHEN)
    }

    /// Whether this cluster is a forced line break.
    #[must_use]
    pub fn is_hard_break(&self) -> bool {
        self.flags.contains(ClusterFlags::HARD_BREAK)
    }

    /// Whether this cluster is white space that hangs at a line end.
    #[must_use]
    pub fn is_hanging(&self) -> bool {
        self.flags.contains(ClusterFlags::HANGING)
    }
}

#[cfg(all(test, target_pointer_width = "64"))]
#[test]
fn wide_cluster_indices_round_trip_without_truncation() {
    let boundary = u32::MAX as usize;
    let flags = ClusterFlags::BREAK_BEFORE.with(ClusterFlags::HYPHEN, true);
    let cluster = Cluster::new(boundary - 3..boundary, 0..1, 0, 7.0, flags);
    let wide = cluster.relocate(boundary..boundary + 4, boundary..boundary + 2, boundary + 1);
    assert_eq!(wide.text(), boundary..boundary + 4);
    assert_eq!(wide.glyphs(), boundary..boundary + 2);
    assert_eq!(wide.run(), boundary + 1);
    assert_eq!(wide.advance().to_bits(), 7.0_f32.to_bits());
    assert!(wide.break_before() && wide.is_hyphenation_point());
}

/// Shaping output before line breaking.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ShapedParagraph {
    pub(crate) text: String,
    /// Runs in logical order; their clusters tile `text` without gaps.
    pub(crate) runs: Vec<Run>,
    pub(crate) clusters: Vec<Cluster>,
    pub(crate) glyphs: Vec<Glyph>,
    pub(crate) paragraphs: Vec<BidiParagraph>,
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
}

/// A shaped paragraph that layout breaks into lines at any width: shaping
/// does not depend on the line width, so measuring min-content, max-content
/// and heights for many widths shapes the text once.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ShapedText {
    pub(crate) paragraph: ShapedParagraph,
    pub(super) discretionary: Option<Box<Discretionary>>,
    /// Ascent and descent of the paragraph's primary font per em: the strut
    /// every line box encloses.
    pub(crate) strut_ascent: f32,
    pub(crate) strut_descent: f32,
}

/// The lines of a [`ShapedText`] at one line width.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LineLayout {
    pub(crate) lines: Vec<Line>,
    /// Alternate glyphs and clusters if a discretionary break was taken.
    pub(crate) paragraph: Option<Box<ShapedParagraph>>,
    /// Width of the widest line without hanging white space.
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
    pub(crate) fragments: Vec<LineFragment>,
}

impl ShapedText {
    pub(crate) fn has_discretionary_breaks(&self) -> bool {
        self.discretionary.is_some()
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
    pub(crate) lines: Vec<Line>,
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
