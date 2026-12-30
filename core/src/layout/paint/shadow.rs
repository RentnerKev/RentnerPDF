//! Shadows of boxes (CSS Backgrounds 3, §7).
//!
//! - Outer shadows are only visible around the border box, inset ones inside
//!   of the padding box. Below an opaque background an outer shadow goes on,
//!   so that no line shows between them.
//! - Shadows without a blur, like rings, are plain shapes.
//! - A box split over pages has no edge at the break: every page shows the
//!   shadow of its part as if the box went on behind it.
//! - Equal boxes with equal shadows have the same blurred shape, which the
//!   PDF contains once. The place on the page is not part of it.

use super::shapes::{self, Bounds, Radii};
use crate::display::{DisplayItem, FillRule, FilledPath, Segment, ShadowItem, VectorPath};
use crate::layout::paint_style::fill;
use crate::shadow::{BlurredBox, REACH};
use crate::style::BoxShadow;

/// Below this blur in points a shadow has a sharp edge.
const MIN_BLUR: f32 = 0.1;
/// Lengths of blurred shapes are multiples of its reciprocal in points, so
/// that rounding errors do not tell equal boxes apart.
const UNITS: f32 = 256.0;

/// How far a shadow below an opaque background goes on at a page break in
/// points.
const OVERLAP: f32 = 0.5;

/// The edge around which shadows are drawn: that of the border box for
/// outer shadows, that of the padding box for inset ones.
#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub(super) bounds: Bounds,
    pub(super) radii: Radii,
}

/// Paints the `shadows` around a box, of which the fragment has the `ends`
/// (top, right, bottom, left); `is_covered` tells that an opaque background
/// follows.
pub(super) fn outer(
    items: &mut Vec<DisplayItem>,
    shadows: &[BoxShadow],
    edge: Edge,
    ends: [bool; 4],
    is_covered: bool,
) {
    paint(items, shadows, false, edge, ends, |items, shadow, edge| {
        // At a page break, the end of the background would not hide all of
        // the shadow.
        let hole = match (is_covered, ends) {
            (false, _) => Some(edge),
            (true, [true, true, true, true]) => None,
            (true, _) => edge.inset(OVERLAP),
        };
        outer_shadow(items, shadow, edge, hole);
    });
}

/// Paints the `shadows` inside of a box, of which the fragment has the
/// `ends`.
pub(super) fn inset(
    items: &mut Vec<DisplayItem>,
    shadows: &[BoxShadow],
    edge: Edge,
    ends: [bool; 4],
) {
    paint(items, shadows, true, edge, ends, inset_shadow);
}

/// Paints the outer or the inset ones of `shadows`. Those of a box that is
/// split over pages or lines go on behind the break and are clipped there.
fn paint(
    items: &mut Vec<DisplayItem>,
    shadows: &[BoxShadow],
    is_inset: bool,
    mut edge: Edge,
    ends: [bool; 4],
    draw: impl Fn(&mut Vec<DisplayItem>, &BoxShadow, Edge),
) {
    let shadows = shadows.iter().filter(|shadow| shadow.inset == is_inset);
    // Behind this distance, the edge at a break has no influence.
    let reach = shadows.clone().map(reach).fold(0.0, f32::max);
    let is_split = reach > 0.0 && ends.contains(&false);
    if is_split {
        let outside = ends.map(|is_end| if is_end { reach } else { 0.0 });
        let page = edge.bounds.outset(outside);
        let clip = shapes::rounded_path(page, &Radii::default());
        items.push(DisplayItem::PushClip(clip));
        edge.bounds = edge.bounds.outset(outside.map(|distance| reach - distance));
    }
    for shadow in shadows {
        draw(items, shadow, edge);
    }
    if is_split {
        items.push(DisplayItem::PopClip);
    }
}

/// How far a shadow reaches out of its box at most.
fn reach(shadow: &BoxShadow) -> f32 {
    let [x, y] = shadow.offset;
    REACH / 2.0 * shadow.blur + shadow.spread.abs() + x.abs().max(y.abs()) + 1.0
}

/// Paints a shadow that `hole` cuts out.
fn outer_shadow(items: &mut Vec<DisplayItem>, shadow: &BoxShadow, edge: Edge, hole: Option<Edge>) {
    let Some(shape) = edge.cast(shadow, shadow.spread) else {
        return;
    };
    if shadow.blur >= MIN_BLUR {
        let shape = Blurred::new(shape, shadow.blur);
        let around = shape.reach().union(edge.bounds);
        let mut area = shapes::rounded_path(around, &Radii::default());
        if let Some(hole) = hole {
            shapes::rounded_rect(&mut area.segments, hole.bounds, &hole.radii);
        }
        items.push(shape.item(area, around, shadow));
        return;
    }
    match hole {
        Some(hole) if is_inside(shadow) => push_ring(items, shape, hole, shadow),
        Some(hole) => {
            let around = shape.bounds.union(hole.bounds).outset([1.0; 4]);
            let clip = shapes::outside(around, hole.bounds, &hole.radii);
            items.push(DisplayItem::PushClip(clip));
            shapes::background(items, shape.bounds, &shape.radii, fill(shadow.color));
            items.push(DisplayItem::PopClip);
        }
        None => shapes::background(items, shape.bounds, &shape.radii, fill(shadow.color)),
    }
}

