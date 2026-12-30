//! Box shapes (CSS Backgrounds 3): rounded rectangles, borders in every
//! line style and the clip paths of `overflow` and rounded images. Lengths
//! are points in page coordinates, `y` downwards.
//!
//! - Corner radii are elliptical: percentages refer to the border box's
//!   width horizontally and its height vertically. Adjacent radii that do
//!   not fit their side shrink together (§5.5), so `rounded-full` becomes a
//!   pill or a circle. Inner edges (the padding box and the halves of
//!   `double` borders) take the outer radii minus the border widths.
//! - Solid borders without radii are rectangles, as before radii existed;
//!   with radii they are the ring between the outer and the inner edge,
//!   one fill when every side has the same color, else one fill per side,
//!   clipped where the corners split diagonally.
//! - `dashed` and `dotted` sides are strokes along the middle of the side
//!   from corner to corner, with the dash pattern stretched so that a dash
//!   or a dot ends at each corner (Chromium's 3:2 dashes below 3px, 2:1
//!   from 3px; dots one width apart). `double` paints the outer and inner
//!   third of each side; sides thinner than 3px stay solid.

use crate::display::{
    DisplayItem, Fill, FillRule, FilledPath, FilledRect, LineCap, Segment, StrokedPath, VectorPath,
};
use crate::geometry::Affine;
use crate::layout::paint_style::Outline;
use crate::layout::transform::bounding_box;
use crate::math::sin_cos_degrees;
use crate::style::Length;

/// Radii beyond this many points act like `calc(infinity * 1px)`.
const MAX_RADIUS: f32 = 1.0e6;

/// Three CSS pixels: thinner `double` borders stay solid, thinner dashed
/// ones get longer dashes.
pub(super) const THREE_PX: f32 = 2.25;

/// Length of a dot's dash: round caps turn it into a circle.
pub(super) const DOT: f32 = 0.01;

/// A rectangle in page coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Bounds {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl Bounds {
    /// The rectangle `insets` (top, right, bottom, left) inside this one;
    /// `None` when nothing is left.
    pub(super) fn inset(self, [top, right, bottom, left]: [f32; 4]) -> Option<Self> {
        let inner = Self {
            x: self.x + left,
            y: self.y + top,
            width: self.width - left - right,
            height: self.height - top - bottom,
        };
        (inner.width > 0.0 && inner.height > 0.0).then_some(inner)
    }

    /// The rectangle around this one after `matrix`.
    pub(super) fn transform(self, matrix: Affine) -> Self {
        let bounds = [self.x, self.y, self.width, self.height];
        let [x, y, width, height] = bounding_box(matrix, bounds);
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The smallest rectangle around both.
    pub(super) fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }

    /// The rectangle `outsets` (top, right, bottom, left) around this one.
    pub(super) fn outset(self, [top, right, bottom, left]: [f32; 4]) -> Self {
        Self {
            x: self.x - left,
            y: self.y - top,
            width: self.width + left + right,
            height: self.height + top + bottom,
        }
    }

    fn corner(self, corner: usize) -> (f32, f32) {
        let right = self.x + self.width;
        let bottom = self.y + self.height;
        match corner {
            TOP_LEFT => (self.x, self.y),
            TOP_RIGHT => (right, self.y),
            BOTTOM_RIGHT => (right, bottom),
            _ => (self.x, bottom),
        }
    }
}

const TOP_LEFT: usize = 0;
const TOP_RIGHT: usize = 1;
const BOTTOM_RIGHT: usize = 2;
const BOTTOM_LEFT: usize = 3;

/// Directions from a corner into the box.
const INWARD: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];

/// Corner radii (horizontal, vertical) in points: top left, top right,
/// bottom right, bottom left. A corner with a zero radius on either axis
/// is square and stored as `(0, 0)`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Radii(pub(super) [(f32, f32); 4]);

impl Radii {
    /// The radii of a `width` × `height` border box: `specified` (top
    /// left, top right, bottom right, bottom left) resolved and shrunk to
    /// fit.
    pub(super) fn resolve(
        specified: &[Length; 4],
        width: f32,
        height: f32,
        font_size: f32,
    ) -> Self {
        let clamp = |value: f32| {
            if value.is_nan() || value <= 0.0 {
                0.0
            } else {
                value.min(MAX_RADIUS)
            }
        };
        let radii = specified.map(|length| {
            let x = clamp(length.resolve(width, font_size));
            let y = clamp(length.resolve(height, font_size));
            if x > 0.0 && y > 0.0 {
                (x, y)
            } else {
                (0.0, 0.0)
            }
        });
        Self(radii).fit(width, height)
    }

