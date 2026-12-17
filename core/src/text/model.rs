//! The paragraph model: RentnerPDF's own representation of shaped and broken
//! text. No third-party type appears here (D-04), so the shaping front end
//! can change without touching line breaking, layout or the PDF writer.

use std::ops::{Deref, DerefMut, Range};
use std::sync::Arc;

use super::analysis::{BidiParagraph, ScriptTag};
use super::breaking::TOLERANCE;
use super::discretionary::Discretionary;
use super::fonts::{FontId, FontInstance, Variation};
use super::justify::Spacing;
use super::truncate::Ellipsis;
use crate::ir::FontSynthesis;

/// Inline storage for collections that almost always hold zero or one element
/// (runs, bidi paragraphs, lines, and line fragments), avoiding per-leaf heap
/// allocations and frees in large documents.
#[derive(Debug, Clone, Default)]
pub(crate) enum SmallOne<T> {
    #[default]
    Empty,
    One(T),
    Many(Vec<T>),
}

impl<T> SmallOne<T> {
    #[inline]
    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::Empty => &[],
            Self::One(item) => std::slice::from_ref(item),
            Self::Many(items) => items.as_slice(),
        }
    }

    #[inline]
    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            Self::Empty => &mut [],
            Self::One(item) => std::slice::from_mut(item),
            Self::Many(items) => items.as_mut_slice(),
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, value: T) {
        match std::mem::take(self) {
            Self::Empty => *self = Self::One(value),
            Self::One(first) => *self = Self::Many(vec![first, value]),
            Self::Many(mut items) => {
                items.push(value);
                *self = Self::Many(items);
            }
        }
    }

    #[inline]
    pub(crate) fn from_slice(slice: &[T]) -> Self
    where
        T: Clone,
    {
        match slice {
            [] => Self::Empty,
            [one] => Self::One(one.clone()),
            many => Self::Many(many.to_vec()),
        }
    }

    #[inline]
    pub(crate) fn from_vec(mut items: Vec<T>) -> Self {
        match items.len() {
            0 => Self::Empty,
            1 => match items.pop() {
                Some(one) => Self::One(one),
                None => Self::Empty,
            },
            _ => Self::Many(items),
        }
    }
}

impl<T> Deref for SmallOne<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> DerefMut for SmallOne<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T: PartialEq> PartialEq for SmallOne<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq> Eq for SmallOne<T> {}

impl<T> From<Vec<T>> for SmallOne<T> {
    #[inline]
    fn from(items: Vec<T>) -> Self {
        Self::from_vec(items)
    }
}

impl<T> FromIterator<T> for SmallOne<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut iter = iter.into_iter();
        let Some(first) = iter.next() else {
            return Self::Empty;
        };
        let Some(second) = iter.next() else {
            return Self::One(first);
        };
        let (lower, _) = iter.size_hint();
        let mut items = Vec::with_capacity(2 + lower);
        items.push(first);
        items.push(second);
        items.extend(iter);
        Self::Many(items)
    }
}

impl<'a, T> IntoIterator for &'a SmallOne<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a, T> IntoIterator for &'a mut SmallOne<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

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

    #[inline(always)]
    pub(super) const fn from_u32(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    #[inline(always)]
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
    pub(super) const EMERGENCY_BEFORE: Self = Self(32);
    pub(super) const WITHIN_GRAPHEME: Self = Self(64);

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

    /// A regular wrap opportunity before this cluster from the paragraph's
    /// word-breaking or hyphenation rules. A line always ends after a
    /// forced break.
    #[must_use]
    pub fn break_before(&self) -> bool {
        self.flags.contains(ClusterFlags::BREAK_BEFORE)
    }

    /// Whether overflow wrapping may fall back to this grapheme boundary.
    pub(crate) fn emergency_before(&self) -> bool {
        self.flags.contains(ClusterFlags::EMERGENCY_BEFORE)
    }

    /// Whether this cluster continues the grapheme of the one before it.
    pub(super) fn is_within_grapheme(&self) -> bool {
        self.flags.contains(ClusterFlags::WITHIN_GRAPHEME)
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
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct OverflowShape {
    alternative: ShapedParagraph,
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
