//! Line assembly: visual order per line (UAX #9 L2), alignment, justification
//! and line boxes.
//!
//! Line boxes follow CSS 2.1 §10.8.1: every font on a line gets half-leading
//! `(line-height − (ascent + descent)) / 2` above and below, and the line box
//! encloses those boxes and the strut (the primary font of the paragraph). With
//! one font, every line is exactly `line-height` tall.

use std::ops::Range;

use super::bidi::visual_order;
use super::breaking::{Measure, break_balanced, break_lines};
use super::justify;
use super::model::{Line, LineFragment, LineLayout, ShapedParagraph, ShapedText};
use super::optimal;
use super::style::{ParagraphStyle, TextAlign, TextWrapStyle};

/// Breaks `text` into lines of at most `max_width` and aligns them. Only
/// `font_size`, `line_height`, `text_align` and `text_wrap_style` of `style`
/// matter here; the rest went into shaping.
pub(crate) fn lay_out(text: &ShapedText, style: &ParagraphStyle, max_width: f32) -> LineLayout {
    let shaped = &text.paragraph;
    let measure = Measure::new(shaped);
    let line_height = style.line_height.resolve(style.font_size);
    let strut = half_leading_box(
        text.strut_ascent * style.font_size,
        text.strut_descent * style.font_size,
        line_height,
    );
    let justify = style.text_align == TextAlign::Justify && max_width.is_finite();
    let ranges = match style.text_wrap_style {
        TextWrapStyle::Auto => break_lines(shaped, &measure, max_width),
        TextWrapStyle::Balance => break_balanced(shaped, &measure, max_width),
        TextWrapStyle::Pretty => {
            optimal::break_lines(shaped, &measure, max_width, &optimal::Options { justify })
        }
    };
    let count = ranges.len();
    let mut lines: Vec<Line> = ranges
        .into_iter()
        .enumerate()
        .map(|(index, clusters)| {
            // The last line and lines before a forced break stay
            // start-aligned (`text-align-last: auto`).
            let last = index + 1 == count
                || clusters
                    .end
                    .checked_sub(1)
                    .is_some_and(|end| shaped.clusters[end].hard_break);
            let spacing = if justify && !last {
                justify::word_spacing(shaped, &measure, &clusters, max_width)
            } else {
                0.0
            };
            assemble(shaped, &measure, clusters, strut, line_height, spacing)
        })
        .collect();

    let widest = lines.iter().map(|line| line.width).fold(0.0, f32::max);
    // Without a line width, lines align within the widest line.
    let box_width = if max_width.is_finite() {
        max_width
    } else {
        widest
    };
    let mut top = 0.0;
    for line in &mut lines {
        line.x = align(style.text_align, line.rtl, box_width, line.width);
        line.top = top;
        top += line.height;
    }
    LineLayout {
        lines,
        width: widest,
        height: top,
    }
}

/// All of `text` as one line, trailing spaces included, at `x = 0`: SVG
/// text, which positions its pieces itself and keeps the spaces between
/// them.
pub(crate) fn unbroken(text: &ShapedText, style: &ParagraphStyle) -> Line {
    let shaped = &text.paragraph;
    let measure = Measure::new(shaped);
    let line_height = style.line_height.resolve(style.font_size);
    let strut = half_leading_box(
        text.strut_ascent * style.font_size,
        text.strut_descent * style.font_size,
        line_height,
    );
    let end = shaped.clusters.len();
    assemble_until(shaped, &measure, 0..end, end, strut, line_height, 0.0)
}

/// Space above and below the baseline that a font occupies on a line.
fn half_leading_box(ascent: f32, descent: f32, line_height: f32) -> (f32, f32) {
    let half_leading = (line_height - (ascent + descent)) / 2.0;
    (ascent + half_leading, descent + half_leading)
}

/// One line: its fragments in visual order and its box. `spacing` is the
/// extra space after every word separator of a justified line.
fn assemble(
    paragraph: &ShapedParagraph,
    measure: &Measure,
    clusters: Range<usize>,
    strut: (f32, f32),
    line_height: f32,
    spacing: f32,
) -> Line {
    let visible_end = measure.visible_end(clusters.start, clusters.end);
    assemble_until(
        paragraph,
        measure,
        clusters,
        visible_end,
        strut,
        line_height,
        spacing,
    )
}