    pub(super) fn is_zero(&self) -> bool {
        self.0.iter().all(|&(x, _)| x <= 0.0)
    }

    /// Shrinks all radii by the same factor until adjacent ones fit their
    /// side of a `width` × `height` box (§5.5).
    pub(super) fn fit(self, width: f32, height: f32) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = self.0;
        let factor = [
            width / (top_left.0 + top_right.0),
            height / (top_right.1 + bottom_right.1),
            width / (bottom_right.0 + bottom_left.0),
            height / (bottom_left.1 + top_left.1),
        ]
        .into_iter()
        .filter(|factor| factor.is_finite())
        .fold(1.0_f32, f32::min)
        .max(0.0);
        if factor >= 1.0 {
            return self;
        }
        Self(self.0.map(|(x, y)| {
            let (x, y) = (x * factor, y * factor);
            if x > 0.0 && y > 0.0 {
                (x, y)
            } else {
                (0.0, 0.0)
            }
        }))
    }

    /// The radii of a fragment of a box split over pages: the top corners
    /// belong to the first fragment, the bottom ones to the last.
    pub(super) fn slice(self, first: bool, last: bool) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = self.0;
        let keep = |radius: (f32, f32), kept: bool| if kept { radius } else { (0.0, 0.0) };
        Self([
            keep(top_left, first),
            keep(top_right, first),
            keep(bottom_right, last),
            keep(bottom_left, last),
        ])
    }

    /// The radii of a part of a box split over lines: the corners of a side
    /// belong to the part that has it.
    pub(super) fn slice_across(self, has_left: bool, has_right: bool) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = self.0;
        let keep = |radius: (f32, f32), kept: bool| if kept { radius } else { (0.0, 0.0) };
        Self([
            keep(top_left, has_left),
            keep(top_right, has_right),
            keep(bottom_right, has_right),
            keep(bottom_left, has_left),
        ])
    }

    /// The radii of the edge `insets` (top, right, bottom, left) inside the
    /// edge with these radii.
    pub(super) fn inset(self, [top, right, bottom, left]: [f32; 4]) -> Self {
        let shrink = |(x, y): (f32, f32), dx: f32, dy: f32| {
            let (x, y) = (x - dx, y - dy);
            if x > 0.0 && y > 0.0 {
                (x, y)
            } else {
                (0.0, 0.0)
            }
        };
        let [top_left, top_right, bottom_right, bottom_left] = self.0;
        Self([
            shrink(top_left, left, top),
            shrink(top_right, right, top),
            shrink(bottom_right, right, bottom),
            shrink(bottom_left, left, bottom),
        ])
    }

    /// The radii of the edge `outsets` (top, right, bottom, left) around
    /// the edge with these radii. Square corners stay square.
    fn outset(self, outsets: [f32; 4]) -> Self {
        let grown = self.inset(outsets.map(|outset| -outset));
        Self(std::array::from_fn(|corner| {
            if self.0[corner].0 > 0.0 {
                grown.0[corner]
            } else {
                (0.0, 0.0)
            }
        }))
    }

    /// The radii of the shadow that is `spread` larger than `bounds`, or
    /// smaller if negative. Small radii grow less, so that a corner that is
    /// almost square stays sharp (CSS Borders 4, "outset-adjusted border
    /// radius").
    pub(super) fn spread(self, bounds: Bounds, spread: f32) -> Self {
        if spread <= 0.0 {
            return self.inset([-spread; 4]);
        }
        let grow = |radius: f32, coverage: f32| {
            if radius > spread || coverage > 1.0 {
                return radius + spread;
            }
            // `powi` may differ between platforms in the last place.
            let cube = |value: f32| value * value * value;
            let missing = cube(1.0 - radius / spread) * (1.0 - cube(coverage));
            radius + spread * (1.0 - missing)
        };
        let radii = self.0.map(|(x, y)| {
            if x <= 0.0 {
                return (0.0, 0.0);
            }
            let coverage = 2.0 * (x / bounds.width).min(y / bounds.height);
            (grow(x, coverage), grow(y, coverage))
        });
        Self(radii).fit(bounds.width + 2.0 * spread, bounds.height + 2.0 * spread)
    }
}

