//! Greedy (first-fit) and balanced line breaking on the paragraph model; the
//! total-fit breaker lives in `optimal`.
//!
//! Lines break at UAX #14 opportunities, at hyphenation points (with the
//! hyphen's width added to the line) and after forced breaks. Hanging white
//! space at a line end does not count for its width. With overflow wrapping,
//! the breaker can use grapheme boundaries when no regular opportunity fits.

use std::cell::RefCell;
use std::ops::Range;

use super::discretionary::Discretionary;
use super::model::{Cluster, ShapedParagraph};

/// Widths may exceed the line width by this much (in points) and still fit,
/// so a line measured from the same advances never wraps through rounding.
pub(crate) const TOLERANCE: f32 = 1e-3;

/// Balanced breaking narrows the width until it is within this many points
/// of the narrowest width that keeps the line count.
const BALANCE_PRECISION: f32 = 0.01;

/// Bisection steps of balanced breaking at most. Beyond 131,072 pt the gap
/// between neighbouring `f32` values exceeds [`BALANCE_PRECISION`], so the
/// bisection must also stop on its own (Phase 7 review: it looped forever
/// on very wide lines); 64 halvings exhaust any `f32` range.
const MAX_BALANCE_STEPS: u32 = 64;

/// Do not keep the measurement buffers of unusually long paragraphs alive.
const MAX_REUSABLE_MEASURE: usize = 8 * 1024;

thread_local! {
    static MEASURE_BUFFERS: RefCell<MeasureBuffers> = const {
        RefCell::new(MeasureBuffers { advance: Vec::new(), visible: Vec::new(), hyphen: Vec::new() })
    };
}

#[derive(Default)]
struct MeasureBuffers {
    /// Width of clusters before each boundary. An `f32` sum over a long
    /// paragraph rounds every advance to the sum's precision (1 pt at
    /// 10^7 pt), and line widths are differences of these sums.
    advance: Vec<f64>,
    /// Last non-hanging cluster before each boundary, plus one.
    visible: Vec<usize>,
    /// Width of the hyphen a line ending at each boundary would draw.
    hyphen: Vec<Option<f32>>,
}

/// Prefix sums over the clusters of a paragraph.
pub(crate) struct Measure<'a> {
    pub(super) clusters: &'a [Cluster],
    pub(super) discretionary: Option<&'a Discretionary>,
    pub(super) emergency_wrap: bool,
    buffers: MeasureBuffers,
}

impl Drop for Measure<'_> {
    fn drop(&mut self) {
        if self.clusters.len() >= MAX_REUSABLE_MEASURE {
            return;
        }
        let _ = MEASURE_BUFFERS.try_with(|local| {
            let mut retained = local.borrow_mut();
            if self.buffers.advance.capacity() > retained.advance.capacity() {
                std::mem::swap(&mut self.buffers.advance, &mut retained.advance);
                std::mem::swap(&mut self.buffers.visible, &mut retained.visible);
            }
            if self.buffers.hyphen.capacity() > retained.hyphen.capacity() {
                std::mem::swap(&mut self.buffers.hyphen, &mut retained.hyphen);
            }
        });
    }
}

impl<'a> Measure<'a> {
    pub(crate) fn new(paragraph: &'a ShapedParagraph) -> Self {
        Self::with_discretionary(paragraph, None, false)
    }

    pub(super) fn with_discretionary(
        paragraph: &'a ShapedParagraph,
        discretionary: Option<&'a Discretionary>,
        emergency_wrap: bool,
    ) -> Self {
        let clusters = discretionary.map_or(paragraph.clusters.as_slice(), |words| &words.clusters);
        let mut buffers = if clusters.len() < MAX_REUSABLE_MEASURE {
            MEASURE_BUFFERS.with(|local| std::mem::take(&mut *local.borrow_mut()))
        } else {
            MeasureBuffers::default()
        };
        buffers.advance.clear();
        buffers.visible.clear();
        buffers.advance.reserve_exact(clusters.len() + 1);
        buffers.visible.reserve_exact(clusters.len() + 1);
        buffers.advance.push(0.0);
        buffers.visible.push(0);
        let (mut advance, mut visible) = (0.0_f64, 0);
        for (index, cluster) in clusters.iter().enumerate() {
            advance += f64::from(cluster.advance);
            if !cluster.is_hanging() {
                visible = index + 1;
            }
            buffers.advance.push(advance);
            buffers.visible.push(visible);
        }
        buffers.hyphen.clear();
        if !paragraph.hyphens.is_empty() {
            buffers.hyphen.reserve_exact(clusters.len());
            buffers.hyphen.extend((0..clusters.len()).map(|index| {
                if index == 0
                    || !clusters[index].break_before()
                    || !clusters[index].is_hyphenation_point()
                {
                    return None;
                }
                let run = clusters[index - 1].run();
                let glyph = paragraph.hyphens.get(run).copied().flatten()?;
                Some(glyph.advance * paragraph.runs[run].size)
            }));
        }
        Self {
            clusters,
            discretionary,
            emergency_wrap,
            buffers,
        }
    }

