//! The lines under, over and through texts, with the shapes that Chromium
//! gives them: `double` lines are one CSS pixel apart, `dotted` and `dashed`
//! ones look like borders, and `wavy` ones are cubic curves that swing with
//! the thickness of the line.
//!
//! Lines that only the font places stay on top of the glyphs. Others can be
//! as thick as the text is high (a marker, for example), so those under and
//! over a text are painted below its glyphs, as in browsers.

use super::Painter;
use super::inline::{InlineLine, InlinePiece};
use super::shapes::{DOT, dashes, dots};
use crate::display::{DisplayItem, LineCap, Segment, StrokedPath, VectorPath};
use crate::layout::text::DecorationLine;
use crate::style::{PT_PER_PX, TextDecorationLine, TextDecorationStyle};

/// Pieces of a line this close (in points) are next to each other.
const TOUCHING: f32 = 1e-3;

/// A line has at most this many waves, and [`WAVES_PER_CLUSTER`] more for
/// each cluster of its text; longer waves fill the rest. Usual texts need
/// fewer than five per cluster, but `tracking-*` can make a short text
/// endlessly wide.
const WAVES: usize = 64;
const WAVES_PER_CLUSTER: usize = 8;

/// Which lines of a text are painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    BelowGlyphs,
    AboveGlyphs,
}

/// The part of a line of text that a decoration line covers.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stretch {
    pub(super) x: f32,
    pub(super) width: f32,
    /// How many clusters of the text it has.
    pub(super) clusters: usize,
}

impl Stretch {
    fn end(&self) -> f32 {
        self.x + self.width
    }
}

impl DecorationLine {
    pub(super) fn is_in(&self, layer: Layer) -> bool {
        let is_below = !self.plain && self.line != TextDecorationLine::LineThrough;
        is_below == (layer == Layer::BelowGlyphs)
    }
}

impl Painter<'_, '_> {
    /// Paints `line` along `stretch`.
    pub(super) fn text_line(&mut self, line: &DecorationLine, stretch: Stretch, baseline: f32) {
        let Stretch { x, width, .. } = stretch;
        let &DecorationLine {
            thickness, fill, ..
        } = line;
        let top = baseline + line.offset;
        let middle = top + thickness / 2.0;
        // The way to the second line, or to the middle of the waves.
        let step = thickness + PT_PER_PX;
        let away = match line.line {
            TextDecorationLine::Overline => -step,
            TextDecorationLine::Underline | TextDecorationLine::LineThrough => step,
        };
        let (path, cap, dash) = match line.style {
            TextDecorationStyle::Solid => {
                self.rect(x, top, width, thickness, fill);
                return;
            }
            TextDecorationStyle::Double => {
                self.rect(x, top, width, thickness, fill);
                self.rect(x, top + away, width, thickness, fill);
                return;
            }
            TextDecorationStyle::Dashed => {
                let path = straight(x, x + width, middle);
                (path, LineCap::Butt, dashes(thickness, width))
            }
            TextDecorationStyle::Dotted => {
                // From the middle of the first dot to that of the last one.
                let length = (width - thickness).max(DOT);
                let left = x + (width - length) / 2.0;
                let path = straight(left, left + length, middle);
                (path, LineCap::Round, dots(thickness, length))
            }
            TextDecorationStyle::Wavy => {
                let axis = match line.line {
                    TextDecorationLine::LineThrough => middle,
                    TextDecorationLine::Underline | TextDecorationLine::Overline => top + away,
                };
                (waves(stretch, axis, thickness), LineCap::Butt, None)
            }
        };
        if width > 0.0 && thickness > 0.0 {
            self.items.push(DisplayItem::Stroke(Box::new(StrokedPath {
                path: VectorPath { segments: path },
                width: thickness,
                fill,
                cap,
                dash,
            })));
        }
    }