/// Everything in `around` that is outside of `bounds` with corners `radii`
/// (nonzero rule).
pub(super) fn outside(around: Bounds, bounds: Bounds, radii: &Radii) -> VectorPath {
    let (right, bottom) = (around.x + around.width, around.y + around.height);
    let mut segments = vec![
        Segment::MoveTo(around.x, around.y),
        Segment::LineTo(around.x, bottom),
        Segment::LineTo(right, bottom),
        Segment::LineTo(right, around.y),
        Segment::Close,
    ];
    // The other way round.
    rounded_rect(&mut segments, bounds, radii);
    VectorPath { segments }
}

/// Appends `bounds` with corners `radii` as a closed subpath, clockwise
/// from the top left.
pub(super) fn rounded_rect(segments: &mut Vec<Segment>, bounds: Bounds, radii: &Radii) {
    let Bounds {
        x,
        y,
        width,
        height,
    } = bounds;
    let (right, bottom) = (x + width, y + height);
    let [top_left, top_right, bottom_right, bottom_left] = radii.0;
    segments.push(Segment::MoveTo(x + top_left.0, y));
    segments.push(Segment::LineTo(right - top_right.0, y));
    corner_arc(segments, bounds, TOP_RIGHT, top_right);
    segments.push(Segment::LineTo(right, bottom - bottom_right.1));
    corner_arc(segments, bounds, BOTTOM_RIGHT, bottom_right);
    segments.push(Segment::LineTo(x + bottom_left.0, bottom));
    corner_arc(segments, bounds, BOTTOM_LEFT, bottom_left);
    segments.push(Segment::LineTo(x, y + top_left.1));
    corner_arc(segments, bounds, TOP_LEFT, top_left);
    segments.push(Segment::Close);
}

/// A closed subpath in the other direction.
fn reversed(subpath: &[Segment]) -> Vec<Segment> {
    let ends: Vec<(f32, f32)> = subpath
        .iter()
        .filter_map(|segment| match *segment {
            Segment::MoveTo(x, y)
            | Segment::LineTo(x, y)
            | Segment::QuadTo(.., x, y)
            | Segment::CubicTo(.., x, y) => Some((x, y)),
            Segment::Close => None,
        })
        .collect();
    let start = ends.last().map(|&(x, y)| Segment::MoveTo(x, y));
    // Every part starts where the one before it ends.
    let parts = subpath[1..ends.len()].iter().zip(&ends).rev();
    let parts = parts.map(|(part, &(x, y))| match *part {
        Segment::CubicTo(x1, y1, x2, y2, ..) => Segment::CubicTo(x2, y2, x1, y1, x, y),
        Segment::QuadTo(x1, y1, ..) => Segment::QuadTo(x1, y1, x, y),
        _ => Segment::LineTo(x, y),
    });
    start
        .into_iter()
        .chain(parts)
        .chain([Segment::Close])
        .collect()
}

/// The outline of `bounds` with corners `radii`.
pub(super) fn rounded_path(bounds: Bounds, radii: &Radii) -> VectorPath {
    let mut segments = Vec::with_capacity(10);
    rounded_rect(&mut segments, bounds, radii);
    VectorPath { segments }
}

/// The quarter ellipse of `corner` in clockwise direction, if it is round.
fn corner_arc(segments: &mut Vec<Segment>, bounds: Bounds, corner: usize, radius: (f32, f32)) {
    if radius.0 <= 0.0 {
        return;
    }
    let (corner_x, corner_y) = bounds.corner(corner);
    let (dx, dy) = INWARD[corner];
    let center = (corner_x + dx * radius.0, corner_y + dy * radius.1);
    let start = corner_start(corner);
    arc(segments, center, radius, start, start + 90.0);
}

/// The angle in degrees where `corner`'s quarter ellipse starts in
/// clockwise order (`y` downwards): the left point for the top left corner.
fn corner_start(corner: usize) -> f32 {
    180.0 + 90.0 * corner as f32
}

/// Sine and cosine of `degrees`, the same on every platform
/// ([`crate::math`]).
fn sin_cos(degrees: f32) -> (f32, f32) {
    let (sin, cos) = sin_cos_degrees(f64::from(degrees));
    (sin as f32, cos as f32)
}

fn ellipse_point(center: (f32, f32), radius: (f32, f32), degrees: f32) -> (f32, f32) {
    let (sin, cos) = sin_cos(degrees);
    (center.0 + radius.0 * cos, center.1 + radius.1 * sin)
}

