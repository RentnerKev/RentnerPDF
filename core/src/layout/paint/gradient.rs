//! Gradients behind boxes (CSS Images 4): the gradient line, ending shape
//! and stop positions for the size of a box.
//!
//! - A gradient fills the padding box, as in CSS; below the borders its
//!   outer colors continue.
//! - A box split over pages has one gradient for all of its fragments
//!   (`box-decoration-break: slice`): every page shows the part that belongs
//!   to it.
//! - Coordinates are those of a unit line or circle and the place on the
//!   page is in the transform, so that boxes of the same style share the
//!   shading in the PDF.

use std::collections::HashMap;
use std::sync::Arc;

use super::shapes::{self, Bounds, Radii};
use crate::display::{Affine, DisplayItem, Gradient, GradientKind, GradientPath, Spread, Stop};
use crate::layout::paginate::{Fragment, FragmentKind, Pagination};
use crate::layout::paint_style::fill;
use crate::layout::tree::{BoxId, BoxTree};
use crate::math::sin_cos_degrees;
use crate::style::{
    self, GradientShape, Length, LinearDirection, RadialExtent, RadialSize, Rgba, lerp,
};

/// Lengths in points and fractions of a gradient line below this are zero.
const EPSILON: f64 = 1e-5;
/// What the line at least goes on behind an edge at one of its ends. PDF has
/// no place for the color behind an edge at the very end.
const MARGIN: f64 = 1.0 / 64.0;

/// Paints `gradient` behind the border box `bounds` with corners `radii`;
/// `area` is the box it is relative to.
pub(super) fn background(
    items: &mut Vec<DisplayItem>,
    bounds: Bounds,
    radii: &Radii,
    gradient: &style::Gradient,
    area: Bounds,
) {
    if !(bounds.width > 0.0 && bounds.height > 0.0) {
        return;
    }
    match place(gradient, area) {
        Placed::Gradient(gradient) => {
            items.push(DisplayItem::Gradient(Box::new(GradientPath {
                path: shapes::rounded_path(bounds, radii),
                gradient,
            })));
        }
        Placed::Color(color) if color.a > 0.0 => {
            shapes::background(items, bounds, radii, fill(color));
        }
        Placed::Color(_) => {}
    }
}

/// A gradient at its place on the page.
enum Placed {
    Gradient(Arc<Gradient>),
    /// Only one of its colors is visible.
    Color(Rgba),
}

/// A color at a fraction of the gradient line or circle.
#[derive(Clone, Copy)]
struct PlacedStop {
    offset: f64,
    color: Rgba,
}

fn place(gradient: &style::Gradient, area: Bounds) -> Placed {
    let (width, height) = (f64::from(area.width), f64::from(area.height));
    let (left, top) = (f64::from(area.x), f64::from(area.y));
    let resolve = |length: Length, basis: f64| {
        f64::from(length.pt) + f64::from(length.percent) / 100.0 * basis
    };
    let center = |[x, y]: [Length; 2]| (left + resolve(x, width), top + resolve(y, height));
    match gradient.shape {
        GradientShape::Linear(direction) => {
            let (dx, dy) = line_direction(direction, width, height);
            let length = (width * dx).abs() + (height * dy).abs();
            let mut stops = stops(gradient, length);
            // The line covers the first to the last stop, wherever they are.
            pad_start(&mut stops);
            pad_end(&mut stops);
            let (from, to) = range(&stops);
            let start = (from - 0.5) * length;
            let line = (to - from) * length;
            painted(
                GradientKind::Linear {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 1.0,
                    y2: 0.0,
                },
                [
                    dx * line,
                    dy * line,
                    -dy * line,
                    dx * line,
                    left + width / 2.0 + dx * start,
                    top + height / 2.0 + dy * start,
                ],
                stops,
                from,
                to,
            )
        }
        GradientShape::Radial { size, center: at } => {
            let (x, y) = center(at);
            let (rx, ry) = radii(size, (x - left, y - top), (width, height), &resolve);
            let stops = stops(gradient, rx);
            let (_, to) = range(&stops);
            // A shape without a size is so small that only the color after
            // the last stop shows.
            if rx < EPSILON || ry < EPSILON || to < EPSILON {
                return last_color(&stops);
            }
            let mut stops = clip(stops, 0.0, to);
            pad_end(&mut stops);
            let (_, to) = range(&stops);
            painted(
                GradientKind::Radial {
                    cx: 0.0,
                    cy: 0.0,
                    r: 1.0,
                    fx: 0.0,
                    fy: 0.0,
                    fr: 0.0,
                },
                [rx * to, 0.0, 0.0, ry * to, x, y],
                stops,
                0.0,
                to,
            )
        }
        GradientShape::Conic { from, center: at } => {
            let (x, y) = center(at);
            let stops = clip(stops(gradient, 0.0), 0.0, 1.0);
            // CSS starts at the top, the gradient on the x axis.
            let (sin, cos) = sin_cos_degrees(f64::from(from) - 90.0);
            painted(
                GradientKind::Conic,
                [cos, sin, -sin, cos, x, y],
                stops,
                0.0,
                1.0,
            )
        }
    }
}

