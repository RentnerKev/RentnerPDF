//! Line assembly: visual order per line (UAX #9 L2), alignment, justification
//! and line boxes.
//!
//! Line boxes follow CSS 2.1 §10.8.1: every font on a line gets half-leading
//! `(line-height − (ascent + descent)) / 2` above and below, and the line box
//! encloses those boxes and the strut (the primary font of the paragraph). With
//! one font, every line is exactly `line-height` tall.

use std::cell::RefCell;
use std::ops::Range;

use super::bidi::reorder_visual;
use super::breaking::{LineBreak, Measure, TOLERANCE, break_balanced, break_lines, greedy_lines};
use super::justify::Spacing;
use super::model::{
    Cluster, Line, LineFragment, LineLayout, Run, ShapedParagraph, ShapedText, SmallOne,
};
use super::optimal;
use super::style::{ParagraphStyle, TextAlign, TextWrapStyle};
use super::truncate::Ellipsis;
use crate::ir::OverflowWrap;

/// Size queries need just line boundaries and height. The final layout at
/// this exact width uses those boundaries to materialize the fragments.
pub(crate) struct MeasuredLines {
    width: f32,
    pub(crate) height: f32,
    ranges: Vec<LineBreak>,
    overflow: Option<Box<ShapedParagraph>>,
    discretionary: bool,
}

impl MeasuredLines {
    pub(crate) fn matches_width(&self, width: f32) -> bool {
        self.width.to_bits() == width.to_bits()
    }
}

/// Breaks and aligns `text` at `max_width` with the supplied paragraph style.
pub(crate) fn lay_out(
    text: &ShapedText,
    style: &ParagraphStyle,
    max_width: f32,
    measured: Option<MeasuredLines>,
) -> LineLayout {
    let (overflow, measured) = match measured.filter(|value| value.matches_width(max_width)) {
        Some(value) => (value.overflow, Some((value.ranges, value.discretionary))),
        None => (overflow_shape(text, max_width), None),
    };
    let base = overflow.as_deref().unwrap_or(&text.paragraph);
    let use_discretionary = overflow.is_none() && measured.as_ref().is_none_or(|(_, used)| *used);
    let mut setup = BreakSetup::new(text, base, style, max_width, use_discretionary);
    let mut ranges =
        measured.map_or_else(|| setup.break_lines(style, max_width), |(ranges, _)| ranges);
    let BreakSetup {
        line_height,
        strut,
        justify,
        ..
    } = setup;
    let shape_measure = &setup.measure;
    let paragraph = shape_measure
        .discretionary
        .and_then(|words| words.materialize(base, &mut ranges));
    let shaped = paragraph.as_deref().unwrap_or(base);
    let indent = style.text_indent.resolve(max_width);
    let actual_measure = shape_measure
        .discretionary
        .map(|_| Measure::new(shaped).indented(indent));
    let measure = actual_measure.as_ref().unwrap_or(shape_measure);
    let count = ranges.len();
    let cuts: Vec<_> = text.ellipsis.as_deref().map_or_else(Vec::new, |ellipsis| {
        ellipsis.cuts(measure, &ranges, max_width).collect()
    });
    let mut cut_paragraph: Option<Box<ShapedParagraph>> = None;
    // The ellipsis of left-to-right and of right-to-left lines.
    let mut marks = [None, None];
    let mut lines: SmallOne<Line> = ranges
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            if let Some(ellipsis) = text.ellipsis.as_deref()
                && let Some(&Some(end)) = cuts.get(index)
            {
                let rtl = is_rtl_at(shaped, line.start());
                let cut = cut_paragraph.get_or_insert_with(|| Box::new(shaped.clone()));
                let mark = marks[usize::from(rtl)]
                    .get_or_insert_with(|| ellipsis.append_to(cut, rtl))
                    .clone();
                let line = LineBreak::new(line.start()..end, true);
                let spacing = Spacing::default();
                return assemble_until(cut, measure, line, end, mark, strut, line_height, spacing);
            }
            // The last line and lines before a forced break stay
            // start-aligned (`text-align-last: auto`).
            let last = index + 1 == count
                || line
                    .end()
                    .checked_sub(1)
                    .is_some_and(|end| shaped.clusters[end].is_hard_break());
            let spacing = if justify && !last {
                Spacing::for_line(shaped, measure, &line, max_width)
            } else {
                Spacing::default()
            };
            assemble(shaped, measure, line, strut, line_height, spacing)
        })
        .collect();

    let line_indent = |index| if index == 0 { indent } else { 0.0 };
    let widest = lines
        .iter()
        .enumerate()
        .map(|(index, line)| line.width + line_indent(index))
        .fold(0.0, f32::max);
    let box_width = alignment_width(max_width, widest);
    let mut top = 0.0;
    for (index, line) in lines.iter_mut().enumerate() {
        line.x = align(style.text_align, line, box_width, line_indent(index));
        line.top = top;
        top += line.height;
    }
    drop(actual_measure);
    drop(setup);
    LineLayout {
        lines,
        paragraph: cut_paragraph.or(paragraph).or(overflow),
        width: widest,
        height: top,
    }
}

/// What [`lay_out`] and [`measure_lines`] share to break `text` at a width.
struct BreakSetup<'a> {
    paragraph: &'a ShapedParagraph,
    measure: Measure<'a>,
    line_height: f32,
    strut: (f32, f32),
    justify: bool,
    max_lines: Option<usize>,
}

