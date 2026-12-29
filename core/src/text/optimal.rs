//! Total-fit line breaking after Knuth and Plass ("Breaking Paragraphs into
//! Lines", 1981) for CSS `text-wrap-style: pretty`.
//!
//! Every break opportunity is a feasible breakpoint; dynamic programming
//! over the active breakpoints finds the breaks with the fewest total
//! demerits. A line's badness grows with the cube of its adjustment ratio:
//! its free space divided by its stretchability. Justified lines stretch
//! by half the width of their word separators, or a quarter em per eligible
//! inter-cluster gap. Ragged lines stretch by a third of the line width. Lines are
//! never compressed, so no line exceeds the line width
//! unless it holds a single unbreakable segment (it overflows, as with
//! greedy breaking).
//!
//! Demerits follow TeX's structure with weights for CSS text, where no
//! tolerance rules out loose lines: a line's demerits are the square of the
//! line penalty, its badness and its hyphen penalty, so a hyphen costs more
//! on a loose line; consecutive hyphenated lines, a hyphen on the
//! second-to-last line and adjacent lines of very different fitness add
//! demerits. A last line that fills at least two thirds of the line width
//! costs nothing; shorter ones cost steeply more, so the paragraph avoids a
//! lonely short word at its end.
//!
//! Forced breaks split the paragraph into segments broken independently.

use std::ops::Range;

use super::breaking::{self, LineBreak, Measure, TOLERANCE};
use super::justify;
use super::model::ShapedParagraph;

/// Added to every line's badness before squaring (TeX's `\linepenalty`).
const LINE_PENALTY: f64 = 10.0;
/// Breaking at a hyphenation point, added to the badness before squaring:
/// a hyphen is worth avoiding a line whose separators stretch by about 1.7
/// times (badness 300).
const HYPHEN_PENALTY: f64 = 300.0;
/// Breaking after an explicit hyphen, such as `E-Mail-|Adresse`.
const EXPLICIT_HYPHEN_PENALTY: f64 = 50.0;
/// Two hyphenated lines in a row (TeX's `\doublehyphendemerits`): as bad as
/// a line of badness 500.
const DOUBLE_HYPHEN_DEMERITS: f64 = 250_000.0;
/// A hyphen ending the second-to-last line (TeX's `\finalhyphendemerits`).
const FINAL_HYPHEN_DEMERITS: f64 = 90_000.0;
/// Adjacent lines whose fitness classes differ by more than one (TeX's
/// `\adjdemerits`).
const ADJACENT_DEMERITS: f64 = 10_000.0;
/// The badness of a line that has free space but cannot stretch: a
/// justified line without expansion opportunities.
const INFINITE_BADNESS: f64 = 1e6;
/// The demerits of a line that overflows the line width; any other choice
/// is better, but a segment wider than the line leaves none.
const OVERFLOW_DEMERITS: f64 = 1e15;
/// A justified line stretches by this part of its word separators' width.
const SEPARATOR_STRETCH: f32 = 0.5;
/// Stretchability used to score an eligible inter-cluster gap, in em.
const INTER_CLUSTER_STRETCH: f32 = 0.25;
/// A ragged line stretches by this part of the line width.
const RAGGED_STRETCH: f32 = 1.0 / 3.0;
/// Active nodes kept at most, the newest ones. A line of ordinary text
/// holds a few dozen break opportunities (up to three nodes each), so this
/// only bounds the work for tiny text on wide lines (Phase 7 review: a
/// paragraph of 20,000 tiny words kept every node active and took
/// minutes); the breaks are then near-optimal instead of optimal.
const MAX_ACTIVE: usize = 128;
/// The last line may leave this part of the line width free at no cost...
const LAST_LINE_FREE: f32 = 1.0 / 3.0;
/// ...and stretches by this part beyond it: half full costs little
/// (badness 30), a third full is about as bad as a hyphen (badness 240).
const LAST_LINE_STRETCH: f32 = 1.0 / 4.0;

/// What the breaker needs to know about the paragraph's alignment.
pub(crate) struct Options {
    /// Justified lines stretch separators or inter-cluster gaps; other lines are
    /// ragged.
    pub(crate) justify: bool,
}

/// TeX's fitness classes by adjustment ratio: decent up to 0.5, loose up to
/// 1, very loose beyond (lines never shrink, so none is tight).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fitness {
    Decent,
    Loose,
    VeryLoose,
}

impl Fitness {
    fn of(ratio: f64) -> Self {
        if ratio > 1.0 {
            Self::VeryLoose
        } else if ratio > 0.5 {
            Self::Loose
        } else {
            Self::Decent
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Decent => 0,
            Self::Loose => 1,
            Self::VeryLoose => 2,
        }
    }
}