/// The gradient whose stops from `from` to `to` cover its unit line.
fn painted(
    kind: GradientKind,
    transform: [f64; 6],
    stops: Vec<PlacedStop>,
    from: f64,
    to: f64,
) -> Placed {
    if stops.len() < 2 {
        return last_color(&stops);
    }
    let stops = stops
        .iter()
        .map(|stop| Stop {
            offset: ((stop.offset - from) / (to - from)).clamp(0.0, 1.0) as f32,
            color: [stop.color.r, stop.color.g, stop.color.b],
            opacity: stop.color.a,
        })
        .collect();
    Placed::Gradient(Arc::new(Gradient {
        kind,
        transform: Affine(transform.map(|value| value as f32)),
        spread: Spread::Pad,
        stops,
    }))
}

fn last_color(stops: &[PlacedStop]) -> Placed {
    Placed::Color(stops.last().map_or(Rgba::TRANSPARENT, |stop| stop.color))
}

/// The first and the last offset.
fn range(stops: &[PlacedStop]) -> (f64, f64) {
    let offset = |stop: Option<&PlacedStop>| stop.map_or(0.0, |stop| stop.offset);
    (offset(stops.first()), offset(stops.last()))
}

/// Keeps the color before an edge at the start of the line.
fn pad_start(stops: &mut Vec<PlacedStop>) {
    let (from, to) = range(stops);
    if let [first, second, ..] = stops.as_slice()
        && first.offset == second.offset
    {
        let first = PlacedStop {
            offset: from - ((to - from) * MARGIN).max(MARGIN),
            ..*first
        };
        stops.insert(0, first);
    }
}

/// Keeps the color behind an edge at the end of the line.
fn pad_end(stops: &mut Vec<PlacedStop>) {
    let (from, to) = range(stops);
    if let [.., second, last] = stops.as_slice()
        && second.offset == last.offset
    {
        let last = PlacedStop {
            offset: to + ((to - from) * MARGIN).max(MARGIN),
            ..*last
        };
        stops.push(last);
    }
}

/// The unit vector of a linear gradient in a `width` × `height` box.
fn line_direction(direction: LinearDirection, width: f64, height: f64) -> (f64, f64) {
    match direction {
        LinearDirection::Angle(degrees) => {
            let (sin, cos) = sin_cos_degrees(f64::from(degrees));
            (sin, -cos)
        }
        LinearDirection::Towards { x, y } => {
            let (x, y) = (f64::from(x), f64::from(y));
            if x == 0.0 || y == 0.0 {
                return (x, y);
            }
            // Towards a corner, the middle color runs through the two
            // neighboring corners.
            let (dx, dy) = (x * height, y * width);
            let length = (dx * dx + dy * dy).sqrt();
            (dx / length, dy / length)
        }
    }
}