impl<'a> BreakSetup<'a> {
    fn new(
        text: &'a ShapedText,
        paragraph: &'a ShapedParagraph,
        style: &ParagraphStyle,
        max_width: f32,
        use_discretionary: bool,
    ) -> Self {
        let discretionary = text
            .discretionary
            .as_deref()
            .filter(|_| max_width.is_finite() && use_discretionary);
        let emergency_wrap = style.overflow_wrap != OverflowWrap::Normal && max_width.is_finite();
        let measure = Measure::with_discretionary(paragraph, discretionary, emergency_wrap)
            .indented(style.text_indent.resolve(max_width));
        let (line_height, strut) = line_metrics(text, style);
        let justify = style.text_align == TextAlign::Justify && max_width.is_finite();
        Self {
            paragraph,
            measure,
            line_height,
            strut,
            justify,
            max_lines: text.ellipsis.as_deref().and_then(Ellipsis::max_lines),
        }
    }

    /// The lines that stay: all of them without a limit.
    fn break_lines(&mut self, style: &ParagraphStyle, max_width: f32) -> Vec<LineBreak> {
        let mut ranges = self.break_all_lines(style, max_width);
        if let Some(max_lines) = self.max_lines {
            ranges.truncate(max_lines);
        }
        ranges
    }

    fn break_all_lines(&mut self, style: &ParagraphStyle, max_width: f32) -> Vec<LineBreak> {
        let ranges = line_ranges(
            self.paragraph,
            style.text_wrap_style,
            &self.measure,
            max_width,
            self.justify,
        );
        if self.measure.emergency_wrap && self.measure.discretionary.is_some() {
            let widest = |measure: &Measure<'_>, lines: &[LineBreak]| {
                lines
                    .iter()
                    .map(|line| measure.broken_line_width(line))
                    .fold(0.0, f32::max)
            };
            let width = widest(&self.measure, &ranges);
            if width > max_width + TOLERANCE {
                // Discretionary hyphenation coalesces parts of a word. When
                // those parts still overflow, retry with its real boundaries.
                let fallback = Measure::with_discretionary(self.paragraph, None, true)
                    .indented(style.text_indent.resolve(max_width));
                let alternate = line_ranges(
                    self.paragraph,
                    style.text_wrap_style,
                    &fallback,
                    max_width,
                    self.justify,
                );
                if widest(&fallback, &alternate) < width {
                    self.measure = fallback;
                    return alternate;
                }
            }
        }
        ranges
    }
}

fn overflow_shape(text: &ShapedText, width: f32) -> Option<Box<ShapedParagraph>> {
    text.overflow.as_deref()?.at_width(&text.paragraph, width)
}

// Only mixed-direction intrinsic sizing needs a scratch vector of fragments.
const MAX_REUSABLE_WIDTHS: usize = 1024;
thread_local! {
    static VISUAL_WIDTHS: RefCell<Vec<(u8, f32)>> = const { RefCell::new(Vec::new()) };
}

/// A boundary with the `f64` prefix sum that [`Measure`] keeps for it.
#[derive(Clone, Copy, Default)]
struct ContentBoundary {
    end: usize,
    advance: f64,
}

impl ContentBoundary {
    fn width_after(self, start: Self) -> f32 {
        if self.end > start.end {
            (self.advance - start.advance) as f32
        } else {
            0.0
        }
    }
}

#[derive(Default)]
struct MinContent {
    start: ContentBoundary,
    fit: Option<(ContentBoundary, f32)>,
    widest: f32,
}

impl MinContent {
    fn opportunity(&mut self, end: ContentBoundary, visible: ContentBoundary, forced: bool) {
        let mut width = visible.width_after(self.start);
        if width > TOLERANCE
            && let Some((fit, fitted_width)) = self.fit.take()
        {
            // With no hyphen, every earlier opportunity fit. Restart at the
            // latest one and reconsider this same boundary for the next line.
            self.widest = self.widest.max(fitted_width);
            self.start = fit;
            width = visible.width_after(self.start);
        }
        if forced || width > TOLERANCE {
            self.widest = self.widest.max(width);
            self.start = end;
            self.fit = None;
        } else {
            self.fit = Some((end, width));
        }
    }
}

const SINGLE_LINE_UNKNOWN: u32 = 0;
const SINGLE_LINE_INELIGIBLE: u32 = u32::MAX;