    /// The same paragraph with its first line indented: every line from the
    /// first cluster on is `indent` points wider, so whatever breaks,
    /// justifies or cuts lines leaves room for it.
    pub(super) fn indented(mut self, indent: f32) -> Self {
        if indent != 0.0
            && let Some(before) = self.buffers.advance.first_mut()
        {
            *before = -f64::from(indent);
        }
        self
    }

    /// Takes the indent back: the first line has none.
    pub(super) fn outdent(&mut self) {
        if let Some(before) = self.buffers.advance.first_mut() {
            *before = 0.0;
        }
    }

    /// End of the visible part of `start..end` (trailing hanging clusters removed).
    pub(crate) fn visible_end(&self, start: usize, end: usize) -> usize {
        self.buffers.visible[end].max(start)
    }

    /// Sum of the advances of `start..end`, without an indent.
    pub(crate) fn advance(&self, start: usize, end: usize) -> f32 {
        let before = if start == 0 {
            0.0
        } else {
            self.buffers.advance[start]
        };
        (self.buffers.advance[end] - before) as f32
    }

    /// Width of `start..end` without trailing hanging clusters, with the
    /// indent of the first line.
    pub(crate) fn width(&self, start: usize, end: usize) -> f32 {
        let visible_end = self.visible_end(start, end);
        let width = (self.buffers.advance[visible_end] - self.buffers.advance[start]) as f32;
        if visible_end > start {
            // A line starting at a discretionary point uses its suffix's
            // shaped advance. The correction stays fixed at all later
            // endpoints, so content widths still grow monotonically.
            width
                + self
                    .discretionary
                    .and_then(|words| words.start_adjustments.get(start))
                    .copied()
                    .unwrap_or(0.0)
        } else {
            width
        }
    }

    /// Width of the hyphen a line ending before cluster `end` draws.
    pub(crate) fn hyphen(&self, end: usize) -> f32 {
        self.buffers
            .hyphen
            .get(end)
            .copied()
            .flatten()
            .unwrap_or(0.0)
    }

    /// Whether a line ending before cluster `end` draws a hyphen.
    pub(crate) fn is_hyphenated(&self, end: usize) -> bool {
        self.buffers.hyphen.get(end).is_some_and(Option::is_some)
    }

    /// Width of the line `start..end`: its visible clusters and the hyphen
    /// it ends with, if any.
    pub(crate) fn line_width(&self, start: usize, end: usize) -> f32 {
        self.width(start, end) + self.hyphen(end)
    }

    pub(super) fn broken_line_width(&self, line: &LineBreak) -> f32 {
        let Range { start, end } = line.clusters();
        if line.is_emergency() {
            self.width(start, end)
        } else {
            self.line_width(start, end)
        }
    }
}

/// A line's cluster range plus whether it ended at an emergency break.
/// The emergency flag lives in the high bit of `end_packed` (a slice of
/// `Cluster` never reaches `isize::MAX` elements), keeping `LineBreak` the
/// same size as `Range<usize>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LineBreak {
    start: usize,
    end_packed: usize,
}

impl LineBreak {
    const EMERGENCY_BIT: usize = 1 << (usize::BITS - 1);

    pub(super) fn new(clusters: Range<usize>, emergency: bool) -> Self {
        Self {
            start: clusters.start,
            end_packed: clusters.end | if emergency { Self::EMERGENCY_BIT } else { 0 },
        }
    }

    pub(super) fn regular(clusters: Range<usize>) -> Self {
        Self::new(clusters, false)
    }

    pub(super) fn clusters(self) -> Range<usize> {
        self.start..(self.end_packed & !Self::EMERGENCY_BIT)
    }

    pub(super) fn start(self) -> usize {
        self.start
    }

    pub(super) fn end(self) -> usize {
        self.end_packed & !Self::EMERGENCY_BIT
    }

    pub(super) fn is_emergency(self) -> bool {
        self.end_packed & Self::EMERGENCY_BIT != 0
    }

    pub(super) fn set_clusters(&mut self, clusters: Range<usize>) {
        let emergency = self.end_packed & Self::EMERGENCY_BIT;
        self.start = clusters.start;
        self.end_packed = clusters.end | emergency;
    }
}

