//! Tiling patterns.

use crate::geometry::{Affine, Point, Vec2};
use crate::interpreter::pattern::TilingPattern;
use crate::viewer::Error;
use crate::viewer::canvas::blend::multiply_alpha;
use crate::viewer::canvas::{Canvas, Layer, PixelRect};

use super::Source;
use super::shading::{POSITION_WORK, pixel_center};
use super::surface::{CONTENT_WORK, Surface};

/// Up to this number of cells is drawn cell by cell in the resolution of the page.
const MAX_DIRECT_CELLS: f64 = 64.0;
/// The number of overlapping cells that may contribute to one tile.
const MAX_TILE_CELLS: f64 = 1024.0;
/// The work to interpret one byte of the cell content.
const BYTE_WORK: usize = 8;

/// One period of a tiling pattern.
pub(super) struct Tile {
    layer: Layer,
    to_tile: Affine,
    /// Whether the tile repeats along each axis.
    repeat: [bool; 2],
    opacity: u8,
}

impl Tile {
    pub(super) fn bytes(&self) -> usize {
        self.layer.bytes()
    }

    /// Interpolate between the four pixels of the tile around the center of a page pixel.
    pub(super) fn color(&self, x: usize, y: usize) -> [u8; 4] {
        let position = self.to_tile * pixel_center(x, y) - Vec2::new(0.5, 0.5);
        let (left, top) = (position.x.floor(), position.y.floor());
        let (right_weight, bottom_weight) = (position.x - left, position.y - top);
        let (left, top) = (left as i64, top as i64);
        let mut sum = [0.0; 4];
        for (row, vertical) in [(top, 1.0 - bottom_weight), (top + 1, bottom_weight)] {
            for (column, horizontal) in [(left, 1.0 - right_weight), (left + 1, right_weight)] {
                let weight = vertical * horizontal;
                let [red, green, blue, alpha] = self.pixel(column, row);
                let weight = weight * f64::from(alpha);
                sum[0] += f64::from(red) * weight;
                sum[1] += f64::from(green) * weight;
                sum[2] += f64::from(blue) * weight;
                sum[3] += weight;
            }
        }
        let [red, green, blue, alpha] = sum;
        if alpha <= 0.0 {
            return [0; 4];
        }
        let [red, green, blue] =
            [red, green, blue].map(|component| (component / alpha).round() as u8);
        [
            red,
            green,
            blue,
            multiply_alpha(alpha.round() as u8, self.opacity),
        ]
    }

    fn pixel(&self, column: i64, row: i64) -> [u8; 4] {
        let wrap = |position: i64, size: usize, repeat: bool| {
            let size = size as i64;
            if repeat {
                position.rem_euclid(size.max(1))
            } else {
                // Pixels outside the layer are transparent.
                position.max(-1)
            }
        };
        let column = wrap(column, self.layer.bbox.width(), self.repeat[0]);
        let row = wrap(row, self.layer.bbox.height(), self.repeat[1]);
        match (usize::try_from(column), usize::try_from(row)) {
            (Ok(column), Ok(row)) => self.layer.pixel(column, row),
            _ => [0; 4],
        }
    }
}

/// The cells of a pattern along one axis of the pattern space.
#[derive(Clone, Copy)]
struct Axis {
    /// The area of the first cell.
    cell: (f64, f64),
    step: f64,
}

impl Axis {
    /// The first and the last cell that overlap the given area.
    fn cells(self, area: (f64, f64)) -> (f64, f64) {
        (
            ((area.0 - self.cell.1) / self.step).floor() + 1.0,
            ((area.1 - self.cell.0) / self.step).ceil() - 1.0,
        )
    }

    /// Whether no cell touches another one within the given range of cells.
    ///
    /// The antialiased edges of adjacent cells would show as a line.
    fn is_separate(self, (first, last): (f64, f64)) -> bool {
        first == last || self.cell.1 - self.cell.0 < self.step
    }

    /// The area of the tile, its size in pixels and whether it repeats.
    fn tile(self, visible: (f64, f64), scale: f64) -> ((f64, f64), f64, bool) {
        let start = visible.0 - 1.0 / scale;
        let end = visible.1 + 1.0 / scale;
        if end - start <= self.step {
            let size = ((end - start) * scale).ceil().max(1.0);
            ((start, start + size / scale), size, false)
        } else {
            // A whole number of pixels from the edge of a cell, so that adjacent cells
            // leave no line between them.
            let size = (self.step * scale).round().max(1.0);
            ((self.cell.0, self.cell.0 + self.step), size, true)
        }
    }
}

