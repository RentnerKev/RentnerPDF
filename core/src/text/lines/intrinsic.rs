//! Min-content and max-content sizes of a paragraph.

use std::cell::RefCell;

use super::{
    Struts, can_end_after_marker, extend_line_box, lay_out, line_metrics, overflow_shape,
    visible_runs,
};
use crate::ir::OverflowWrap;
use crate::text::bidi::reorder_visual;
use crate::text::breaking::{LineBreak, Measure, TOLERANCE, greedy_lines};
use crate::text::model::{Run, ShapedParagraph, ShapedText};
use crate::text::style::ParagraphStyle;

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

pub(super) const SINGLE_LINE_UNKNOWN: u32 = 0;
pub(super) const SINGLE_LINE_INELIGIBLE: u32 = u32::MAX;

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
pub(in crate::text) fn intrinsic_sizes(
    text: &mut ShapedText,
    style: &ParagraphStyle,
) -> (f32, f32, f32) {
    let (min, width, height) = uncut_sizes(text, style);
    if let Some(ellipsis) = text.ellipsis.as_deref()
        && ellipsis.drops_lines(&text.paragraph)
    {
        let lines = lay_out(text, style, f32::INFINITY, None);
        return (min, width.max(lines.width), lines.height);
    }
    // Only a box can take that much space back.
    let has_negative = |text: &ShapedText| {
        let mut clusters = text.paragraph.clusters.iter();
        clusters.any(|cluster| cluster.advance < 0.0)
    };
    let width = if text.edges.is_some() && has_negative(text) {
        width.max(widest_start(&text.paragraph, style))
    } else {
        width
    };
    (min, width, height)
}

/// The width at which no line wraps before a negative margin on it makes it
/// narrower again.
fn widest_start(paragraph: &ShapedParagraph, style: &ParagraphStyle) -> f32 {
    let indent = style.text_indent.resolve(f32::INFINITY);
    let measure = Measure::new(paragraph).indented(indent);
    let mut widest = 0.0_f32;
    for line in greedy_lines(&measure, f32::INFINITY).map(LineBreak::clusters) {
        for end in line.start + 1..line.end {
            if measure.clusters[end].break_before() {
                widest = widest.max(measure.line_width(line.start, end));
            }
        }
    }
    widest
}

/// Intrinsic widths and max-content height computed with the same advances,
/// also populating `text.single_line_hint` so [`super::single_line_layout`] avoids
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
    // The narrowest box has a line for the marker and one for the first word.
    let (first_indent, marker) = if can_end_after_marker(text, style) {
        (0.0, indent)
    } else {
        (indent, 0.0)
    };
    let minimum = |measure: &Measure<'_>| {
        greedy_lines(measure, 0.0)
            .map(|line| measure.broken_line_width(&line))
            .fold(marker, f32::max)
    };
    let alternate_min = if emergency_wrap {
        overflow_shape(text, 0.0)
            .as_deref()
            .map_or(f32::INFINITY, |shape| {
                minimum(&Measure::with_discretionary(shape, None, true).indented(first_indent))
            })
    } else {
        f32::INFINITY
    };
    if !rtl
        && style.text_indent.is_zero()
        && text.marker_below.is_none()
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
        minimum(&Measure::with_discretionary(shaped, None, true).indented(first_indent))
    } else if let Some(discretionary) = text.discretionary.as_deref() {
        minimum(
            &Measure::with_discretionary(shaped, Some(discretionary), false).indented(first_indent),
        )
    } else if first_indent == indent {
        minimum(&original)
    } else {
        minimum(&Measure::new(shaped).indented(first_indent))
    };

    let (mut width, mut height) = (0.0_f32, 0.0);
    let mut fragments = if rtl {
        VISUAL_WIDTHS.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
    } else {
        Vec::new()
    };
    let struts = Struts::new(text, strut);
    for (index, line) in greedy_lines(&original, f32::INFINITY)
        .map(LineBreak::clusters)
        .enumerate()
    {
        let visible_end = original.visible_end(line.start, line.end);
        let mut line_box = struts.of_line(index);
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