    /// Paints the lines in `layer` at `pieces` of inline text, except those
    /// that `skip` leaves to others.
    pub(super) fn piece_lines(
        &mut self,
        line: &InlineLine<'_>,
        pieces: &[InlinePiece<'_>],
        layer: Layer,
        skip: impl Fn(&InlinePiece<'_>) -> bool,
    ) {
        let mut shaped = Vec::new();
        for piece in pieces.iter().filter(|piece| !skip(piece)) {
            let style = &line.inline.styles[piece.part.style];
            if !style.visible {
                continue;
            }
            let lines = style.decorations.as_deref().unwrap_or(&[]);
            // They leave out padding, borders and margins, as in CSS.
            let (x, width) = line.extent(piece.fragment, None);
            let stretch = Stretch {
                x,
                width,
                clusters: piece.fragment.clusters.len(),
            };
            for decoration in lines.iter().filter(|line| line.is_in(layer)) {
                if decoration.plain {
                    self.mark(self.layout_mark());
                    self.text_line(decoration, stretch, line.baseline);
                } else {
                    shaped.push((decoration, stretch));
                }
            }
        }
        for (decoration, stretch) in join(shaped) {
            self.mark(self.layout_mark());
            self.text_line(decoration, stretch, line.baseline);
        }
    }
}

/// Joins equal lines next to each other, so that dashes, dots and waves run on
/// from one piece to the next.
fn join(mut parts: Vec<(&DecorationLine, Stretch)>) -> Vec<(&DecorationLine, Stretch)> {
    parts.retain(|(_, stretch)| stretch.width > TOUCHING);
    parts.sort_by(|(_, a), (_, b)| a.x.total_cmp(&b.x));
    let mut joined: Vec<(&DecorationLine, Stretch)> = Vec::new();
    // Those that may go on: not many, also in a line of many pieces.
    let mut open: Vec<usize> = Vec::new();
    for (line, stretch) in parts {
        open.retain(|&index| joined[index].1.end() >= stretch.x - TOUCHING);
        let before = open.iter().copied().find(|&index| {
            let (other, before) = &joined[index];
            *other == line && before.end() <= stretch.x + TOUCHING
        });
        if let Some(index) = before {
            let before = &mut joined[index].1;
            before.width = stretch.end() - before.x;
            before.clusters += stretch.clusters;
        } else {
            open.push(joined.len());
            joined.push((line, stretch));
        }
    }
    joined
}

fn straight(from: f32, to: f32, y: f32) -> Vec<Segment> {
    vec![Segment::MoveTo(from, y), Segment::LineTo(to, y)]
}

/// Waves around `axis`, downwards first, along `stretch` and cut off at its
/// end.
fn waves(stretch: Stretch, axis: f32, thickness: f32) -> Vec<Segment> {
    let Stretch { x, width, clusters } = stretch;
    let most = WAVES.saturating_add(clusters.saturating_mul(WAVES_PER_CLUSTER));
    // Half the length of a wave, and how far the control points of its
    // curve are from the axis: twice and three times the thickness.
    let half = (2.0 * (thickness + PT_PER_PX)).max(width / (2.0 * most as f32));
    let swing = 3.0 * (thickness + PT_PER_PX / 2.0);
    let count = ((width / (2.0 * half)) as usize).min(most);
    let mut segments = vec![Segment::MoveTo(x, axis)];
    let start = |index: usize| x + index as f32 * 2.0 * half;
    for index in 0..count {
        let left = start(index);
        segments.push(Segment::CubicTo(
            left + half,
            axis + swing,
            left + half,
            axis - swing,
            left + 2.0 * half,
            axis,
        ));
    }
    let left = start(count);
    let rest = x + width - left;
    if rest > TOUCHING {
        // How far along the curve its x reaches the end; it only grows.
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..20 {
            let at = f32::midpoint(low, high);
            let reached = half * at * (3.0 * (1.0 - at) + 2.0 * at * at);
            if reached < rest {
                low = at;
            } else {
                high = at;
            }
        }
        // The first part of the curve, by de Casteljau's algorithm.
        let points = [(0.0, 0.0), (half, swing), (half, -swing), (2.0 * half, 0.0)];
        let between =
            |a: (f32, f32), b: (f32, f32)| (a.0 + (b.0 - a.0) * high, a.1 + (b.1 - a.1) * high);
        let [first, second, third] =
            [0, 1, 2].map(|index| between(points[index], points[index + 1]));
        let (inner, outer) = (between(first, second), between(second, third));
        let end = between(inner, outer);
        segments.push(Segment::CubicTo(
            left + first.0,
            axis + first.1,
            left + inner.0,
            axis + inner.1,
            left + end.0,
            axis + end.1,
        ));
    }
    segments
}