impl Canvas<'_> {
    pub(super) fn tiling(
        &mut self,
        pattern: &TilingPattern<'_>,
        bounds: PixelRect,
        is_stroke: bool,
    ) -> Result<Option<Source>, Error> {
        let matrix = pattern.matrix;
        let determinant = matrix.determinant();
        let cell = pattern.bbox.abs();
        let steps = [pattern.x_step, pattern.y_step].map(|step| f64::from(step).abs());
        if !matrix.is_finite()
            || !determinant.is_finite()
            || determinant == 0.0
            || !cell.is_finite()
            || cell.is_zero_area()
            || !steps.iter().all(|step| step.is_finite() && *step > 0.0)
        {
            return Ok(None);
        }
        let visible = matrix.inverse().transform_rect_bbox(bounds.rect());
        if !visible.is_finite() {
            return Ok(None);
        }
        let horizontal = Axis {
            cell: (cell.x0, cell.x1),
            step: steps[0],
        };
        let vertical = Axis {
            cell: (cell.y0, cell.y1),
            step: steps[1],
        };
        let columns = horizontal.cells((visible.x0, visible.x1));
        let rows = vertical.cells((visible.y0, visible.y1));
        if columns.0 > columns.1 || rows.0 > rows.1 {
            return Ok(None);
        }
        let mut content = Cells {
            pattern: pattern.clone(),
            work: pattern
                .content_len()
                .saturating_mul(BYTE_WORK)
                .saturating_add(CONTENT_WORK),
            steps,
            is_stroke,
        };
        // The context of a cell covers the cell instead of the page.
        content.pattern.ctx_bbox = cell;
        let opacity = (pattern.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;

        let count = (columns.1 - columns.0 + 1.0) * (rows.1 - rows.0 + 1.0);
        if count <= MAX_DIRECT_CELLS
            && horizontal.is_separate(columns)
            && vertical.is_separate(rows)
        {
            let surface = Surface {
                bbox: bounds,
                size: self.size,
                background: [0; 4],
                is_cell: true,
            };
            let layer = self.surface(surface, |canvas| {
                content.draw(canvas, matrix, columns, rows)
            })?;
            return Ok(Some(Source::Raster { layer, opacity }));
        }

        let [a, b, c, d, ..] = matrix.as_coeffs();
        let (x, width, repeat_x) = horizontal.tile((visible.x0, visible.x1), a.hypot(b));
        let (y, height, repeat_y) = vertical.tile((visible.y0, visible.y1), c.hypot(d));
        let to_tile = Affine::scale_non_uniform(width / (x.1 - x.0), height / (y.1 - y.0))
            * Affine::translate((-x.0, -y.0));
        if !to_tile.is_finite() {
            return Err(Error::Limit);
        }
        let size = (width as usize, height as usize);
        let surface = Surface {
            bbox: PixelRect::full(size),
            size,
            background: [0; 4],
            is_cell: true,
        };
        self.budget
            .charge(bounds.pixels().saturating_mul(POSITION_WORK))?;
        let layer = self.surface(surface, |canvas| {
            content.draw(canvas, to_tile, horizontal.cells(x), vertical.cells(y))
        })?;
        Ok(Some(Source::Tile(Tile {
            layer,
            to_tile: to_tile * matrix.inverse(),
            repeat: [repeat_x, repeat_y],
            opacity,
        })))
    }
}

struct Cells<'a> {
    pattern: TilingPattern<'a>,
    work: usize,
    steps: [f64; 2],
    is_stroke: bool,
}

impl Cells<'_> {
    /// Draw a range of cells. `transform` maps the pattern space to the current surface.
    fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        transform: Affine,
        (first_column, last_column): (f64, f64),
        (first_row, last_row): (f64, f64),
    ) -> Result<(), Error> {
        let columns = last_column - first_column + 1.0;
        let rows = last_row - first_row + 1.0;
        let cells = columns * rows;
        if cells.is_nan() || cells > MAX_TILE_CELLS {
            return Err(Error::Limit);
        }
        if !self.pattern.is_color {
            let color = if self.is_stroke {
                &self.pattern.stroke_paint
            } else {
                &self.pattern.non_stroking_paint
            };
            canvas.textures.cell_color = Some(color.clone());
        }
        let visible = canvas.layers.last().ok_or(Error::InvalidPdf)?.bbox.rect();
        for row in 0..rows as usize {
            for column in 0..columns as usize {
                let offset = Point::new(
                    (first_column + column as f64) * self.steps[0],
                    (first_row + row as f64) * self.steps[1],
                );
                let transform = transform * Affine::translate(offset.to_vec2());
                let area = transform.transform_rect_bbox(self.pattern.ctx_bbox);
                if area.x1 <= visible.x0
                    || area.x0 >= visible.x1
                    || area.y1 <= visible.y0
                    || area.y0 >= visible.y1
                {
                    continue;
                }
                canvas.budget.charge(self.work)?;
                self.pattern.interpret(canvas, transform, self.is_stroke);
                if canvas.error.is_some() {
                    // The surface returns the recorded error.
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}
