//! The fast path for paragraphs that fit on one line.

use super::intrinsic::{SINGLE_LINE_INELIGIBLE, SINGLE_LINE_UNKNOWN};
use super::{align, alignment_width, extend_line_box, line_metrics};
use crate::text::breaking::TOLERANCE;
use crate::text::justify::Spacing;
use crate::text::model::{Line, LineFragment, LineLayout, ShapedText, SmallOne};
use crate::text::style::{ParagraphStyle, TextWrapStyle};

/// Fast single-line layout for a non-wrapping, single-run LTR paragraph whose
/// precomputed `max_content` already fits within `max_width`: skips `Measure`
/// prefix sums, thread-local borrows and line breaking while producing the
/// exact same `LineLayout` as [`super::lay_out`].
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
        || text.marker_below.is_some()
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
