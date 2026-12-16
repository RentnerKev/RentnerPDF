//! Soft masks, rendered once for the pixels that need them.

use std::rc::Rc;

use crate::interpreter::{CacheKey, MaskType, SoftMask};
use crate::viewer::Error;
use crate::viewer::canvas::blend::luminosity_of;
use crate::viewer::canvas::{Canvas, MAX_LAYER_BYTES, PixelRect, try_vec};

use super::surface::Surface;

/// The graphics state usually switches between few masks.
const MAX_MASKS: usize = 4;

/// The values of a soft mask.
pub(in crate::viewer::canvas) struct Coverage {
    bbox: PixelRect,
    data: Vec<u8>,
}

impl Coverage {
    /// The value at a pixel. The mask contains all pixels it was requested for.
    #[inline]
    pub(in crate::viewer::canvas) fn at(&self, x: usize, y: usize) -> u8 {
        if !self.bbox.contains_pixel(x, y) {
            return 0;
        }
        self.data[(y - self.bbox.y0) * self.bbox.width() + (x - self.bbox.x0)]
    }
}

/// The soft masks of the last objects, the latest one at the end.
#[derive(Default)]
pub(super) struct Masks(Vec<(u128, Rc<Coverage>)>);

impl Masks {
    /// Remove the oldest mask that no open group is composited with.
    fn evict(&mut self) -> Option<Rc<Coverage>> {
        let index = self
            .0
            .iter()
            .position(|(_, mask)| Rc::strong_count(mask) == 1)?;
        Some(self.0.remove(index).1)
    }
}

impl Canvas<'_> {
    /// The values of a soft mask for all pixels within `bounds`.
    pub(in crate::viewer::canvas) fn soft_mask(
        &mut self,
        mask: &SoftMask<'_>,
        bounds: PixelRect,
    ) -> Result<Rc<Coverage>, Error> {
        let key = mask.cache_key();
        let mut area = bounds;
        for (known, coverage) in &self.textures.masks.0 {
            if *known == key {
                if coverage.bbox.contains(bounds) {
                    return Ok(coverage.clone());
                }
                // Further objects with the same mask are likely.
                area = self.layers.first().ok_or(Error::InvalidPdf)?.bbox;
            }
        }
        // The colors of the mask take four bytes for each pixel, its values another one.
        let needed = area.pixels().saturating_mul(5);
        while self.textures.masks.0.len() >= MAX_MASKS
            || self.layer_bytes.saturating_add(needed) > MAX_LAYER_BYTES
        {
            let Some(evicted) = self.textures.masks.evict() else {
                break;
            };
            self.release(evicted.data.len());
        }

        let is_luminosity = mask.mask_type() == MaskType::Luminosity;
        let background = if is_luminosity {
            let [red, green, blue, _] = mask.background_color().to_rgba().to_rgba8();
            [red, green, blue, 255]
        } else {
            [0; 4]
        };
        let surface = Surface {
            bbox: area,
            size: self.size,
            background,
            is_cell: false,
        };
        let layer = self.surface(surface, |canvas| {
            mask.interpret(canvas);
            Ok(())
        })?;
        self.reserve_bytes(area.pixels())?;
        self.budget.charge(area.pixels())?;
        let mut data = try_vec(area.pixels(), 0u8)?;
        for (value, &color) in data.iter_mut().zip(&layer.data) {
            *value = if is_luminosity {
                luminosity_of(color)
            } else {
                color[3]
            };
        }
        self.release(layer.bytes());
        if let Some(function) = mask.transfer_function() {
            function.apply_to(&mut data);
        }
        self.layer_bytes = self.layer_bytes.saturating_add(data.len());
        let coverage = Rc::new(Coverage { bbox: area, data });
        self.textures.masks.0.push((key, coverage.clone()));
        Ok(coverage)
    }
}
