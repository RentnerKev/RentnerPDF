//! Line assembly: visual order per line (UAX #9 L2), alignment, justification
//! and line boxes.
//!
//! Line boxes follow CSS 2.1 §10.8.1: every font on a line gets half-leading
//! `(line-height − (ascent + descent)) / 2` above and below, and the line box
//! encloses those boxes and the strut (the primary font of the paragraph). With
//! one font, every line is exactly `line-height` tall.

mod intrinsic;
mod single;

use std::ops::Range;

use super::bidi::reorder_visual;
use super::breaking::{LineBreak, Measure, TOLERANCE, break_balanced, break_lines};
use super::discretionary::Discretionary;
use super::justify::Spacing;
use super::model::{
    Cluster, Line, LineFragment, LineLayout, Run, ShapedParagraph, ShapedText, SmallOne,
};
use super::optimal;
use super::style::{ParagraphStyle, TextAlign, TextWrapMode, TextWrapStyle};
use super::truncate::Ellipsis;
use crate::ir::OverflowWrap;
pub(super) use intrinsic::intrinsic_sizes;
pub(crate) use single::single_line_layout;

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
    let mut ranges = if let Some((ranges, _)) = measured {
        if ranges.first().is_some_and(is_marker_line) {
            setup.outdent();
        }
        ranges
    } else {
        setup.break_lines(style, max_width)
    };
    let BreakSetup {
        indent: text_indent,
        line_height,
        struts,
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
        .map(|_| Measure::new(shaped).indented(text_indent));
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
            let strut = struts.of_line(index);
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
    /// The breaks in ligatures, also where `measure` had to do without.
    discretionary: Option<&'a Discretionary>,
    /// The indent of the line with the first word.
    indent: f32,
    /// The first line can end after the marker it is indented for.
    can_end_after_marker: bool,
    line_height: f32,
    struts: Struts,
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
        let indent = style.text_indent.resolve(max_width);
        let measure =
            Measure::with_discretionary(paragraph, discretionary, emergency_wrap).indented(indent);
        let (line_height, strut) = line_metrics(text, style);
        let justify = style.text_align == TextAlign::Justify && max_width.is_finite();
        Self {
            paragraph,
            measure,
            discretionary,
            indent,
            can_end_after_marker: can_end_after_marker(text, style),
            line_height,
            struts: Struts::new(text, strut),
            justify,
            max_lines: text.ellipsis.as_deref().and_then(Ellipsis::max_lines),
        }
    }

    /// The lines that stay: all of them without a limit.
    fn break_lines(&mut self, style: &ParagraphStyle, max_width: f32) -> Vec<LineBreak> {
        let mut ranges = self.break_all_lines(style, max_width);
        if self.can_end_after_marker
            && ranges.first().is_some_and(|line| {
                line.is_emergency() || self.measure.broken_line_width(line) > max_width + TOLERANCE
            })
        {
            // The first word has more space on the next line.
            self.outdent();
            ranges = self.break_all_lines(style, max_width);
            ranges.insert(0, LineBreak::regular(0..0));
        }
        if let Some(max_lines) = self.max_lines {
            ranges.truncate(max_lines);
        }
        ranges
    }

    fn outdent(&mut self) {
        self.indent = 0.0;
        if self.measure.discretionary.is_none() && self.discretionary.is_some() {
            // The first line was too short for them. It is longer now.
            self.measure = Measure::with_discretionary(self.paragraph, self.discretionary, true);
        } else {
            self.measure.outdent();
        }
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
                let fallback =
                    Measure::with_discretionary(self.paragraph, None, true).indented(self.indent);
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

/// The least space above and below the baselines of the lines of a paragraph.
#[derive(Clone, Copy)]
struct Struts {
    first: (f32, f32),
    others: (f32, f32),
}

impl Struts {
    /// A list marker in the first line of `text` can reach further down than
    /// `strut`. The space for one that reaches further up is above the box.
    fn new(text: &ShapedText, strut: (f32, f32)) -> Self {
        let below = text.marker_below.unwrap_or(strut.1);
        Self {
            first: (strut.0, strut.1.max(below)),
            others: strut,
        }
    }

    const fn of_line(self, index: usize) -> (f32, f32) {
        if index == 0 { self.first } else { self.others }
    }
}

/// Whether the first line of `text` can end after the list marker that it is
/// indented for.
fn can_end_after_marker(text: &ShapedText, style: &ParagraphStyle) -> bool {
    text.marker_below.is_some()
        && text.ellipsis.is_none()
        && style.text_wrap_mode == TextWrapMode::Wrap
}

/// Whether `line`, the first one, has nothing but the marker.
fn is_marker_line(line: &LineBreak) -> bool {
    line.clusters().is_empty()
}

fn overflow_shape(text: &ShapedText, width: f32) -> Option<Box<ShapedParagraph>> {
    text.overflow.as_deref()?.at_width(&text.paragraph, width)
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
        line_height,
        struts,
        ..
    } = setup;
    let measure = &setup.measure;
    let mut height = 0.0;
    let ellipsis = text.ellipsis.as_deref();
    let mut cuts = ellipsis.map(|ellipsis| ellipsis.cuts(measure, &ranges, max_width));
    for (index, line) in ranges.iter().enumerate() {
        let clusters = line.clusters();
        let cut = cuts.as_mut().and_then(Iterator::next).flatten();
        let visible_end = cut.unwrap_or_else(|| measure.visible_end(clusters.start, clusters.end));
        let (mut above, mut below) = struts.of_line(index);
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

/// The baseline of a line of `text` in its own font alone.
pub(super) fn empty_baseline(text: &ShapedText, style: &ParagraphStyle) -> f32 {
    let (_, (above, _)) = line_metrics(text, style);
    above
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

#[cfg(test)]
mod tests;