/// The distance between two points (`hypot` of the platform's math library
/// may differ in the last place).
fn distance(from: (f32, f32), to: (f32, f32)) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    (dx * dx + dy * dy).sqrt()
}

/// A cubic Bézier along the ellipse from `from` to `to` degrees (at most a
/// quarter turn).
fn arc(segments: &mut Vec<Segment>, center: (f32, f32), radius: (f32, f32), from: f32, to: f32) {
    let (sin, cos) = sin_cos((to - from) / 4.0);
    let handle = 4.0 / 3.0 * sin / cos;
    let start = ellipse_point(center, radius, from);
    let end = ellipse_point(center, radius, to);
    let tangent = |degrees: f32| {
        let (sin, cos) = sin_cos(degrees);
        (-radius.0 * sin, radius.1 * cos)
    };
    let (start_tangent, end_tangent) = (tangent(from), tangent(to));
    segments.push(Segment::CubicTo(
        start.0 + handle * start_tangent.0,
        start.1 + handle * start_tangent.1,
        end.0 - handle * end_tangent.0,
        end.1 - handle * end_tangent.1,
        end.0,
        end.1,
    ));
}

/// The length of the ellipse from `from` to `to` degrees, measured along a
/// polyline.
fn arc_length(radius: (f32, f32), from: f32, to: f32) -> f32 {
    const STEPS: u8 = 8;
    let mut length = 0.0;
    let mut previous = ellipse_point((0.0, 0.0), radius, from);
    for step in 1..=STEPS {
        let angle = from + (to - from) * f32::from(step) / f32::from(STEPS);
        let point = ellipse_point((0.0, 0.0), radius, angle);
        length += distance(previous, point);
        previous = point;
    }
    length
}

/// A border's line style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BorderLine {
    #[default]
    Solid,
    Dashed,
    Dotted,
    Double,
}

/// The borders of one box fragment.
pub(super) struct Borders {
    /// The border box.
    pub(super) bounds: Bounds,
    /// Top, right, bottom, left; zero for a side the fragment does not show.
    pub(super) widths: [f32; 4],
    /// Top, right, bottom, left; `None` paints nothing.
    pub(super) colors: [Option<Fill>; 4],
    pub(super) line: BorderLine,
    pub(super) radii: Radii,
}

impl Borders {
    /// The borders that draw `outline` around a fragment of a box: outside
    /// its border edge, along its corners. Like the borders of a split box,
    /// the top line belongs to the first fragment and the bottom one to the
    /// last.
    pub(super) fn outline(
        outline: &Outline,
        bounds: Bounds,
        radii: Radii,
        (first, last): (bool, bool),
    ) -> Self {
        let Outline { width, offset, .. } = *outline;
        // Far inside the box, the lines of two sides meet in its middle.
        let outset = |size: f32| (offset + width).max(width - size / 2.0);
        let (x, y) = (outset(bounds.width), outset(bounds.height));
        let shown = |shown: bool, length: f32| if shown { length } else { 0.0 };
        let outsets = [shown(first, y), x, shown(last, y), x];
        let bounds = bounds.outset(outsets);
        let radii = radii.outset(outsets);
        Self {
            bounds,
            widths: [shown(first, width), width, shown(last, width), width],
            colors: [Some(outline.fill); 4],
            line: outline.line,
            // A line inside the box can be too short for large corners.
            radii: if x < 0.0 || y < 0.0 {
                radii.fit(bounds.width, bounds.height)
            } else {
                radii
            },
        }
    }

    /// Appends the display items that draw the borders.
    pub(super) fn paint(&self, items: &mut Vec<DisplayItem>) {
        let shown = |side: usize| self.widths[side] > 0.0 && self.colors[side].is_some();
        if !(0..4).any(shown) {
            return;
        }
        let double = self.line == BorderLine::Double
            && (0..4)
                .filter(|&side| shown(side))
                .any(|side| self.widths[side] >= THREE_PX);
        match self.line {
            BorderLine::Solid | BorderLine::Double if !double => {
                if self.radii.is_zero() {
                    self.rects(items);
                } else {
                    self.band(items, [0.0; 4], self.widths);
                }
            }
            BorderLine::Solid | BorderLine::Double => {
                // Per side: thinner sides fill the outer band alone.
                let third = self.widths.map(|width| {
                    if width >= THREE_PX {
                        width / 3.0
                    } else {
                        width
                    }
                });
                let inner = [0, 1, 2, 3].map(|side| {
                    let width = self.widths[side];
                    if width >= THREE_PX {
                        width - third[side]
                    } else {
                        width
                    }
                });
                self.band(items, [0.0; 4], third);
                self.band(items, inner, self.widths);
            }
            BorderLine::Dashed | BorderLine::Dotted => {
                // Strokes ending at square corners overhang rounded ones.
                let clip = !self.radii.is_zero();
                if clip {
                    items.push(DisplayItem::PushClip(rounded_path(
                        self.bounds,
                        &self.radii,
                    )));
                }
                for side in (0..4).filter(|&side| shown(side)) {
                    self.stroke(items, side);
                }
                if clip {
                    items.push(DisplayItem::PopClip);
                }
            }
        }
    }