fn intrinsic_streamed(
    paragraph: &ShapedParagraph,
    strut: (f32, f32),
    line_height: f32,
    emergency_wrap: bool,
) -> Option<(f32, f32, f32, u32)> {
    let mut minimum = MinContent::default();
    let mut visible = ContentBoundary::default();
    // The same `f64` prefix sums as `Measure`, so widths match bit for bit.
    let mut advance = 0.0_f64;
    let (mut width, mut height) = (0.0_f32, 0.0);
    let mut run = None;
    let mut fragment_start = 0.0;
    let mut preceding_fragments = 0.0;
    let mut line_width = 0.0;
    let mut line_box = strut;
    let mut visible_box = strut;
    let mut has_neg_or_hard_break = false;
    for (index, cluster) in paragraph.clusters.iter().enumerate() {
        if run != Some(cluster.run()) {
            if run.is_some() {
                preceding_fragments += ((advance - fragment_start) as f32) + 0.0;
            }
            fragment_start = advance;
            run = Some(cluster.run());
            line_box = extend_line_box(line_box, &paragraph.runs[cluster.run()], line_height);
        }
        if cluster.advance < 0.0 || cluster.is_hard_break() {
            has_neg_or_hard_break = true;
        }
        advance += f64::from(cluster.advance);
        // The general breaker also defines behavior for extreme inputs whose
        // prefix overflows `f32`. Keep that path for them.
        if !(advance as f32).is_finite() {
            return None;
        }
        let end = ContentBoundary {
            end: index + 1,
            advance,
        };
        if !cluster.is_hanging() {
            visible = end;
            visible_box = line_box;
            line_width = preceding_fragments + (((advance - fragment_start) as f32) + 0.0);
        }
        let next = paragraph.clusters.get(end.end);
        let forced = cluster.is_hard_break() || next.is_none();
        if forced
            || next.is_some_and(|cluster| {
                cluster.break_before() || (emergency_wrap && cluster.emergency_before())
            })
        {
            minimum.opportunity(end, visible, forced);
        }
        if forced {
            width = width.max(line_width);
            height += visible_box.0 + visible_box.1;
            run = None;
            preceding_fragments = 0.0;
            line_width = 0.0;
            line_box = strut;
            visible_box = strut;
        }
    }
    let hint = if !has_neg_or_hard_break
        && paragraph.runs.len() == 1
        && matches!(paragraph.paragraphs.as_slice(), [bidi] if bidi.level % 2 == 0)
        && let Ok(v) = u32::try_from(visible.end)
        && v < SINGLE_LINE_INELIGIBLE - 1
    {
        v + 1
    } else {
        SINGLE_LINE_INELIGIBLE
    };
    Some((minimum.widest, width, height, hint))
}

/// Min-content width, max-content width and max-content height.
pub(super) fn intrinsic_sizes(text: &mut ShapedText, style: &ParagraphStyle) -> (f32, f32, f32) {
    let (min, width, height) = uncut_sizes(text, style);
    if let Some(ellipsis) = text.ellipsis.as_deref()
        && ellipsis.drops_lines(&text.paragraph)
    {
        let lines = lay_out(text, style, f32::INFINITY, None);
        return (min, width.max(lines.width), lines.height);
    }
    (min, width, height)
}

/// Intrinsic widths and max-content height computed with the same advances,
/// also populating `text.single_line_hint` so [`single_line_layout`] avoids
/// rescanning clusters.
fn uncut_sizes(text: &mut ShapedText, style: &ParagraphStyle) -> (f32, f32, f32) {
    let shaped = &text.paragraph;
    let (line_height, strut) = line_metrics(text, style);
    let rtl = shaped.runs.iter().any(Run::is_rtl);
    // Break-word uses the same fallback during layout, but it does not
    // contribute those opportunities to the minimum content width.
    let emergency_wrap = style.overflow_wrap == OverflowWrap::Anywhere;
    // A percentage counts as zero here (CSS Text 3, §8.1).
    let indent = style.text_indent.resolve(f32::INFINITY);
    let minimum = |measure: &Measure<'_>| {
        greedy_lines(measure, 0.0)
            .map(|line| measure.broken_line_width(&line))
            .fold(0.0, f32::max)
    };
    let alternate_min = if emergency_wrap {
        overflow_shape(text, 0.0)
            .as_deref()
            .map_or(f32::INFINITY, |shape| {
                minimum(&Measure::with_discretionary(shape, None, true).indented(indent))
            })
    } else {
        f32::INFINITY
    };
    if !rtl
        && style.text_indent.is_zero()
        && text.discretionary.is_none()
        && shaped.hyphens.is_empty()
        && let Some((min, width, height, hint)) =
            intrinsic_streamed(shaped, strut, line_height, emergency_wrap)
    {
        text.single_line_hint = if text.overflow.is_none() {
            hint
        } else {
            SINGLE_LINE_INELIGIBLE
        };
        return (min.min(alternate_min), width, height);
    }
    text.single_line_hint = SINGLE_LINE_INELIGIBLE;

    // Zero-width greedy lines use the same fitting rules, including hyphens
    // and trailing spaces, without keeping every unbreakable segment.
    let original = Measure::new(shaped).indented(indent);
    let min = if emergency_wrap {
        minimum(&Measure::with_discretionary(shaped, None, true).indented(indent))
    } else if let Some(discretionary) = text.discretionary.as_deref() {
        minimum(&Measure::with_discretionary(shaped, Some(discretionary), false).indented(indent))
    } else {
        minimum(&original)
    };

    let (mut width, mut height) = (0.0_f32, 0.0);
    let mut fragments = if rtl {
        VISUAL_WIDTHS.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
    } else {
        Vec::new()
    };
    for line in greedy_lines(&original, f32::INFINITY).map(LineBreak::clusters) {
        let visible_end = original.visible_end(line.start, line.end);
        let mut line_box = strut;
        let mut line_width = 0.0;
        let ranges = visible_runs(shaped, line.start..visible_end);
        // Keep visual-order rounding in mixed-direction lines without
        // allocating or positioning LineFragments for intrinsic sizing.
        let reorder = rtl
            && ranges.clone().nth(1).is_some()
            && ranges.clone().any(|(run, _)| shaped.runs[run].is_rtl());
        for (run, fragment) in ranges {
            let run = &shaped.runs[run];
            line_box = extend_line_box(line_box, run, line_height);
            let mut width = original.advance(fragment.start, fragment.end) + 0.0;
            if fragment.end == visible_end && original.is_hyphenated(line.end) {
                width += original.hyphen(line.end);
            }
            if reorder {
                fragments.push((run.level, width));
            } else {
                line_width += width;
            }
        }
        if reorder {
            reorder_visual(&mut fragments, |&(level, _)| level);
            line_width = fragments.drain(..).fold(0.0, |sum, (_, width)| sum + width);
        }
        if line.start == 0 {
            line_width += indent;
        }
        width = width.max(line_width);
        height += line_box.0 + line_box.1;
    }
    if rtl && fragments.capacity() <= MAX_REUSABLE_WIDTHS {
        VISUAL_WIDTHS.with(|slot| *slot.borrow_mut() = fragments);
    }
    (min.min(alternate_min), width, height)
}