fn inset_shadow(items: &mut Vec<DisplayItem>, shadow: &BoxShadow, edge: Edge) {
    // The shadow is what this shape leaves of the box.
    let Some(shape) = edge.cast(shadow, -shadow.spread) else {
        shapes::background(items, edge.bounds, &edge.radii, fill(shadow.color));
        return;
    };
    if shadow.blur >= MIN_BLUR {
        let area = shapes::rounded_path(edge.bounds, &edge.radii);
        items.push(Blurred::new(shape, shadow.blur).item(area, edge.bounds, shadow));
    } else if is_inside(shadow) {
        push_ring(items, edge, shape, shadow);
    } else {
        let clip = shapes::rounded_path(edge.bounds, &edge.radii);
        let around = Edge {
            bounds: shape.bounds.union(edge.bounds).outset([1.0; 4]),
            radii: Radii::default(),
        };
        items.push(DisplayItem::PushClip(clip));
        push_ring(items, around, shape, shadow);
        items.push(DisplayItem::PopClip);
    }
}

/// Whether the smaller one of a box and its shape stays inside of the other
/// one although the shadow has an offset.
fn is_inside(shadow: &BoxShadow) -> bool {
    let [x, y] = shadow.offset;
    (x * x + y * y).sqrt() <= shadow.spread
}

/// Fills what is inside of the first edge and outside of the second one.
fn push_ring(items: &mut Vec<DisplayItem>, outer: Edge, inner: Edge, shadow: &BoxShadow) {
    let mut path = shapes::rounded_path(outer.bounds, &outer.radii);
    shapes::rounded_rect(&mut path.segments, inner.bounds, &inner.radii);
    items.push(DisplayItem::Path(Box::new(FilledPath {
        path,
        rule: FillRule::EvenOdd,
        fill: fill(shadow.color),
    })));
}

impl Edge {
    /// The edge `distance` inside of this one, if anything is left.
    pub(super) fn inset(self, distance: f32) -> Option<Self> {
        Some(Self {
            bounds: self.bounds.inset([distance; 4])?,
            radii: self.radii.inset([distance; 4]),
        })
    }

    /// The shape that casts the shadow, `spread` larger than the box; `None`
    /// when nothing is left.
    fn cast(self, shadow: &BoxShadow, spread: f32) -> Option<Self> {
        let bounds = self.bounds.inset([-spread; 4])?;
        let [x, y] = shadow.offset;
        Some(Self {
            bounds: Bounds {
                x: bounds.x + x,
                y: bounds.y + y,
                ..bounds
            },
            radii: self.radii.spread(self.bounds, spread),
        })
    }
}

/// A blurred shape at its place on the page.
struct Blurred {
    shape: BlurredBox,
    x: f32,
    y: f32,
}

impl Blurred {
    fn new(Edge { bounds, radii }: Edge, blur: f32) -> Self {
        let round = |length: f32| (length * UNITS).round() / UNITS;
        let (width, height) = (round(bounds.width), round(bounds.height));
        let radii = Radii(radii.0.map(|(x, y)| (round(x), round(y)))).fit(width, height);
        Self {
            shape: BlurredBox {
                width,
                height,
                radii: radii.0,
                // CSS defines the blur as two standard deviations.
                deviation: round(blur / 2.0),
            },
            x: bounds.x,
            y: bounds.y,
        }
    }

    /// The box around everything that the blur reaches.
    fn reach(&self) -> Bounds {
        Bounds {
            x: self.x,
            y: self.y,
            width: self.shape.width,
            height: self.shape.height,
        }
        .outset([self.shape.reach(); 4])
    }

    /// The shadow in `area`, which has the bounds `around`.
    fn item(self, mut area: VectorPath, around: Bounds, shadow: &BoxShadow) -> DisplayItem {
        let Self { shape, x, y } = self;
        for segment in &mut area.segments {
            *segment = translated(*segment, -x, -y);
        }
        DisplayItem::Shadow(Box::new(ShadowItem {
            x,
            y,
            shape,
            area,
            bounds: [
                around.x - x,
                around.y - y,
                around.x + around.width - x,
                around.y + around.height - y,
            ],
            inset: shadow.inset,
            fill: fill(shadow.color),
        }))
    }
}

fn translated(segment: Segment, dx: f32, dy: f32) -> Segment {
    match segment {
        Segment::MoveTo(x, y) => Segment::MoveTo(x + dx, y + dy),
        Segment::LineTo(x, y) => Segment::LineTo(x + dx, y + dy),
        Segment::QuadTo(x1, y1, x, y) => Segment::QuadTo(x1 + dx, y1 + dy, x + dx, y + dy),
        Segment::CubicTo(x1, y1, x2, y2, x, y) => {
            Segment::CubicTo(x1 + dx, y1 + dy, x2 + dx, y2 + dy, x + dx, y + dy)
        }
        Segment::Close => Segment::Close,
    }
}