    /// Square solid borders: the top and bottom sides span the box, the
    /// left and right sides paint over them in the corners (see
    /// [`Self::corner_gap`]).
    fn rects(&self, items: &mut Vec<DisplayItem>) {
        let Bounds {
            x,
            y,
            width,
            height,
        } = self.bounds;
        let [top, right, bottom, left] = self.widths;
        let (top_start, top_end) = (self.corner_gap(0, 3), self.corner_gap(0, 1));
        let (bottom_start, bottom_end) = (self.corner_gap(2, 3), self.corner_gap(2, 1));
        let mut rect = |x: f32, y: f32, width: f32, height: f32, fill: Option<Fill>| {
            if let Some(fill) = fill
                && width > 0.0
                && height > 0.0
            {
                items.push(DisplayItem::Rect(FilledRect {
                    x,
                    y,
                    width,
                    height,
                    fill,
                }));
            }
        };
        rect(
            x + top_start,
            y,
            width - top_start - top_end,
            top,
            self.colors[0],
        );
        rect(
            x + bottom_start,
            y + height - bottom,
            width - bottom_start - bottom_end,
            bottom,
            self.colors[2],
        );
        rect(x, y, left, height, self.colors[3]);
        rect(x + width - right, y, right, height, self.colors[1]);
    }

    /// How far the top or bottom side `horizontal` stops short of the
    /// square corner it shares with the left or right side `vertical`,
    /// which then paints the corner alone. Opaque sides overlap there,
    /// which leaves no anti-aliasing seam, but a translucent side painted
    /// over the other would make the corner darker than either side.
    fn corner_gap(&self, horizontal: usize, vertical: usize) -> f32 {
        let fill = |side: usize| self.colors[side].filter(|_| self.widths[side] > 0.0);
        match (fill(horizontal), fill(vertical)) {
            (Some(first), Some(second)) if first.opacity < 1.0 || second.opacity < 1.0 => {
                self.widths[vertical]
            }
            _ => 0.0,
        }
    }

    /// The edge `insets` inside the border box, with its radii.
    fn edge(&self, insets: [f32; 4]) -> Option<(Bounds, Radii)> {
        Some((self.bounds.inset(insets)?, self.radii.inset(insets)))
    }

    /// Fills the ring between the edges `outer` and `inner` (insets from
    /// the border box) with each side's color.
    ///
    /// The edges coincide on sides without a border. Rasterizers that add
    /// up the coverage of a pixel show a hairline there with the even-odd
    /// rule, so the inner edge runs the other way and cancels the outer one.
    fn band(&self, items: &mut Vec<DisplayItem>, outer: [f32; 4], inner: [f32; 4]) {
        let Some((outer_bounds, outer_radii)) = self.edge(outer) else {
            return;
        };
        let mut segments = Vec::with_capacity(20);
        rounded_rect(&mut segments, outer_bounds, &outer_radii);
        let mut rule = FillRule::EvenOdd;
        if let Some((inner_bounds, inner_radii)) = self.edge(inner) {
            let inner_edge = rounded_path(inner_bounds, &inner_radii).segments;
            if (0..4).any(|side| outer[side] == inner[side]) {
                segments.extend(reversed(&inner_edge));
                rule = FillRule::NonZero;
            } else {
                segments.extend(inner_edge);
            }
        }
        let path = VectorPath { segments };
        let mut colors = (0..4)
            .filter(|&side| self.widths[side] > 0.0)
            .map(|side| self.colors[side]);
        let first = colors.next().flatten();
        if let Some(fill) = first
            && colors.all(|color| color == Some(fill))
        {
            items.push(DisplayItem::Path(Box::new(FilledPath { path, rule, fill })));
            return;
        }
        for side in 0..4 {
            let Some(fill) = self.colors[side].filter(|_| self.widths[side] > 0.0) else {
                continue;
            };
            items.push(DisplayItem::PushClip(self.side_area(side)));
            items.push(DisplayItem::Path(Box::new(FilledPath {
                path: path.clone(),
                rule,
                fill,
            })));
            items.push(DisplayItem::PopClip);
        }
    }