/// Measures height without positioning glyph fragments or materializing
/// discretionary alternatives. Keep the range decision for exact-width use.
pub(super) fn measure_lines(
    text: &ShapedText,
    style: &ParagraphStyle,
    max_width: f32,
) -> MeasuredLines {
    let overflow = overflow_shape(text, max_width);
    let shaped = overflow.as_deref().unwrap_or(&text.paragraph);
    let mut setup = BreakSetup::new(text, shaped, style, max_width, overflow.is_none());
    let ranges = setup.break_lines(style, max_width);
    let BreakSetup {
        line_height, strut, ..
    } = setup;
    let measure = &setup.measure;
    let mut height = 0.0;
    let ellipsis = text.ellipsis.as_deref();
    let mut cuts = ellipsis.map(|ellipsis| ellipsis.cuts(measure, &ranges, max_width));
    for line in &ranges {
        let clusters = line.clusters();
        let cut = cuts.as_mut().and_then(Iterator::next).flatten();
        let visible_end = cut.unwrap_or_else(|| measure.visible_end(clusters.start, clusters.end));
        let (mut above, mut below) = strut;
        if cut.is_some() {
            for run in ellipsis.map_or(&[][..], Ellipsis::runs) {
                (above, below) = extend_line_box((above, below), run, line_height);
            }
        }
        let mut index = clusters.start;
        while index < visible_end {
            let run_index = measure.clusters[index].run();
            let run = &shaped.runs[run_index];
            (above, below) = extend_line_box((above, below), run, line_height);
            index = if measure.discretionary.is_some() {
                index
                    + measure.clusters[index..visible_end]
                        .partition_point(|cluster| cluster.run() == run_index)
            } else {
                run.clusters.end.min(visible_end)
            };
        }
        height += above + below;
    }
    let discretionary = measure.discretionary.is_some();
    drop(cuts);
    drop(setup);
    MeasuredLines {
        width: max_width,
        height,
        ranges,
        overflow,
        discretionary,
    }
}

fn line_ranges(
    paragraph: &ShapedParagraph,
    wrap: TextWrapStyle,
    measure: &Measure<'_>,
    max_width: f32,
    justify: bool,
) -> Vec<LineBreak> {
    match wrap {
        TextWrapStyle::Auto => break_lines(measure, max_width),
        TextWrapStyle::Balance => break_balanced(measure, max_width),
        TextWrapStyle::Pretty => {
            optimal::break_lines(paragraph, measure, max_width, &optimal::Options { justify })
        }
    }
}

/// All of `text` as one line, trailing spaces included, at `x = 0`: SVG
/// text, which positions its pieces itself and keeps the spaces between
/// them.
pub(crate) fn unbroken(text: &ShapedText, style: &ParagraphStyle) -> Line {
    let shaped = &text.paragraph;
    let measure = Measure::new(shaped);
    let (line_height, strut) = line_metrics(text, style);
    let end = shaped.clusters.len();
    assemble_until(
        shaped,
        &measure,
        LineBreak::regular(0..end),
        end,
        0..0,
        strut,
        line_height,
        Spacing::default(),
    )
}

/// The resolved line height of `style` and the box of the strut on it.
fn line_metrics(text: &ShapedText, style: &ParagraphStyle) -> (f32, (f32, f32)) {
    let line_height = style.line_height.resolve(style.font_size);
    let strut = half_leading_box(
        text.strut_ascent * style.font_size,
        text.strut_descent * style.font_size,
        line_height,
    );
    (line_height, strut)
}

/// Space above and below the baseline that a font occupies on a line.
fn half_leading_box(ascent: f32, descent: f32, line_height: f32) -> (f32, f32) {
    let half_leading = (line_height - (ascent + descent)) / 2.0;
    (ascent + half_leading, descent + half_leading)
}

fn extend_line_box((above, below): (f32, f32), run: &Run, line_height: f32) -> (f32, f32) {
    let (run_above, run_below) = half_leading_box(
        run.ascent,
        run.descent,
        run.line_height().unwrap_or(line_height),
    );
    (above.max(run_above), below.max(run_below))
}

fn visible_runs(
    paragraph: &ShapedParagraph,
    mut clusters: Range<usize>,
) -> impl Iterator<Item = (usize, Range<usize>)> + Clone + '_ {
    std::iter::from_fn(move || {
        if clusters.is_empty() {
            return None;
        }
        let run = paragraph.clusters[clusters.start].run();
        let end = paragraph.runs[run].clusters.end.min(clusters.end);
        let range = clusters.start..end;
        clusters.start = end;
        Some((run, range))
    })
}

/// One line: its fragments in visual order and its box. `spacing` is the
/// extra space after every word separator of a justified line.
fn assemble(
    paragraph: &ShapedParagraph,
    measure: &Measure<'_>,
    line: LineBreak,
    strut: (f32, f32),
    line_height: f32,
    spacing: Spacing,
) -> Line {
    let visible_end = measure.visible_end(line.start(), line.end());
    assemble_until(
        paragraph,
        measure,
        line,
        visible_end,
        0..0,
        strut,
        line_height,
        spacing,
    )
}