/// The radii of the ending shape around `center`, a point in the box.
fn radii(
    size: RadialSize,
    (x, y): (f64, f64),
    (width, height): (f64, f64),
    resolve: &impl Fn(Length, f64) -> f64,
) -> (f64, f64) {
    let (circle, extent) = match size {
        RadialSize::Circle(radius) => {
            let radius = resolve(radius, 0.0);
            return (radius, radius);
        }
        RadialSize::Ellipse([rx, ry]) => return (resolve(rx, width), resolve(ry, height)),
        RadialSize::Extent { circle, extent } => (circle, extent),
    };
    let horizontal = [x.abs(), (width - x).abs()];
    let vertical = [y.abs(), (height - y).abs()];
    let is_closest = matches!(
        extent,
        RadialExtent::ClosestSide | RadialExtent::ClosestCorner
    );
    let pick = |[first, second]: [f64; 2]| {
        if is_closest {
            first.min(second)
        } else {
            first.max(second)
        }
    };
    let (dx, dy) = (pick(horizontal), pick(vertical));
    let is_corner = matches!(
        extent,
        RadialExtent::ClosestCorner | RadialExtent::FarthestCorner
    );
    match (circle, is_corner) {
        (true, true) => {
            let radius = (dx * dx + dy * dy).sqrt();
            (radius, radius)
        }
        (true, false) => {
            let radius = pick([dx, dy]);
            (radius, radius)
        }
        (false, false) => (dx, dy),
        // The ellipse through the corner with the proportions of the one
        // that touches the sides.
        (false, true) => (dx * std::f64::consts::SQRT_2, dy * std::f64::consts::SQRT_2),
    }
}

/// The colors of a gradient whose line is `length` points long.
fn stops(gradient: &style::Gradient, length: f64) -> Vec<PlacedStop> {
    let positions = positions(&gradient.positions, length);
    let mut stops: Vec<PlacedStop> = Vec::new();
    for (ramp, position) in gradient.ramps.iter().zip(positions.windows(2)) {
        let &[from, to] = position else {
            continue;
        };
        let is_edge = to - from < EPSILON;
        let last = ramp.len().saturating_sub(1);
        for (index, stop) in ramp.iter().enumerate() {
            // Between two stops at the same place there is only an edge.
            if is_edge && index != 0 && index != last {
                continue;
            }
            let next = PlacedStop {
                offset: if index == last {
                    to
                } else {
                    from + (to - from) * f64::from(stop.at)
                },
                color: stop.color,
            };
            // Where ramps meet, one stop is enough for one color, and two
            // for an edge.
            if let [.., before, previous] = stops.as_mut_slice()
                && previous.offset == next.offset
                && (previous.color == next.color || before.offset == next.offset)
            {
                *previous = next;
                continue;
            }
            stops.push(next);
        }
    }
    stops
}

/// The offsets of the stops on a line of `length` points (CSS Images 4,
/// §3.5.3): never before an earlier stop, evenly spaced where there is no
/// position.
fn positions(specified: &[Option<Length>], length: f64) -> Vec<f64> {
    let last = specified.len().saturating_sub(1);
    let mut offsets: Vec<Option<f64>> = specified
        .iter()
        .enumerate()
        .map(|(index, position)| match position {
            Some(position) => {
                let points = f64::from(position.pt);
                let points = if points == 0.0 || length < EPSILON {
                    0.0
                } else {
                    points / length
                };
                Some(points + f64::from(position.percent) / 100.0)
            }
            None if index == 0 => Some(0.0),
            None if index == last => Some(1.0),
            None => None,
        })
        .collect();
    let mut largest = f64::NEG_INFINITY;
    for offset in offsets.iter_mut().flatten() {
        largest = largest.max(*offset);
        *offset = largest;
    }
    let mut previous = 0.0;
    let mut start = 0;
    (0..offsets.len())
        .map(|index| {
            if let Some(offset) = offsets[index] {
                (previous, start) = (offset, index);
                return offset;
            }
            let following = offsets[index..]
                .iter()
                .enumerate()
                .find_map(|(distance, offset)| offset.map(|offset| (index + distance, offset)));
            let Some((end, next)) = following else {
                return previous;
            };
            previous + (next - previous) * (index - start) as f64 / (end - start) as f64
        })
        .collect()
}

