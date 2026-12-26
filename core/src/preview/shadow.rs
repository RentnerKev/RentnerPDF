//! Soft shadows for a canvas, which can blur the shadow of a path by itself.

use super::sink::{Sink, op};
use crate::display::ShadowItem;
use crate::geometry::BezPath;
use crate::geometry::matrix::Bounds;
use crate::output::vector_path;

/// Writes the place of the shape that casts the shadow, then the color, the
/// deviation of the blur, the rectangle that the shadow covers, the shape and
/// where the shadow is visible. All of it is relative to that place, and the
/// paths have the even-odd rule. Equal shadows have equal bytes up to the last
/// path, so that a canvas blurs them once.
pub(super) fn write(out: &mut Sink, item: &ShadowItem) {
    let shape = &item.shape;
    let reach = shape.reach();
    let mut cast = shape.outline(0.0);
    let [left, top, right, bottom] = if item.inset {
        // Without the rounding errors that would tell equal shadows apart.
        let bounds = item.bounds.map(|edge| (edge * 256.0).round() / 256.0);
        surround(&mut cast, item, bounds);
        bounds
    } else {
        [-reach, -reach, shape.width + reach, shape.height + reach]
    };
    out.u8(op::SHADOW);
    out.f32s(&[item.x, item.y]);
    out.fill(item.fill);
    out.f32s(&[shape.deviation, left, top, right - left, bottom - top]);
    out.path(Some(&cast));
    out.path(vector_path(&item.area).as_ref());
}

/// Adds a frame around the shape and the box, wider than the blur: an inset
/// shadow is what the shape leaves.
fn surround(cast: &mut BezPath, item: &ShadowItem, [left, top, right, bottom]: [f32; 4]) {
    let shape = &item.shape;
    let margin = shape.reach() + 1.0;
    let frame = Bounds::from_ltrb(
        left.min(0.0) - margin,
        top.min(0.0) - margin,
        right.max(shape.width) + margin,
        bottom.max(shape.height) + margin,
    );
    for element in frame.path().iter() {
        cast.push(element);
    }
}