/// [`assemble`] with the clusters from `visible_end` on left out and the
/// clusters `ellipsis`, which `measure` does not know, in their place.
#[allow(clippy::too_many_arguments)]
fn assemble_until(
    paragraph: &ShapedParagraph,
    measure: &Measure<'_>,
    line: LineBreak,
    visible_end: usize,
    ellipsis: Range<usize>,
    strut: (f32, f32),
    line_height: f32,
    spacing: Spacing,
) -> Line {
    let clusters = line.clusters();
    let hyphenated = !line.is_emergency() && measure.is_hyphenated(clusters.end);
    // Split the visible clusters into run fragments, in logical order.
    let mut fragments = SmallOne::Empty;
    for (run, range) in visible_runs(paragraph, clusters.start..visible_end) {
        // Spaces between words count; only the line end trims them.
        let mut width = measure.advance(range.start, range.end)
            + spacing.extra_for_range(paragraph, range.clone(), visible_end);
        if hyphenated && range.end == visible_end {
            width += measure.hyphen(clusters.end);
        }
        fragments.push(LineFragment {
            run,
            clusters: range,
            x: 0.0,
            width,
        });
    }
    for (run, range) in visible_runs(paragraph, ellipsis) {
        let advances = paragraph.clusters[range.clone()]
            .iter()
            .map(Cluster::advance);
        fragments.push(LineFragment {
            run,
            width: advances.sum(),
            clusters: range,
            x: 0.0,
        });
    }
    let width = if fragments.len() < 2 {
        0.0 + fragments.first().map_or(0.0, |fragment| fragment.width)
    } else {
        reorder_visual(&mut fragments, |fragment| {
            paragraph.runs[fragment.run].level
        });
        let mut x = 0.0;
        for fragment in &mut fragments {
            fragment.x = x;
            x += fragment.width;
        }
        x
    };

    let (mut above, mut below) = strut;
    for fragment in &fragments {
        let run = &paragraph.runs[fragment.run];
        (above, below) = extend_line_box((above, below), run, line_height);
    }
    let text_start = paragraph
        .clusters
        .get(clusters.start)
        .map_or(0, |cluster| cluster.text().start);
    let text_end = clusters
        .end
        .checked_sub(1)
        .and_then(|last| paragraph.clusters.get(last))
        .map_or(text_start, |cluster| cluster.text().end);
    let rtl = is_rtl_at(paragraph, clusters.start);
    Line {
        clusters,
        text: text_start..text_end,
        x: 0.0,
        width,
        top: 0.0,
        height: above + below,
        baseline: above,
        rtl,
        hyphenated,
        spacing,
        fragments,
    }
}

/// Whether the line that starts at `cluster` is in a right-to-left paragraph.
fn is_rtl_at(paragraph: &ShapedParagraph, cluster: usize) -> bool {
    let start = paragraph
        .clusters
        .get(cluster)
        .map_or(0, |cluster| cluster.text().start);
    let index = paragraph
        .paragraphs
        .partition_point(|bidi| bidi.text.end <= start);
    paragraph
        .paragraphs
        .get(index)
        .is_some_and(|bidi| bidi.text.contains(&start) && bidi.level % 2 == 1)
}

/// The width lines align within: `max_width`, or without a line width the
/// widest line.
fn alignment_width(max_width: f32, widest: f32) -> f32 {
    if max_width.is_finite() {
        max_width
    } else {
        widest
    }
}

/// Left edge of a line's content within `box_width`, less the `indent` at
/// the side the line starts at. An overflowing line is start-aligned (CSS
/// Text 3, §6.1); so are the lines of justified text that are not stretched.
fn align(align: TextAlign, line: &Line, box_width: f32, indent: f32) -> f32 {
    let free = box_width - indent - line.width;
    let left = if line.rtl { 0.0 } else { indent };
    if free <= 0.0 {
        return if line.rtl { free } else { left };
    }
    let offset = match (align, line.rtl) {
        (TextAlign::Left, _)
        | (TextAlign::Start | TextAlign::Justify, false)
        | (TextAlign::End, true) => 0.0,
        (TextAlign::Right, _)
        | (TextAlign::Start | TextAlign::Justify, true)
        | (TextAlign::End, false) => free,
        (TextAlign::Center, _) => free / 2.0,
    };
    left + offset
}

