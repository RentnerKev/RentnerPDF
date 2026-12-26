//! Soft shadows around and inside of boxes.

use std::cell::RefCell;

use super::super::canvas::Ink;
use super::{Error, Painter, rectangle, rgba};
use crate::display::ShadowItem;
use crate::geometry::{Affine, Point, Rect};
use crate::interpreter::{BlendMode, FillRule};
use crate::shadow::{BlurredBox, BlurredRow};

/// The work to find the strength of a shadow at a pixel.
const BLUR_WORK: usize = 8;

/// A color faded by a blurred box.
struct ShadowInk {
    color: [u8; 4],
    shape: BlurredBox,
    inset: bool,
    /// From pixels to the coordinates of the box.
    to_shape: Affine,
    /// The last row of pixels, unless the box is turned.
    row: RefCell<Option<(usize, BlurredRow)>>,
}

impl ShadowInk {
    fn coverage(&self, x: usize, y: usize) -> f32 {
        let point = self.to_shape * Point::new(x as f64 + 0.5, y as f64 + 0.5);
        let row = || self.shape.row(point.y as f32);
        let [_, turn, ..] = self.to_shape.as_coeffs();
        if turn != 0.0 {
            return row().at(point.x as f32);
        }
        let mut last = self.row.borrow_mut();
        let (_, row) = match last.take() {
            Some(current) if current.0 == y => last.insert(current),
            _ => last.insert((y, row())),
        };
        row.at(point.x as f32)
    }
}

impl Ink for ShadowInk {
    fn uniform(&self) -> Option<[u8; 4]> {
        None
    }

    fn color(&self, x: usize, y: usize) -> [u8; 4] {
        let coverage = self.coverage(x, y).clamp(0.0, 1.0);
        let share = if self.inset { 1.0 - coverage } else { coverage };
        let [r, g, b, opacity] = self.color;
        [r, g, b, (f32::from(opacity) * share + 0.5) as u8]
    }
}

/// The area of a shadow on its page.
pub(super) fn shadow_area(item: &ShadowItem) -> Rect {
    let [left, top, right, bottom] = item.bounds;
    rectangle(item.x + left, item.y + top, right - left, bottom - top)
}

impl Painter<'_> {
    pub(super) fn shadow(&mut self, item: &ShadowItem, transform: Affine) -> Result<(), Error> {
        let to_page = transform * Affine::translate((f64::from(item.x), f64::from(item.y)));
        let determinant = to_page.determinant();
        let Some(area) = crate::output::vector_path(&item.area) else {
            return Ok(());
        };
        if determinant == 0.0 || !determinant.is_finite() {
            return Ok(());
        }
        let pixels = transform.transform_rect_bbox(shadow_area(item));
        self.canvas.charge_pixels(pixels, BLUR_WORK)?;
        let ink = ShadowInk {
            color: rgba(item.fill),
            shape: item.shape,
            inset: item.inset,
            to_shape: to_page.inverse(),
            row: RefCell::default(),
        };
        self.canvas
            .fill(&area, to_page, FillRule::EvenOdd, ink, BlendMode::Normal)
    }
}
