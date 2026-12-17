//! Separate rasters for soft masks and pattern cells.

use crate::viewer::Error;
use crate::viewer::canvas::{Canvas, Layer, PixelRect};

/// The work to start the interpreter for the content of a raster.
pub(super) const CONTENT_WORK: usize = 1 << 13;

/// A raster that is drawn separately from the page.
pub(super) struct Surface {
    /// The pixels it covers in its own coordinate system.
    pub(super) bbox: PixelRect,
    /// The size of the coordinate system.
    pub(super) size: (usize, usize),
    pub(super) background: [u8; 4],
    /// Whether the content is a pattern cell, whose backdrop is not known yet.
    pub(super) is_cell: bool,
}

impl Canvas<'_> {
    /// Draw onto a separate raster instead of the page.
    ///
    /// The bytes of the returned layer stay reserved until [`Canvas::release`].
    pub(super) fn surface(
        &mut self,
        surface: Surface,
        draw: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<Layer, Error> {
        self.budget.charge(CONTENT_WORK)?;
        self.nested(|canvas| {
            let base = canvas.layer(surface.bbox, surface.background, true)?;
            let size = std::mem::replace(&mut canvas.size, surface.size);
            let layers = std::mem::replace(&mut canvas.layers, vec![base]);
            let groups = std::mem::take(&mut canvas.groups);
            let clips = std::mem::take(&mut canvas.clips);
            let is_cell = std::mem::replace(&mut canvas.is_cell, surface.is_cell);
            let isolate_groups = std::mem::replace(&mut canvas.isolate_groups, true);
            let cell_color = canvas.textures.cell_color.take();

            let drawn = draw(canvas);

            canvas.size = size;
            let mut drawn_layers = std::mem::replace(&mut canvas.layers, layers);
            let open_groups = std::mem::replace(&mut canvas.groups, groups);
            canvas.clips = clips;
            canvas.is_cell = is_cell;
            canvas.isolate_groups = isolate_groups;
            canvas.textures.cell_color = cell_color;

            drawn?;
            // The device callbacks of the content record their errors.
            if let Some(error) = canvas.error.take() {
                return Err(error);
            }
            if !open_groups.is_empty() || drawn_layers.len() != 1 {
                return Err(Error::InvalidPdf);
            }
            drawn_layers.pop().ok_or(Error::InvalidPdf)
        })
    }

    /// Give back the bytes of a raster that is no longer used.
    pub(super) fn release(&mut self, bytes: usize) {
        self.layer_bytes = self.layer_bytes.saturating_sub(bytes);
    }
}