/// Fast single-line layout for a non-wrapping, single-run LTR paragraph whose
/// precomputed `max_content` already fits within `max_width`: skips `Measure`
/// prefix sums, thread-local borrows and line breaking while producing the
/// exact same `LineLayout` as [`lay_out`].
pub(crate) fn single_line_layout(
    text: &ShapedText,
    style: &ParagraphStyle,
    max_width: f32,
    max_content: f32,
) -> Option<LineLayout> {
    let shaped = &text.paragraph;
    if shaped.clusters.is_empty() {
        return Some(LineLayout::default());
    }
    if style.text_wrap_style == TextWrapStyle::Pretty
        || !style.text_indent.is_zero()
        || !max_content.is_finite()
        || max_content > max_width + TOLERANCE
    {
        return None;
    }
    let clusters = &shaped.clusters;
    let (run, visible_end) = match text.single_line_hint {
        SINGLE_LINE_INELIGIBLE => return None,
        SINGLE_LINE_UNKNOWN => {
            if text.discretionary.is_some() || text.overflow.is_some() || !shaped.hyphens.is_empty()
            {
                return None;
            }
            let [run] = shaped.runs.as_slice() else {
                return None;
            };
            let [bidi] = shaped.paragraphs.as_slice() else {
                return None;
            };
            if run.is_rtl() || bidi.level % 2 != 0 {
                return None;
            }
            if clusters
                .iter()
                .any(|cluster| cluster.advance < 0.0 || cluster.is_hard_break())
            {
                return None;
            }
            let mut visible_end = clusters.len();
            while visible_end > 0 && clusters[visible_end - 1].is_hanging() {
                visible_end -= 1;
            }
            (run, visible_end)
        }
        encoded => {
            let [run] = shaped.runs.as_slice() else {
                return None;
            };
            (run, (encoded - 1) as usize)
        }
    };
    let (line_height, strut) = line_metrics(text, style);
    let (width, (above, below), fragments) = if visible_end > 0 {
        let width = 0.0 + max_content;
        (
            width,
            extend_line_box(strut, run, line_height),
            SmallOne::One(LineFragment {
                run: 0,
                clusters: 0..visible_end,
                x: 0.0,
                width,
            }),
        )
    } else {
        (0.0, strut, SmallOne::Empty)
    };
    let text_start = clusters[0].text().start;
    let text_end = clusters[clusters.len() - 1].text().end;
    let height = above + below;
    let mut line = Line {
        clusters: 0..clusters.len(),
        text: text_start..text_end,
        x: 0.0,
        width,
        top: 0.0,
        height,
        baseline: above,
        rtl: false,
        hyphenated: false,
        spacing: Spacing::default(),
        fragments,
    };
    let box_width = alignment_width(max_width, width);
    line.x = align(style.text_align, &line, box_width, 0.0);
    Some(LineLayout {
        lines: SmallOne::One(line),
        paragraph: None,
        width,
        height,
    })
}

impl LineLayout {
    /// Aligns a single line after its box width changes. The caller has
    /// already established that the line still contains the same clusters.
    pub(crate) fn realign_single_line(&mut self, style: &ParagraphStyle, max_width: f32) {
        if let [line] = self.lines.as_mut_slice() {
            let indent = style.text_indent.resolve(max_width);
            self.width = (line.width + indent).max(0.0);
            let box_width = alignment_width(max_width, self.width);
            line.x = align(style.text_align, line, box_width, indent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::CancelToken;
    use crate::display::Fill;
    use crate::limits::Limits;
    use crate::text::breaking::TOLERANCE;
    use crate::text::{
        DEFAULT_MAX_RUNS, FontOrigin, FontRegistry, RunCache, TextContext, Typesetter,
    };

    const BLACK: Fill = Fill {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        opacity: 1.0,
    };

    /// What a test typesetter borrows besides its fonts.
    struct Render {
        limits: Limits,
        cancel: CancelToken,
        runs: RunCache,
    }

    impl Render {
        fn new() -> Self {
            Self {
                limits: Limits::default(),
                cancel: CancelToken::new(),
                runs: RunCache::new(DEFAULT_MAX_RUNS),
            }
        }

        fn typesetter<'a>(&'a self, fonts: &'a FontRegistry) -> Typesetter<'a> {
            Typesetter::new(TextContext {
                fonts,
                runs: &self.runs,
                limits: &self.limits,
                cancel: &self.cancel,
                progress: &crate::progress::NO_PROGRESS,
                hyphenation: None,
            })
        }
    }

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "bundled font fixtures and test inputs are valid"
    )]
    fn justified_han_gaps_position_glyphs_across_fallback_runs() -> Result<(), crate::Error> {
        let mut fonts = FontRegistry::default();
        for font in [
            include_bytes!("../../../fixtures/fonts/NotoSansSC-Subset.otf").as_slice(),
            include_bytes!("../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
        ] {
            fonts.register(font.to_vec(), FontOrigin::User).unwrap();
        }
        let render = Render::new();
        let mut typesetter = render.typesetter(&fonts);
        let style = ParagraphStyle {
            max_width: 52.0,
            ..ParagraphStyle::default()
        };
        let text = typesetter
            .shape("中邊\u{e0101}文，中文中文", &style, None)
            .unwrap();
        let glyph_runs = |text_align| {
            let layout = text.lines(&ParagraphStyle {
                text_align,
                ..style.clone()
            });
            let line = &layout.lines[0];
            assert_eq!(&text.paragraph.text[line.text()], "中邊\u{e0101}文，");
            text.paragraph.glyph_runs(line, 0.0, 0.0, BLACK)
        };
        let natural = glyph_runs(TextAlign::Start)?;
        let expanded = glyph_runs(TextAlign::Justify)?;
        assert_eq!(
            expanded
                .iter()
                .map(|run| run.text.as_str())
                .collect::<Vec<_>>(),
            ["中", "邊\u{e0101}", "文，"]
        );
        assert_eq!(natural.len(), expanded.len());
        // The two gaps bridge fallback runs. No extra advance belongs to
        // the comma, and the preceding ideograph and comma stay together.
        let natural_width: f32 = natural
            .iter()
            .map(|run| run.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * run.size)
            .sum();
        let gap = (style.max_width - natural_width) / 2.0;
        assert!(gap > TOLERANCE);
        for ((base, wide), (offset, added_advance)) in
            natural
                .iter()
                .zip(&expanded)
                .zip([(0.0, gap), (gap, gap), (2.0 * gap, 0.0)])
        {
            assert_eq!(base.glyphs.len(), wide.glyphs.len());
            assert!((wide.x - base.x - offset).abs() < TOLERANCE);
            for (index, (base, wide_glyph)) in base.glyphs.iter().zip(&wide.glyphs).enumerate() {
                let added = if index + 1 == wide.glyphs.len() {
                    added_advance
                } else {
                    0.0
                };
                assert_eq!(base.id, wide_glyph.id);
                assert_eq!(base.text(), wide_glyph.text());
                assert_eq!(base.x_offset, wide_glyph.x_offset);
                assert_eq!(base.y_offset, wide_glyph.y_offset);
                assert!(
                    ((wide_glyph.advance - base.advance) * wide.size - added).abs() < TOLERANCE
                );
            }
        }
        Ok(())
    }

    #[cfg(feature = "line-break-dictionaries")]
    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "bundled font fixture and test inputs are valid"
    )]
    fn thai_justification_adds_advance_only_before_eligible_clusters() -> Result<(), crate::Error> {
        let mut fonts = FontRegistry::default();
        fonts
            .register(
                include_bytes!("../../../fixtures/fonts/NotoSansThai-Regular.ttf").to_vec(),
                FontOrigin::Default,
            )
            .unwrap();
        let render = Render::new();
        let mut typesetter = render.typesetter(&fonts);
        let mut style = ParagraphStyle {
            language: Some("th".to_owned()),
            ..ParagraphStyle::default()
        };
        let first = "ภาษาไทยไม่มี";
        let natural_width = typesetter.paragraph(first, &style).unwrap().width();
        style.max_width = natural_width + 5.0;
        let shaped = typesetter.shape("ภาษาไทยไม่มีการ", &style, None).unwrap();
        let natural = shaped.lines(&style);
        style.text_align = TextAlign::Justify;
        let expanded = shaped.lines(&style);
        let line = &expanded.lines[0];
        assert_eq!(&shaped.paragraph.text[line.text()], first);
        assert_eq!(line.text(), natural.lines[0].text());
        assert_eq!(line.word_spacing(), 0.0);
        assert!((line.width() - style.max_width).abs() < TOLERANCE);

        let paint = |line: &Line| {
            Ok::<_, crate::Error>(
                shaped
                    .paragraph
                    .glyph_runs(line, 0.0, 0.0, BLACK)?
                    .pop()
                    .unwrap(),
            )
        };
        let base = paint(&natural.lines[0])?;
        let wide = paint(line)?;
        assert_eq!(base.x, wide.x);
        assert_eq!(base.glyphs.len(), wide.glyphs.len());
        let positions = ["ภาษา".len(), "ภาษาไทย".len()];
        let extra = (style.max_width - natural.lines[0].width()) / positions.len() as f32;
        for (index, (base, wide_glyph)) in base.glyphs.iter().zip(&wide.glyphs).enumerate() {
            assert_eq!(base.id, wide_glyph.id);
            assert_eq!(base.text(), wide_glyph.text());
            assert_eq!(base.x_offset, wide_glyph.x_offset);
            assert_eq!(base.y_offset, wide_glyph.y_offset);
            let added = if wide.glyphs.get(index + 1).is_some_and(|next| {
                next.text().start == wide_glyph.text().end && positions.contains(&next.text().start)
            }) {
                extra
            } else {
                0.0
            };
            assert!(((wide_glyph.advance - base.advance) * wide.size - added).abs() < TOLERANCE);
        }
        Ok(())
    }