/// Breaks the paragraph into lines of at most `max_width` points; returns the
/// cluster range of every line in order. A forced break at the very end does
/// not open another, empty line.
///
/// Every line ends at the last opportunity whose line fits. Once the
/// content alone (without a hyphen) is wider than the line, no later
/// opportunity fits either; a hyphenation point whose hyphen does not fit
/// is skipped, as a later opportunity may still fit. With overflow wrapping,
/// a grapheme boundary can serve as a fallback. A unit wider than the line
/// overflows so the breaker always makes progress.
pub(super) fn break_lines(measure: &Measure<'_>, max_width: f32) -> Vec<LineBreak> {
    greedy_lines(measure, max_width).collect()
}

pub(super) fn greedy_lines<'a>(
    measure: &'a Measure<'_>,
    max_width: f32,
) -> impl Iterator<Item = LineBreak> + 'a {
    greedy_lines_in(
        measure,
        max_width,
        0..measure.clusters.len(),
        measure.emergency_wrap,
    )
}

pub(super) fn greedy_lines_in<'a>(
    measure: &'a Measure<'_>,
    max_width: f32,
    segment: Range<usize>,
    emergency_wrap: bool,
) -> impl Iterator<Item = LineBreak> + 'a {
    let clusters = measure.clusters;
    let count = segment.end;
    let limit = max_width + TOLERANCE;
    let mut start = segment.start;
    let forced = move |end: usize| end == count || clusters[end - 1].is_hard_break();
    let regular = move |end| forced(end) || clusters[end].break_before();
    // Save ordinary endpoints when one long word can spill onto many lines.
    let breakpoints = emergency_wrap.then(|| {
        (start + 1..=count)
            .filter(|&end| regular(end))
            .collect::<Vec<_>>()
    });
    std::iter::from_fn(move || {
        if start >= count {
            return None;
        }
        let mut last_fit = None;
        let mut first = None;
        let mut endpoints = (start + 1..=count).filter(|&end| regular(end));
        let mut stored = breakpoints.as_ref().map(|points| {
            points[points.partition_point(|&end| end <= start)..]
                .iter()
                .copied()
        });
        let (line_end, emergency) = loop {
            let end = match &mut stored {
                Some(points) => points.next(),
                None => endpoints.next(),
            }
            .unwrap_or(count);
            if measure.width(start, end) > limit {
                if let Some(fit) = last_fit {
                    break (fit, false);
                }
                if emergency_wrap && let Some(fit) = emergency_end(measure, start, end, limit) {
                    break (fit, true);
                }
                break (first.unwrap_or(end), false);
            }
            if forced(end) {
                break (end, false);
            }
            first.get_or_insert(end);
            if measure.line_width(start, end) <= limit {
                last_fit = Some(end);
            }
        };
        let range = start..line_end;
        start = line_end;
        Some(LineBreak::new(range, emergency))
    })
}

fn emergency_end(measure: &Measure<'_>, start: usize, before: usize, limit: f32) -> Option<usize> {
    let mut fit = None;
    for end in (start + 1..=before).filter(|&end| {
        measure
            .clusters
            .get(end)
            .is_some_and(Cluster::emergency_before)
    }) {
        if measure.width(start, end) > limit {
            // Even an overwide grapheme must be consumed to make progress.
            return fit.or(Some(end));
        }
        fit = Some(end);
    }
    fit
}

/// Balanced breaking (CSS `text-wrap-style: balance`): the greedy lines at
/// the narrowest width that does not need more lines than greedy breaking
/// at `max_width`, found by bisection.
pub(super) fn break_balanced(measure: &Measure<'_>, max_width: f32) -> Vec<LineBreak> {
    let regular_lines = |width| {
        greedy_lines_in(measure, width, 0..measure.clusters.len(), false).collect::<Vec<_>>()
    };
    let greedy = regular_lines(max_width);
    if measure.emergency_wrap
        && greedy
            .iter()
            .any(|line| measure.broken_line_width(line) > max_width + TOLERANCE)
    {
        return break_lines(measure, max_width);
    }
    if greedy.len() < 2 || !max_width.is_finite() {
        return greedy;
    }
    let count = greedy.len();
    let widest = |lines: &[LineBreak]| {
        lines
            .iter()
            .map(|line| measure.broken_line_width(line))
            .fold(0.0, f32::max)
    };
    // `high` always keeps the line count; `low` never does (or is the
    // narrowest unbreakable width, which every width keeps).
    let mut best = greedy;
    let mut high = widest(&best).min(max_width);
    let mut low = 0.0_f32;
    let mut steps = 0;
    while high - low > BALANCE_PRECISION && steps < MAX_BALANCE_STEPS {
        steps += 1;
        let middle = (low + high) / 2.0;
        if middle <= low || middle >= high {
            // `low` and `high` are neighbouring floats.
            break;
        }
        let lines = regular_lines(middle);
        if lines.len() <= count {
            high = widest(&lines).min(middle);
            best = lines;
        } else {
            low = middle;
        }
    }
    best
}