/// A feasible breakpoint reached by the best path of its fitness class.
struct Node {
    /// The next line starts at this cluster.
    position: usize,
    fitness: Fitness,
    /// The line ending here ends with a hyphen (inserted or explicit).
    flagged: bool,
    demerits: f64,
    previous: Option<usize>,
}

/// An active node and whether the next breakpoint is its first one.
struct Active {
    node: usize,
    first: bool,
}

/// Stretchability of justified lines from one node. Later breakpoints
/// extend both sums in cluster order, visiting each cluster once per node.
#[derive(Clone, Copy, Default)]
struct Stretch {
    end: usize,
    has_separator: bool,
    separators: f32,
    gaps: f32,
}

/// Breaks the paragraph into lines of at most `max_width` points with the
/// fewest total demerits; returns the cluster range of every line in order,
/// like [`breaking::break_lines`].
pub(super) fn break_lines(
    paragraph: &ShapedParagraph,
    measure: &Measure<'_>,
    max_width: f32,
    options: &Options,
) -> Vec<LineBreak> {
    if !max_width.is_finite() {
        return breaking::break_lines(measure, max_width);
    }
    let clusters = measure.clusters;
    let mut lines = Vec::new();
    let mut start = 0;
    while start < clusters.len() {
        let mut end = start + 1;
        while end < clusters.len() && !clusters[end - 1].is_hard_break() {
            end += 1;
        }
        let segment = Segment {
            paragraph,
            measure,
            max_width,
            options,
            range: start..end,
        };
        let optimal = segment.break_lines();
        if measure.emergency_wrap
            && optimal
                .iter()
                .any(|line| measure.line_width(line.start, line.end) > max_width + TOLERANCE)
        {
            lines.extend(breaking::greedy_lines_in(
                measure,
                max_width,
                start..end,
                true,
            ));
        } else {
            lines.extend(optimal.into_iter().map(LineBreak::regular));
        }
        start = end;
    }
    lines
}

/// The clusters up to and including a forced break (or the paragraph end).
struct Segment<'a> {
    paragraph: &'a ShapedParagraph,
    measure: &'a Measure<'a>,
    max_width: f32,
    options: &'a Options,
    range: Range<usize>,
}