    #[test]
    fn line_widths_stay_exact_late_in_very_long_paragraphs() {
        use crate::text::FontId;
        use crate::text::fonts::Variation;
        use crate::text::model::{Cluster, ClusterFlags};

        // 100,000 words of 100.3 pt reach 10^7 pt, where neighbouring `f32`
        // values are 1 pt apart: a running `f32` sum over the paragraph
        // loses about 0.3 pt per word there.
        const WORDS: usize = 100_000;
        const ADVANCE: f32 = 100.3;
        let clusters = (0..WORDS)
            .map(|index| {
                let flags = ClusterFlags::default().with(ClusterFlags::BREAK_BEFORE, index > 0);
                Cluster::new(index..index + 1, 0..0, 0, ADVANCE, flags)
            })
            .collect();
        let paragraph = ShapedParagraph {
            text: "x".repeat(WORDS),
            runs: SmallOne::One(Run::new(
                FontId::from_index(0),
                Variation::default(),
                crate::ir::FontSynthesis::None,
                1.0,
                None,
                None,
                0,
                *b"Latn",
                0..WORDS,
                0.8,
                0.2,
            )),
            clusters,
            ..ShapedParagraph::default()
        };
        let mut text = ShapedText {
            paragraph,
            ..ShapedText::default()
        };
        let style = ParagraphStyle {
            text_align: TextAlign::Right,
            ..ParagraphStyle::default()
        };
        let max_width = 10.5 * ADVANCE;
        let layout = lay_out(&text, &style, max_width, None);
        assert_eq!(layout.lines.len(), WORDS / 10);
        for line in &layout.lines {
            // Painting places the glyphs by their advances from the line start.
            let drawn = text.paragraph.clusters[line.clusters.clone()]
                .iter()
                .fold(0.0_f32, |x, cluster| x + cluster.advance());
            assert!(
                (line.width - drawn).abs() < TOLERANCE,
                "{:?}: {} instead of {drawn}",
                line.clusters,
                line.width
            );
            assert!((line.x + drawn - max_width).abs() < TOLERANCE);
        }
        let (_, max_content, _) = intrinsic_sizes(&mut text, &style);
        let unbroken = lay_out(&text, &style, f32::INFINITY, None);
        assert_eq!(max_content.to_bits(), unbroken.width.to_bits());
    }

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "bundled font fixtures and test inputs are valid"
    )]
    fn measured_height_matches_layout() {
        let mut fonts = FontRegistry::default();
        fonts
            .register(
                include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
                FontOrigin::Default,
            )
            .unwrap();
        fonts
            .register(
                include_bytes!("../../../fixtures/fonts/NotoNaskhArabic-Regular.ttf").to_vec(),
                FontOrigin::User,
            )
            .unwrap();
        let render = Render::new();
        let mut typesetter = render.typesetter(&fonts);
        for wrap in [
            TextWrapStyle::Auto,
            TextWrapStyle::Balance,
            TextWrapStyle::Pretty,
        ] {
            let style = ParagraphStyle {
                text_align: TextAlign::Justify,
                text_wrap_style: wrap,
                hyphens: crate::text::Hyphens::Auto,
                language: Some("en".to_owned()),
                ..ParagraphStyle::default()
            };
            for input in [
                "",
                "\n\n",
                "word مرحبا hy\u{AD}phen\n\nمرحبا space tail  \n",
                "office\nof\u{AD}fice",
                "Latin Bär\n\n1\u{00a0}2 \u{2002}\nGamma",
            ] {
                let mut shaped = typesetter.shape(input, &style, None).unwrap();
                for width in [0.0, 25.0, 50.0, 100.0, f32::INFINITY] {
                    let layout = shaped.lines_at(&style, width, None);
                    let measured = shaped.measure_lines(&style, width);
                    assert_eq!(measured.height.to_bits(), layout.height.to_bits());
                    assert_eq!(shaped.lines_at(&style, width, Some(measured)), layout);
                    let stale = shaped.measure_lines(&style, width + 1.0);
                    assert_eq!(shaped.lines_at(&style, width, Some(stale)), layout);
                }
                let (minimum, width, height) = shaped.intrinsic_sizes(&style);
                let measure = Measure::with_discretionary(
                    &shaped.paragraph,
                    shaped.discretionary.as_deref(),
                    false,
                );
                let expected_minimum = break_lines(&measure, 0.0)
                    .into_iter()
                    .map(|line| measure.broken_line_width(&line))
                    .fold(0.0, f32::max);
                assert_eq!(minimum.to_bits(), expected_minimum.to_bits());
                let layout = shaped.lines_at(&style, f32::INFINITY, None);
                assert_eq!(width.to_bits(), layout.width.to_bits());
                assert_eq!(height.to_bits(), layout.height.to_bits());
                if input.starts_with("office") {
                    assert!((minimum - shaped.lines_at(&style, 0.0, None).width).abs() < TOLERANCE);
                    assert!(minimum < width);
                    assert!(shaped.lines_at(&style, 25.0, None).paragraph.is_some());
                    assert!(layout.paragraph.is_none());
                }
            }
        }
        for (size, spacing) in [(0.0004, 0.0), (1.0, -0.3), (12.0, f32::MAX)] {
            let style = ParagraphStyle {
                font_size: size,
                letter_spacing: spacing,
                ..ParagraphStyle::default()
            };
            let mut shaped = typesetter
                .shape("w i f wide \u{2002}\n\n w w f", &style, None)
                .unwrap();
            let expected_minimum = {
                let measure = Measure::new(&shaped.paragraph);
                break_lines(&measure, 0.0)
                    .into_iter()
                    .map(|line| measure.broken_line_width(&line))
                    .fold(0.0, f32::max)
            };
            let (minimum, width, height) = shaped.intrinsic_sizes(&style);
            let layout = shaped.lines_at(&style, f32::INFINITY, None);
            assert_eq!(
                minimum.to_bits(),
                expected_minimum.to_bits(),
                "{size} {spacing}"
            );
            assert_eq!(width.to_bits(), layout.width.to_bits(), "{size} {spacing}");
            assert_eq!(
                height.to_bits(),
                layout.height.to_bits(),
                "{size} {spacing}"
            );
        }
    }

    #[test]
    #[allow(clippy::unwrap_used, reason = "the bundled font is valid")]
    fn upright_vertical_right_to_left_letters_paint_in_logical_order() -> Result<(), crate::Error> {
        // Meroitic hieroglyphs are upright (UAX #50) and right-to-left;
        // upright text is strong left-to-right for bidi (CSS Writing Modes
        // 4, §5.1). The font has none of them, so each draws .notdef.
        let mut fonts = FontRegistry::default();
        fonts
            .register(
                include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
                FontOrigin::User,
            )
            .unwrap();
        let render = Render::new();
        let mut typesetter = render.typesetter(&fonts);
        let style = ParagraphStyle {
            direction: crate::text::TextDirection::Ltr,
            ..ParagraphStyle::default()
        };
        let text = "\u{10980}\u{10981} \u{10982}\u{10983}";
        let (shaped, line) = typesetter.shape_vertical_line(text, &style)?;
        // Glyphs along the line, which SVG text turns downwards.
        let mut painted = Vec::new();
        for run in shaped.paragraph.glyph_runs(&line, 0.0, 0.0, BLACK)? {
            let mut pen = run.x;
            for glyph in &run.glyphs {
                painted.push((pen, run.text[glyph.text()].to_owned()));
                pen += glyph.advance * run.size;
            }
        }
        painted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let order: String = painted.into_iter().map(|(_, text)| text).collect();
        assert_eq!(order, text);
        assert!(shaped.paragraph.runs.iter().all(|run| !run.is_rtl()));
        Ok(())
    }
}
