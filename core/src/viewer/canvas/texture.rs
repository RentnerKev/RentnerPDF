//! Patterns and soft masks, evaluated for each pixel of the shape they paint.

mod mask;
mod mesh;
mod shading;
mod surface;
mod tiling;

use std::rc::Rc;

pub(super) use mask::Coverage;
use mask::Masks;
use shading::{Gradient, Sampled};
use tiling::Tile;

use super::Canvas;
use super::blend::multiply_alpha;
use super::ink::Ink;
use super::pixels::{Layer, PixelRect};
use crate::interpreter::color::Color;
use crate::interpreter::pattern::Pattern;
use crate::interpreter::{Paint, SoftMask};
use crate::viewer::Error;

/// What the textures of a page have in common.
#[derive(Default)]
pub(super) struct Textures {
    masks: Masks,
    /// The color of the uncolored pattern cell that is being drawn.
    cell_color: Option<Color>,
}

impl Textures {
    /// The paint of text in an uncolored pattern cell, where the interpreter leaves the
    /// paint unchanged.
    pub(super) fn cell_paint<'a>(&self) -> Option<Paint<'a>> {
        self.cell_color.clone().map(Paint::Color)
    }
}

/// The paint and the soft mask of one shape.
pub(super) struct Texture {
    source: Source,
    mask: Option<Rc<Coverage>>,
}

enum Source {
    Solid([u8; 4]),
    Gradient(Gradient),
    Sampled(Box<Sampled>),
    /// A raster with the pixels of the page.
    Raster {
        layer: Layer,
        opacity: u8,
    },
    Tile(Tile),
}

impl Ink for &Texture {
    fn uniform(&self) -> Option<[u8; 4]> {
        None
    }

    fn color(&self, x: usize, y: usize) -> [u8; 4] {
        let mut color = match &self.source {
            Source::Solid(color) => *color,
            Source::Gradient(gradient) => gradient.color(x, y),
            Source::Sampled(shading) => shading.color(x, y),
            Source::Raster { layer, opacity } => {
                let [red, green, blue, alpha] = layer.pixel(x, y);
                [red, green, blue, multiply_alpha(alpha, *opacity)]
            }
            Source::Tile(tile) => tile.color(x, y),
        };
        if let Some(mask) = &self.mask {
            color[3] = multiply_alpha(color[3], mask.at(x, y));
        }
        color
    }
}

impl Canvas<'_> {
    /// Prepare the paint and the soft mask of a shape within `bounds`.
    ///
    /// Returns `None` if the paint leaves the shape unpainted.
    pub(super) fn texture(
        &mut self,
        paint: &Paint<'_>,
        mask: Option<&SoftMask<'_>>,
        bounds: PixelRect,
        is_stroke: bool,
    ) -> Result<Option<Texture>, Error> {
        let source = match paint {
            Paint::Color(color) => Some(Source::Solid(color.to_rgba().to_rgba8())),
            Paint::Pattern(pattern) => match &**pattern {
                Pattern::Shading(pattern) => self.shading(pattern, bounds)?,
                Pattern::Tiling(pattern) => self.tiling(pattern, bounds, is_stroke)?,
            },
        };
        let Some(source) = source else {
            return Ok(None);
        };
        let mask = mask.map(|mask| self.soft_mask(mask, bounds)).transpose()?;
        Ok(Some(Texture { source, mask }))
    }

    /// Give back the rasters of a texture after its shape is drawn.
    pub(super) fn discard(&mut self, texture: Texture) {
        self.release(match texture.source {
            Source::Raster { layer, .. } => layer.bytes(),
            Source::Tile(tile) => tile.bytes(),
            Source::Solid(_) | Source::Gradient(_) | Source::Sampled(_) => 0,
        });
    }
}

/// Convert straight color components to bytes.
fn rgba8(color: [f32; 4]) -> [u8; 4] {
    color.map(|component| (component * 255.0 + 0.5) as u8)
}