impl Segment<'_> {
    fn break_lines(&self) -> Vec<Range<usize>> {
        let (start, end) = (self.range.start, self.range.end);
        // One line is always the best where the text fits on it. On a very
        // wide line, `MAX_ACTIVE` would drop the start before the end comes.
        if self.measure.line_width(start, end) <= self.max_width + TOLERANCE {
            return std::iter::once(start..end).collect();
        }
        let clusters = self.measure.clusters;
        let mut nodes = vec![Node {
            position: start,
            fitness: Fitness::Decent,
            flagged: false,
            demerits: 0.0,
            previous: None,
        }];
        let mut active = vec![Active {
            node: 0,
            first: true,
        }];
        let mut stretches = vec![Stretch {
            end: start,
            ..Stretch::default()
        }];
        let breakpoints = (start + 1..end)
            .filter(|&index| clusters[index].break_before())
            .chain([end]);
        let mut kept = Vec::new();
        for breakpoint in breakpoints {
            let last = breakpoint == end;
            // The best new node per fitness class, with its demerits.
            let mut best: [Option<(f64, Node)>; 3] = [None, None, None];
            kept.reserve(active.len() + best.len());
            for entry in active.drain(..) {
                let node = &nodes[entry.node];
                let width = self.measure.line_width(node.position, breakpoint);
                let fits = width <= self.max_width + TOLERANCE;
                if fits || entry.first {
                    let stretch = stretches.get_mut(entry.node);
                    let candidate =
                        self.candidate(&nodes, stretch, entry.node, breakpoint, width, fits);
                    let slot = &mut best[candidate.fitness.index()];
                    if slot
                        .as_ref()
                        .is_none_or(|(demerits, _)| candidate.demerits < *demerits)
                    {
                        *slot = Some((candidate.demerits, candidate));
                    }
                }
                // The content of a line from this node only gets wider; once
                // it does not fit, the node is done. A hyphen that does not
                // fit is no reason: a later breakpoint has none.
                let content_fits =
                    self.measure.width(node.position, breakpoint) <= self.max_width + TOLERANCE;
                if content_fits && !last {
                    kept.push(Active {
                        node: entry.node,
                        first: false,
                    });
                }
            }
            for (_, node) in best.into_iter().flatten() {
                kept.push(Active {
                    node: nodes.len(),
                    first: true,
                });
                stretches.push(Stretch {
                    end: node.position,
                    ..Stretch::default()
                });
                nodes.push(node);
            }
            // The new nodes come last and always stay.
            if kept.len() > MAX_ACTIVE {
                kept.drain(..kept.len() - MAX_ACTIVE);
            }
            std::mem::swap(&mut active, &mut kept);
        }
        // Every node left was created at the segment end; take the best.
        let mut best = active.first().map(|entry| entry.node);
        for entry in &active {
            if best.is_some_and(|best| nodes[entry.node].demerits < nodes[best].demerits) {
                best = Some(entry.node);
            }
        }
        let mut positions = vec![end];
        let mut cursor = best.and_then(|index| nodes[index].previous);
        while let Some(index) = cursor {
            positions.push(nodes[index].position);
            cursor = nodes[index].previous;
        }
        positions.reverse();
        positions.windows(2).map(|pair| pair[0]..pair[1]).collect()
    }

    /// The node for a line from node `from` to `breakpoint`, `width` wide;
    /// `stretch` is the running separator sum of lines from `from`.
    fn candidate(
        &self,
        nodes: &[Node],
        stretch: Option<&mut Stretch>,
        from: usize,
        breakpoint: usize,
        width: f32,
        fits: bool,
    ) -> Node {
        let node = &nodes[from];
        let last = breakpoint == self.range.end;
        let hyphenated = self.measure.is_hyphenated(breakpoint);
        let explicit = !hyphenated && !last && self.ends_with_hyphen(breakpoint);
        let (badness, fitness) = if !fits {
            (0.0, Fitness::Decent)
        } else if last {
            // The last line is never stretched; only a short one costs.
            let excess = (self.max_width * (1.0 - LAST_LINE_FREE) - width).max(0.0);
            let stretch = (self.max_width * LAST_LINE_STRETCH).max(TOLERANCE);
            (100.0 * f64::from(excess / stretch).powi(3), Fitness::Decent)
        } else {
            let ratio = self.ratio(stretch, node.position, breakpoint, width);
            let badness = ratio.map_or(INFINITE_BADNESS, |ratio| 100.0 * ratio.powi(3));
            (badness, ratio.map_or(Fitness::VeryLoose, Fitness::of))
        };
        let penalty = if hyphenated {
            HYPHEN_PENALTY
        } else if explicit {
            EXPLICIT_HYPHEN_PENALTY
        } else {
            0.0
        };
        let mut demerits = (LINE_PENALTY + badness + penalty).powi(2);
        let flagged = hyphenated || explicit;
        if flagged && node.flagged {
            demerits += DOUBLE_HYPHEN_DEMERITS;
        }
        if last && node.flagged {
            demerits += FINAL_HYPHEN_DEMERITS;
        }
        if fitness.index().abs_diff(node.fitness.index()) > 1 {
            demerits += ADJACENT_DEMERITS;
        }
        if !fits {
            demerits += OVERFLOW_DEMERITS;
        }
        Node {
            position: breakpoint,
            fitness,
            flagged,
            demerits: node.demerits + demerits,
            previous: Some(from),
        }
    }

    /// The adjustment ratio of a line that fits: free space over
    /// stretchability; `None` when it has free space it cannot fill.
    fn ratio(
        &self,
        running: Option<&mut Stretch>,
        start: usize,
        end: usize,
        width: f32,
    ) -> Option<f64> {
        let free = (self.max_width - width).max(0.0);
        let stretch = if self.options.justify {
            let visible_end = self.measure.visible_end(start, end);
            // The visible range only grows at later breakpoints from this node.
            let mut initial = Stretch {
                end: start,
                ..Stretch::default()
            };
            let running = running
                .filter(|running| (start..=visible_end).contains(&running.end))
                .unwrap_or(&mut initial);
            for index in running.end..visible_end {
                let cluster = &self.measure.clusters[index];
                if justify::is_word_separator(&self.paragraph.text[cluster.text()]) {
                    running.has_separator = true;
                    running.separators += cluster.advance * SEPARATOR_STRETCH;
                }
                if index > start && cluster.gap_before() {
                    running.gaps += self.paragraph.runs[cluster.run()].size * INTER_CLUSTER_STRETCH;
                }
            }
            running.end = visible_end;
            if running.has_separator {
                running.separators
            } else {
                running.gaps
            }
        } else {
            self.max_width * RAGGED_STRETCH
        };
        if stretch > 0.0 {
            Some(f64::from(free / stretch))
        } else if free <= TOLERANCE {
            Some(0.0)
        } else {
            None
        }
    }

    /// Whether the cluster before `breakpoint` ends with a hyphen character.
    fn ends_with_hyphen(&self, breakpoint: usize) -> bool {
        let paragraph = self.paragraph;
        breakpoint.checked_sub(1).is_some_and(|last| {
            paragraph.text[self.measure.clusters[last].text()].ends_with(['-', '\u{2010}'])
        })
    }
}

#[cfg(test)]
mod tests;
