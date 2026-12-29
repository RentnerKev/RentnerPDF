//! Images repeated behind boxes.

use super::super::canvas::Ink;
use super::{Error, Painter, rectangle};
use crate::display::TiledImage;
use crate::geometry::{Affine, Point};
use crate::interpreter::BlendMode;

/// The longest side of a tile in pixels.
const MAX_TILE_SIDE: f64 = 4096.0;
/// The work to find the color of a pixel.
const TILE_WORK: usize = 4;

/// One image with the gap to the next ones, drawn in the resolution of the
/// page.
struct TileInk {
    rgba: Vec<u8>,
    size: [usize; 2],
    /// From pixels of the page to pixels of the tile.
    to_tile: Affine,
}

impl Ink for TileInk {
    fn uniform(&self) -> Option<[u8; 4]> {
        None
    }

    fn color(&self, x: usize, y: usize) -> [u8; 4] {
        let point = self.to_tile * Point::new(x as f64 + 0.5, y as f64 + 0.5);
        let [columns, rows] = self.size;
        let wrap = |position: f64, size: usize| {
            (position.rem_euclid(size as f64) as usize).min(size.saturating_sub(1))
        };
        let start = (wrap(point.y, rows) * columns + wrap(point.x, columns)) * 4;
        self.rgba
            .get(start..start + 4)
            .and_then(|pixel| pixel.try_into().ok())
            .unwrap_or_default()
    }
}

impl Painter<'_> {
    pub(super) fn tiles(&mut self, item: &TiledImage, transform: Affine) -> Result<(), Error> {
        let area = &item.area;
        let rect = rectangle(area.x, area.y, area.width, area.height);
        let [a, b, c, d, ..] = transform.as_coeffs();
        let step = item.step.map(f64::from);
        let sides = [step[0] * a.hypot(b), step[1] * c.hypot(d)];
        let determinant = transform.determinant();
        if determinant == 0.0 || !determinant.is_finite() || !sides.iter().all(|x| x.is_finite()) {
            return Ok(());
        }
        // Whole pixels, so that no line shows between the images.
        let sides = sides.map(|side| side.round().clamp(1.0, MAX_TILE_SIDE));
        let scale = Affine::scale_non_uniform(sides[0] / step[0], sides[1] / step[1]);
        let size = sides.map(|side| side as usize);
        self.canvas
            .charge_pixels(transform.transform_rect_bbox(rect), TILE_WORK)?;

        let tile = self.canvas.tile(size[0], size[1])?;
        let page = std::mem::replace(&mut self.canvas, tile);
        let cell = item.cell();
        let start = Affine::translate((-f64::from(cell.x), -f64::from(cell.y)));
        let drawn = self.image(&item.image, scale * start);
        let tile = std::mem::replace(&mut self.canvas, page);
        drawn?;
        let ink = TileInk {
            rgba: tile.finish()?,
            size,
            to_tile: scale * start * transform.inverse(),
        };
        self.canvas
            .fill_rect(rect, transform, ink, BlendMode::Normal)
    }
}
