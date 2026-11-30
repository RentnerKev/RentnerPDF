//! Line assembly: visual order per line (UAX #9 L2), alignment and line boxes.
//!
//! Line boxes follow CSS 2.1 §10.8.1: every font on a line gets half-leading
//! `(line-height − (ascent + descent)) / 2` above and below, and the line box
//! encloses those boxes and the strut (the primary font of the paragraph). With
//! one font, every line is exactly `line-height` tall.

use std::ops::Range;

use super::breaking::{Measure, break_lines};
use super::model::{Line, LineFragment, LineLayout, ShapedParagraph, ShapedText};
use super::style::{ParagraphStyle, TextAlign};

/// Breaks `text` into lines of at most `max_width` and aligns them. Only
/// `font_size`, `line_height` and `text_align` of `style` matter here; the
/// rest went into shaping.
pub(crate) fn lay_out(text: &ShapedText, style: &ParagraphStyle, max_width: f32) -> LineLayout {
    let shaped = &text.paragraph;
    let measure = Measure::new(&shaped.clusters);
    let line_height = style.line_height.resolve(style.font_size);
    let strut = half_leading_box(
        text.strut_ascent * style.font_size,
        text.strut_descent * style.font_size,
        line_height,
    );
    let mut lines: Vec<Line> = break_lines(shaped, max_width)
        .into_iter()
        .map(|clusters| assemble(shaped, &measure, clusters, strut, line_height))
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

/// Space above and below the baseline that a font occupies on a line.
fn half_leading_box(ascent: f32, descent: f32, line_height: f32) -> (f32, f32) {
    let half_leading = (line_height - (ascent + descent)) / 2.0;
    (ascent + half_leading, descent + half_leading)
}

fn assemble(
    paragraph: &ShapedParagraph,
    measure: &Measure,
    clusters: Range<usize>,
    strut: (f32, f32),
    line_height: f32,
) -> Line {
    let visible_end = measure.visible_end(clusters.start, clusters.end);
    // Split the visible clusters into run fragments, in logical order.
    let mut fragments = Vec::new();
    let mut index = clusters.start;
    while index < visible_end {
        let run_index = paragraph.clusters[index].run;
        let end = paragraph.runs[run_index].clusters.end.min(visible_end);
        fragments.push(LineFragment {
            run: run_index,
            clusters: index..end,
            x: 0.0,
            // Spaces between words count; only the line end trims them.
            width: measure.advance(index, end),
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
        fragments: visual,
    }
}

/// UAX #9 rule L2: from the highest level down to the lowest odd level,
/// reverse every maximal sequence at that level or higher. Returns the
/// fragment indices in visual order.
fn visual_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let (Some(&highest), Some(&lowest)) = (levels.iter().max(), levels.iter().min()) else {
        return order;
    };
    let lowest_odd = lowest | 1;
    let mut level = highest;
    while level >= lowest_odd {
        let mut start = 0;
        while start < order.len() {
            if levels[order[start]] < level {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < order.len() && levels[order[end]] >= level {
                end += 1;
            }
            order[start..end].reverse();
            start = end;
        }
        level -= 1;
    }
    order
}

/// Left edge of a line's content within `box_width`. An overflowing line is
/// start-aligned (CSS Text 3, §6.1).
fn align(align: TextAlign, rtl: bool, box_width: f32, width: f32) -> f32 {
    let free = box_width - width;
    if free <= 0.0 {
        return if rtl { free } else { 0.0 };
    }
    match (align, rtl) {
        (TextAlign::Left, _) | (TextAlign::Start, false) | (TextAlign::End, true) => 0.0,
        (TextAlign::Right, _) | (TextAlign::Start, true) | (TextAlign::End, false) => free,
        (TextAlign::Center, _) => free / 2.0,
    }
}

/// Width of the widest line when breaking at `max_width`, without
/// assembling the lines: `0.0` gives the min-content width (the widest
/// unbreakable segment), infinity the max-content width.
pub(crate) fn widest_line(text: &ShapedText, max_width: f32) -> f32 {
    let shaped = &text.paragraph;
    let measure = Measure::new(&shaped.clusters);
    break_lines(shaped, max_width)
        .into_iter()
        .map(|clusters| measure.width(clusters.start, clusters.end))
        .fold(0.0, f32::max)
}