    /// The part of the border box that belongs to `side` (top, right,
    /// bottom, left): split from its neighbors by lines from each outer
    /// corner to the inner corner of the corner's area.
    fn side_area(&self, side: usize) -> VectorPath {
        let Bounds { width, height, .. } = self.bounds;
        let [top, right, bottom, left] = self.widths;
        let widths = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let mut areas: [(f32, f32); 4] = std::array::from_fn(|corner| {
            let (radius, (x, y)) = (self.radii.0[corner], widths[corner]);
            (radius.0.max(x), radius.1.max(y))
        });
        // Corner areas that overlap shrink, so the sides do not cross.
        let fit = |a: f32, b: f32, room: f32| {
            if a + b > room && a + b > 0.0 {
                room / (a + b)
            } else {
                1.0
            }
        };
        let horizontal = [
            fit(areas[0].0, areas[1].0, width),
            fit(areas[3].0, areas[2].0, width),
        ];
        let vertical = [
            fit(areas[0].1, areas[3].1, height),
            fit(areas[1].1, areas[2].1, height),
        ];
        let scale_x = [horizontal[0], horizontal[0], horizontal[1], horizontal[1]];
        let scale_y = [vertical[0], vertical[1], vertical[1], vertical[0]];
        for corner in 0..4 {
            areas[corner].0 *= scale_x[corner];
            areas[corner].1 *= scale_y[corner];
        }
        let inner = |corner: usize| {
            let (x, y) = self.bounds.corner(corner);
            let (dx, dy) = INWARD[corner];
            (x + dx * areas[corner].0, y + dy * areas[corner].1)
        };
        let (start, end) = (side, (side + 1) % 4);
        let points = [
            self.bounds.corner(start),
            self.bounds.corner(end),
            inner(end),
            inner(start),
        ];
        let mut segments = Vec::with_capacity(5);
        segments.push(Segment::MoveTo(points[0].0, points[0].1));
        for &(x, y) in &points[1..] {
            segments.push(Segment::LineTo(x, y));
        }
        segments.push(Segment::Close);
        VectorPath { segments }
    }

