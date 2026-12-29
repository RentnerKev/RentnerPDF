//! Paints the image behind a box or a page.

use super::shapes::{self, Bounds, Radii};
use crate::display::{Clip, DisplayItem, ImageItem, TiledImage};
use crate::layout::background::BackgroundImage;
use crate::layout::flow::EPSILON;

/// Paints `image` behind the border box `bounds` with corners `radii`;
/// `area` is the box it is placed in.
pub(super) fn image(
    items: &mut Vec<DisplayItem>,
    bounds: Bounds,
    radii: &Radii,
    image: &BackgroundImage,
    area: Bounds,
    path: String,
) {
    let edges = |bounds: Bounds| {
        [
            bounds.x,
            bounds.y,
            bounds.x + bounds.width,
            bounds.y + bounds.height,
        ]
    };
    let visible = edges(bounds);
    let Some(placement) = image.place(edges(area), visible) else {
        return;
    };
    let (x, y) = (placement.x, placement.y);
    // The part of the box with images in it.
    let [mut left, mut top, mut right, mut bottom] = visible;
    if x.is_single {
        (left, right) = (left.max(x.start), right.min(x.end()));
    }
    if y.is_single {
        (top, bottom) = (top.max(y.start), bottom.min(y.end()));
    }
    let is_single = x.is_single && y.is_single;
    let is_cut = x.start < left - EPSILON
        || y.start < top - EPSILON
        || x.end() > right + EPSILON
        || y.end() > bottom + EPSILON;
    let is_round = !radii.is_zero();
    if is_round {
        items.push(DisplayItem::PushClip(shapes::rounded_path(bounds, radii)));
    }
    let clip = Clip {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    };
    let item = ImageItem {
        asset: image.asset,
        x: x.start,
        y: y.start,
        width: x.size,
        height: y.size,
        clip: (is_single && is_cut && !is_round).then_some(clip.clone()),
        path,
    };
    items.push(if is_single {
        DisplayItem::Image(Box::new(item))
    } else {
        DisplayItem::Tiles(Box::new(TiledImage {
            image: item,
            step: [x.step, y.step],
            area: clip,
        }))
    });
    if is_round {
        items.push(DisplayItem::PopClip);
    }
}