/// The stops within `from..=to`, with the colors at both ends. One stop is
/// left if a single color covers the range.
fn clip(stops: Vec<PlacedStop>, from: f64, to: f64) -> Vec<PlacedStop> {
    let (first, last) = range(&stops);
    if first >= from && last <= to {
        return stops;
    }
    if last <= from {
        return stops.last().copied().into_iter().collect();
    }
    if first >= to {
        return stops.first().copied().into_iter().collect();
    }
    let mut clipped = Vec::with_capacity(stops.len());
    let mut previous: Option<PlacedStop> = None;
    for stop in stops {
        if let Some(previous) = previous {
            for edge in [from, to] {
                if previous.offset < edge && edge < stop.offset {
                    let at = (edge - previous.offset) / (stop.offset - previous.offset);
                    clipped.push(PlacedStop {
                        offset: edge,
                        color: lerp(previous.color, stop.color, at as f32),
                    });
                }
            }
        }
        if (from..=to).contains(&stop.offset) {
            clipped.push(stop);
        }
        previous = Some(stop);
    }
    clipped
}

/// The fragments of boxes with a gradient or an image that are split over
/// pages.
pub(super) struct Slices<'a> {
    pagination: &'a Pagination,
    /// Collected when the first one is painted.
    parts: Option<Parts>,
}

/// The page, position and height of every fragment of split boxes with a
/// gradient or an image. Several can be on a page, in columns.
#[derive(Default)]
pub(super) struct Parts(HashMap<BoxId, Vec<(usize, [f32; 3])>>);

impl Parts {
    pub(super) fn add(&mut self, tree: &BoxTree, page: usize, fragments: &[Fragment]) {
        for fragment in fragments {
            let is_split = matches!(
                fragment.kind,
                FragmentKind::Box { first, last } if !(first && last)
            );
            let has_background = || {
                tree.node(fragment.node)
                    .decoration
                    .as_ref()
                    .is_some_and(|decoration| {
                        decoration.gradient.is_some() || decoration.image.is_some()
                    })
            };
            if is_split && has_background() {
                self.0
                    .entry(fragment.node)
                    .or_default()
                    .push((page, [fragment.x, fragment.y, fragment.height]));
            }
        }
    }

    /// How far the fragment of `id` with the bounds `bounds` on `page` is
    /// from the top of its box, and the height of the whole box.
    pub(super) fn slice(&self, id: BoxId, page: usize, bounds: Bounds) -> Option<(f32, f32)> {
        let mut offset = None;
        let mut whole = 0.0;
        for &(index, [x, y, height]) in self.0.get(&id)? {
            if index == page && x == bounds.x && y == bounds.y {
                offset = offset.or(Some(whole));
            }
            whole += height;
        }
        Some((offset?, whole))
    }
}

impl<'a> Slices<'a> {
    pub(super) fn new(pagination: &'a Pagination) -> Self {
        Self {
            pagination,
            parts: None,
        }
    }

    pub(super) fn parts(&mut self, tree: &BoxTree) -> &Parts {
        let pagination = self.pagination;
        self.parts.get_or_insert_with(|| {
            let mut parts = Parts::default();
            for (index, page) in pagination.pages.iter().enumerate() {
                parts.add(tree, index, &page.fragments);
            }
            parts
        })
    }
}