/// [`assemble`] with the clusters from `visible_end` on left out.
fn assemble_until(
    paragraph: &ShapedParagraph,
    measure: &Measure,
    clusters: Range<usize>,
    visible_end: usize,
    strut: (f32, f32),
    line_height: f32,
    spacing: f32,
) -> Line {
    let hyphenated = measure.is_hyphenated(clusters.end);
    // Split the visible clusters into run fragments, in logical order.
    let mut fragments = Vec::new();
    let mut index = clusters.start;
    while index < visible_end {
        let run_index = paragraph.clusters[index].run;
        let end = paragraph.runs[run_index].clusters.end.min(visible_end);
        // Spaces between words count; only the line end trims them.
        let mut width = measure.advance(index, end);
        if spacing > 0.0 {
            width += spacing * justify::separators(paragraph, index..end) as f32;
        }
        if hyphenated && end == visible_end {
            width += measure.hyphen(clusters.end);
        }
        fragments.push(LineFragment {
            run: run_index,
            clusters: index..end,
            x: 0.0,
            width,
        });
        index = end;
    }
    let levels: Vec<u8> = fragments
        .iter()
        .map(|fragment| paragraph.runs[fragment.run].level)
        .collect();
    let mut x = 0.0;
    let mut visual = Vec::with_capacity(fragments.len());
    for index in visual_order(&levels) {
        let mut fragment = fragments[index].clone();
        fragment.x = x;
        x += fragment.width;
        visual.push(fragment);
    }

    let (mut above, mut below) = strut;
    for fragment in &visual {
        let run = &paragraph.runs[fragment.run];
        let (run_above, run_below) = half_leading_box(run.ascent, run.descent, line_height);
        above = above.max(run_above);
        below = below.max(run_below);
    }
    let text_start = paragraph
        .clusters
        .get(clusters.start)
        .map_or(0, |cluster| cluster.text.start);
    let text_end = clusters
        .end
        .checked_sub(1)
        .and_then(|last| paragraph.clusters.get(last))
        .map_or(text_start, |cluster| cluster.text.end);
    let rtl = paragraph
        .paragraphs
        .iter()
        .find(|bidi| bidi.text.contains(&text_start))
        .is_some_and(|bidi| bidi.level % 2 == 1);
    Line {
        clusters,
        text: text_start..text_end,
        x: 0.0,
        width: x,
        top: 0.0,
        height: above + below,
        baseline: above,
        rtl,
        hyphenated,
        word_spacing: spacing,
        fragments: visual,
    }
}

/// Left edge of a line's content within `box_width`. An overflowing line is
/// start-aligned (CSS Text 3, §6.1); so are the lines of justified text that
/// are not stretched.
fn align(align: TextAlign, rtl: bool, box_width: f32, width: f32) -> f32 {
    let free = box_width - width;
    if free <= 0.0 {
        return if rtl { free } else { 0.0 };
    }
    match (align, rtl) {
        (TextAlign::Left, _)
        | (TextAlign::Start | TextAlign::Justify, false)
        | (TextAlign::End, true) => 0.0,
        (TextAlign::Right, _)
        | (TextAlign::Start | TextAlign::Justify, true)
        | (TextAlign::End, false) => free,
        (TextAlign::Center, _) => free / 2.0,
    }
}

/// Width of the widest line when breaking at `max_width`, without
/// assembling the lines: `0.0` gives the min-content width (the widest
/// unbreakable segment, hyphenated where possible), infinity the
/// max-content width. Every breaker gives the same lines at these widths.
pub(crate) fn widest_line(text: &ShapedText, max_width: f32) -> f32 {
    let shaped = &text.paragraph;
    let measure = Measure::new(shaped);
    break_lines(shaped, &measure, max_width)
        .into_iter()
        .map(|clusters| measure.line_width(clusters.start, clusters.end))
        .fold(0.0, f32::max)
}
