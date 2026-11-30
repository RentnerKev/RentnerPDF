//! First-fit line breaking.

use super::{BreakKind, Breakpoint, HyphenGlyphs, LineBreak, Measure, hyphen_width};
use crate::model::ShapedParagraph;

/// Breaks at the last opportunity that fits; hyphenation points count as
/// opportunities. An overlong word overflows its line.
pub fn break_greedy(
    paragraph: &ShapedParagraph,
    points: &[Breakpoint],
    hyphens: &HyphenGlyphs,
    max_width: f32,
) -> Vec<LineBreak> {
    let measure = Measure::new(paragraph);
    let end = paragraph.clusters.len();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut last_fit: Option<Breakpoint> = None;
    let mut index = 0;
    while index <= points.len() {
        let point = points.get(index).copied().unwrap_or(Breakpoint {
            cluster: end,
            kind: BreakKind::Mandatory,
        });
        if point.cluster <= start {
            index += 1;
            continue;
        }
        let width = measure.width(start, point.cluster) + hyphen_width(paragraph, hyphens, &point);
        if width > max_width
            && let Some(fit) = last_fit.take()
        {
            lines.push(LineBreak {
                start,
                end: fit.cluster,
                hyphenated: fit.kind == BreakKind::Hyphen,
            });
            start = fit.cluster;
            // Re-evaluate the same point on the new line.
            continue;
        }
        if point.kind == BreakKind::Mandatory || width > max_width {
            lines.push(LineBreak {
                start,
                end: point.cluster,
                hyphenated: point.kind == BreakKind::Hyphen,
            });
            start = point.cluster;
            last_fit = None;
        } else {
            last_fit = Some(point);
        }
        index += 1;
    }
    lines
}
