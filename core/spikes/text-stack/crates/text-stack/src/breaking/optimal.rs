//! Total-fit line breaking in the style of Knuth–Plass.
//!
//! Simplified: one fitness class, glue only from inner spaces plus a small
//! inter-cluster stretch (so scripts without spaces still get a ratio), and
//! a penalty for consecutive hyphenated lines.

use super::{BreakKind, Breakpoint, HyphenGlyphs, LineBreak, Measure, hyphen_width};
use crate::model::ShapedParagraph;

#[derive(Clone, Copy, Debug)]
pub struct OptimalParams {
    /// Inner space stretch and shrink as fractions of the space width.
    pub space_stretch: f32,
    pub space_shrink: f32,
    /// Stretch per cluster boundary, in points.
    pub cluster_stretch: f32,
    pub line_penalty: f32,
    pub hyphen_penalty: f32,
    pub double_hyphen_demerits: f32,
    /// Lines are only allowed up to this adjustment ratio (Knuth's tolerance).
    pub max_ratio: f32,
}

impl Default for OptimalParams {
    fn default() -> Self {
        Self {
            space_stretch: 0.5,
            space_shrink: 1.0 / 3.0,
            cluster_stretch: 0.2,
            line_penalty: 10.0,
            hyphen_penalty: 50.0,
            double_hyphen_demerits: 3000.0,
            max_ratio: 10.0,
        }
    }
}

#[derive(Clone, Copy)]
struct Node {
    point: Breakpoint,
    demerits: f32,
    previous: usize,
}

/// Minimizes total demerits over the paragraph. Falls back to an overfull
/// line when no feasible break exists (overlong words).
pub fn break_optimal(
    paragraph: &ShapedParagraph,
    points: &[Breakpoint],
    hyphens: &HyphenGlyphs,
    max_width: f32,
    params: &OptimalParams,
) -> Vec<LineBreak> {
    let measure = Measure::new(paragraph);
    let end = paragraph.clusters.len();
    let mut nodes = vec![Node {
        point: Breakpoint {
            cluster: 0,
            kind: BreakKind::Mandatory,
        },
        demerits: 0.0,
        previous: 0,
    }];
    let mut active: Vec<usize> = vec![0];
    let candidates = points
        .iter()
        .copied()
        .filter(|point| point.cluster > 0 && point.cluster < end)
        .chain(std::iter::once(Breakpoint {
            cluster: end,
            kind: BreakKind::Mandatory,
        }));
    for point in candidates {
        let is_last = point.cluster == end;
        let mut best: Option<(f32, usize)> = None;
        active.retain(|&node_index| {
            let from = nodes[node_index].point;
            if from.cluster >= point.cluster {
                return true;
            }
            let natural = measure.width(from.cluster, point.cluster)
                + hyphen_width(paragraph, hyphens, &point);
            let spaces = measure.inner_space(from.cluster, point.cluster);
            let boundaries = measure
                .visible_end(from.cluster, point.cluster)
                .saturating_sub(from.cluster + 1) as f32;
            let stretch = spaces * params.space_stretch + boundaries * params.cluster_stretch;
            let shrink = spaces * params.space_shrink;
            let ratio = if natural > max_width {
                if shrink > 0.0 {
                    (max_width - natural) / shrink
                } else {
                    f32::NEG_INFINITY
                }
            } else if is_last || point.kind == BreakKind::Mandatory {
                // The last line of a paragraph is set ragged.
                0.0
            } else if stretch > 0.0 {
                (max_width - natural) / stretch
            } else {
                f32::INFINITY
            };
            if ratio < -1.0 {
                // Too long; every later break from here is longer still.
                return false;
            }
            let badness = (100.0 * ratio.abs().powi(3)).min(10_000.0);
            if ratio > params.max_ratio && !is_last {
                return true;
            }
            let penalty = if point.kind == BreakKind::Hyphen {
                params.hyphen_penalty
            } else {
                0.0
            };
            let mut demerits = (params.line_penalty + badness).powi(2) + penalty * penalty;
            if point.kind == BreakKind::Hyphen && from.kind == BreakKind::Hyphen {
                demerits += params.double_hyphen_demerits;
            }
            let total = nodes[node_index].demerits + demerits;
            if best.is_none_or(|(value, _)| total < value) {
                best = Some((total, node_index));
            }
            true
        });
        let best = best.or_else(|| {
            // Nothing feasible: break overfull after the most recent node.
            let fallback = nodes.len() - 1;
            Some((nodes[fallback].demerits + 1.0e9, fallback))
        });
        if let Some((demerits, previous)) = best {
            nodes.push(Node {
                point,
                demerits,
                previous,
            });
            if point.kind == BreakKind::Mandatory {
                active.clear();
            }
            active.push(nodes.len() - 1);
        }
    }

    let mut lines = Vec::new();
    let mut current = nodes.len() - 1;
    while current != 0 {
        let node = nodes[current];
        let previous = nodes[node.previous].point;
        lines.push(LineBreak {
            start: previous.cluster,
            end: node.point.cluster,
            hyphenated: node.point.kind == BreakKind::Hyphen,
        });
        current = node.previous;
    }
    lines.reverse();
    lines
}