    /// One dashed or dotted side: a stroke along the middle of the side,
    /// from the middle of one corner to the middle of the next.
    fn stroke(&self, items: &mut Vec<DisplayItem>, side: usize) {
        let Some(fill) = self.colors[side] else {
            return;
        };
        let width = self.widths[side];
        let dotted = self.line == BorderLine::Dotted;
        let [top, right, bottom, left] = self.widths;
        // Per corner: the widths of its vertical and horizontal side.
        let widths = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let horizontal = side.is_multiple_of(2);
        // The middle line of corner `corner`'s quarter ellipse, if round.
        let middle = |corner: usize| {
            let radius = self.radii.0[corner];
            let (vertical_width, horizontal_width) = widths[corner];
            let line = (
                radius.0 - vertical_width / 2.0,
                radius.1 - horizontal_width / 2.0,
            );
            if radius.0 <= 0.0 || line.0 <= 0.0 || line.1 <= 0.0 {
                return None;
            }
            let (x, y) = self.bounds.corner(corner);
            let (dx, dy) = INWARD[corner];
            Some(((x + dx * radius.0, y + dy * radius.1), line))
        };
        // Where the side's line meets a square corner: the middle of the
        // corner square for dots, the outer edge for dashes.
        let square = |corner: usize| {
            let (x, y) = self.bounds.corner(corner);
            let (dx, dy) = INWARD[corner];
            let (vertical_width, horizontal_width) = widths[corner];
            let (along_x, along_y) = if dotted {
                (vertical_width / 2.0, horizontal_width / 2.0)
            } else if horizontal {
                (0.0, horizontal_width / 2.0)
            } else {
                (vertical_width / 2.0, 0.0)
            };
            (x + dx * along_x, y + dy * along_y)
        };
        // How far a top or bottom side's line stays out of a square corner
        // it leaves to the left or right side (see `corner_gap`): past the
        // corner for dashes, past the dot the other side puts there for
        // dots.
        let skip = |corner: usize| {
            // Per corner: its left or right side.
            let gap = if horizontal {
                self.corner_gap(side, [3, 1, 1, 3][corner])
            } else {
                0.0
            };
            if dotted && gap > 0.0 {
                (gap + width) / 2.0
            } else {
                gap
            }
        };
        let (start, end) = (side, (side + 1) % 4);
        let mut segments = Vec::with_capacity(4);
        let mut length = 0.0;
        let mut skipped = (0.0, 0.0);
        // The second half of the start corner's arc.
        let from = match middle(start) {
            Some((center, line)) => {
                let angle = corner_start(start) + 45.0;
                let (x, y) = ellipse_point(center, line, angle);
                segments.push(Segment::MoveTo(x, y));
                arc(&mut segments, center, line, angle, angle + 45.0);
                length += arc_length(line, angle, angle + 45.0);
                ellipse_point(center, line, angle + 45.0)
            }
            None => {
                let (x, y) = square(start);
                skipped.0 = skip(start);
                segments.push(Segment::MoveTo(x + INWARD[start].0 * skipped.0, y));
                (x, y)
            }
        };
        let end_arc = middle(end);
        let to = match end_arc {
            Some((center, line)) => ellipse_point(center, line, corner_start(end)),
            None => {
                skipped.1 = skip(end);
                square(end)
            }
        };
        if skipped.0 + skipped.1 > distance(from, to) {
            // The corners leave no room for the side's own dashes or dots.
            return;
        }
        segments.push(Segment::LineTo(to.0 + INWARD[end].0 * skipped.1, to.1));
        length += distance(from, to);
        if let Some((center, line)) = end_arc {
            let angle = corner_start(end);
            arc(&mut segments, center, line, angle, angle + 45.0);
            length += arc_length(line, angle, angle + 45.0);
        }
        let (cap, dash) = if dotted {
            (LineCap::Round, dots(width, length))
        } else {
            (LineCap::Butt, dashes(width, length))
        };
        // The pattern spans the whole side, so the dashes and dots outside
        // a skipped corner stay where they are without the skip.
        let dash = dash.map(|(pattern, offset)| (pattern, offset + skipped.0));
        items.push(DisplayItem::Stroke(Box::new(StrokedPath {
            path: VectorPath { segments },
            width,
            fill,
            cap,
            dash,
        })));
    }
}

/// The dash pattern of a dashed line `length` long and `width` wide: as
/// many dashes as fit with at least the nominal gap, the first and last
/// at the ends; `None` (solid) when only one fits.
pub(super) fn dashes(width: f32, length: f32) -> Option<(Vec<f32>, f32)> {
    let (dash, gap) = if width < THREE_PX {
        (3.0 * width, 2.0 * width)
    } else {
        (2.0 * width, width)
    };
    let count = ((length + gap) / (dash + gap)).floor();
    if count.is_nan() || count < 2.0 || !count.is_finite() {
        return None;
    }
    let gap = (length - count * dash) / (count - 1.0);
    Some((vec![dash, gap], 0.0))
}

/// The pattern of a dotted line: dots of the line's width, one width
/// apart, the first and last at the ends.
pub(super) fn dots(width: f32, length: f32) -> Option<(Vec<f32>, f32)> {
    let intervals = (length / (2.0 * width)).round().max(1.0);
    if !intervals.is_finite() || length.is_nan() || length <= 0.0 {
        return Some((vec![DOT, 2.0 * width], DOT / 2.0));
    }
    let spacing = length / intervals;
    Some((vec![DOT, (spacing - DOT).max(DOT)], DOT / 2.0))
}

/// The display items of a background `fill` behind the border box
/// `bounds` with corners `radii`.
pub(super) fn background(items: &mut Vec<DisplayItem>, bounds: Bounds, radii: &Radii, fill: Fill) {
    if !(bounds.width > 0.0 && bounds.height > 0.0) {
        return;
    }
    if radii.is_zero() {
        items.push(DisplayItem::Rect(FilledRect {
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
            fill,
        }));
    } else {
        items.push(DisplayItem::Path(Box::new(FilledPath {
            path: rounded_path(bounds, radii),
            rule: FillRule::NonZero,
            fill,
        })));
    }
}

#[cfg(test)]
mod tests;
