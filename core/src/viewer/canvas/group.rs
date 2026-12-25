//! Transparency groups and the backdrop that blended objects see.
//!
//! A group is drawn directly onto its backdrop where that gives the same result, otherwise
//! onto a transparent layer that is composited when the group ends. A layer only holds the
//! objects of its group. A non-isolated group blends them with everything below the group as
//! well, so [`Canvas::close_group`] composes that backdrop from the layers underneath.

use super::blend::paint_pixel;
#[cfg(not(rentnerpdf_layout_viewer))]
use super::blend::{blend_colors, multiply_alpha};
use super::pixels::{Layer, PixelRect, try_vec};
use super::{Canvas, MAX_STACK_DEPTH};
use crate::geometry::Rect;
use crate::interpreter::{BlendMode, SoftMask};
use crate::viewer::Error;

/// The entries of a group dictionary that select the backdrop of its objects.
#[derive(Clone, Copy, Default)]
pub(super) struct GroupKind {
    pub(super) isolated: bool,
    pub(super) knockout: bool,
}

pub(super) struct Group {
    /// How the layer of the group is composited. `None` draws directly onto the backdrop.
    layer: Option<Composite>,
    #[cfg_attr(rentnerpdf_layout_viewer, allow(dead_code))]
    kind: GroupKind,
}

struct Composite {
    opacity: u8,
    mode: BlendMode,
    #[cfg(not(rentnerpdf_layout_viewer))]
    mask: Option<std::rc::Rc<super::texture::Coverage>>,
}

impl Canvas<'_> {
    /// Whether an object with this blend mode finds its backdrop.
    pub(super) fn check_blending(&mut self, mode: BlendMode) -> Result<(), Error> {
        if mode == BlendMode::Normal {
            return Ok(());
        }
        for group in self.groups.iter().rev() {
            // Each object of a knockout group replaces the previous ones, which takes their
            // shapes in addition to their opacity.
            if group.kind.knockout {
                return Err(Error::UnsupportedContent);
            }
            if group.kind.isolated {
                if group.layer.is_some() {
                    return Ok(());
                }
                // The group was drawn directly onto its backdrop so far.
                self.needs_isolation = true;
                return Err(Error::UnsupportedContent);
            }
        }
        // A pattern cell is drawn before it is placed on the page.
        if self.is_cell {
            return Err(Error::UnsupportedContent);
        }
        Ok(())
    }

    /// Whether the page has to be drawn again with a layer for each isolated group.
    pub(in crate::viewer) fn needs_isolation(&self) -> bool {
        self.needs_isolation
    }

    /// Draw with the given blend mode.
    ///
    /// `draw` gets the blend mode that its pixels are composited with. `bounds` contains all
    /// of them.
    pub(super) fn blended(
        &mut self,
        mode: BlendMode,
        bounds: PixelRect,
        draw: impl FnOnce(&mut Self, BlendMode) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.check_blending(mode)?;
        if !self.needs_blend_layer(mode) {
            return draw(self, mode);
        }
        self.open_group(1.0, None, mode, GroupKind::default(), bounds)?;
        draw(self, BlendMode::Normal)?;
        self.close_group()
    }

    /// Whether the current layer does not contain the whole backdrop of a blended object.
    pub(super) fn needs_blend_layer(&self, mode: BlendMode) -> bool {
        mode != BlendMode::Normal && self.layers.last().is_some_and(|layer| !layer.isolated)
    }

    /// Begin a group that only has an opacity.
    pub(in crate::viewer) fn open_opacity_group(&mut self, opacity: f32) -> Result<(), Error> {
        self.opacity_group(opacity, self.active_clip_pixels())
    }

    /// Begin a group that only has an opacity and draws nothing outside of `area`.
    pub(in crate::viewer) fn open_opacity_group_in(
        &mut self,
        opacity: f32,
        area: Rect,
    ) -> Result<(), Error> {
        let bounds = PixelRect::from_rect(area, self.size).intersect(self.active_clip_pixels());
        self.opacity_group(opacity, bounds)
    }

    fn opacity_group(&mut self, opacity: f32, bounds: PixelRect) -> Result<(), Error> {
        let composite = (opacity < 1.0).then(|| Composite {
            opacity: alpha(opacity),
            mode: BlendMode::Normal,
            #[cfg(not(rentnerpdf_layout_viewer))]
            mask: None,
        });
        self.push_group(composite, GroupKind::default(), bounds)
    }

    pub(super) fn open_group(
        &mut self,
        opacity: f32,
        mask: Option<&SoftMask<'_>>,
        mode: BlendMode,
        kind: GroupKind,
        bounds: PixelRect,
    ) -> Result<(), Error> {
        self.check_blending(mode)?;
        if opacity >= 1.0
            && mask.is_none()
            && mode == BlendMode::Normal
            && !(kind.isolated && self.isolate_groups)
        {
            return self.push_group(None, kind, bounds);
        }
        let parent = self.layers.last().ok_or(Error::InvalidPdf)?.bbox;
        let bounds = bounds
            .intersect(self.active_clip_pixels())
            .intersect(parent);
        let mask = mask
            .filter(|_| !bounds.is_empty())
            .map(|mask| self.soft_mask(mask, bounds))
            .transpose()?;
        #[cfg(rentnerpdf_layout_viewer)]
        let _ = mask;
        let composite = Composite {
            opacity: alpha(opacity),
            mode,
            #[cfg(not(rentnerpdf_layout_viewer))]
            mask,
        };
        self.push_group(Some(composite), kind, bounds)
    }

    fn push_group(
        &mut self,
        layer: Option<Composite>,
        kind: GroupKind,
        bounds: PixelRect,
    ) -> Result<(), Error> {
        if self.groups.len() >= MAX_STACK_DEPTH {
            return Err(Error::Limit);
        }
        if layer.is_some() {
            let parent = self.layers.last().ok_or(Error::InvalidPdf)?.bbox;
            let layer = self.layer(bounds.intersect(parent), [0; 4], kind.isolated)?;
            self.layers.push(layer);
        }
        self.groups.push(Group { layer, kind });
        Ok(())
    }

    /// Allocate a layer within the budget for rasters.
    pub(super) fn layer(
        &mut self,
        bbox: PixelRect,
        color: [u8; 4],
        isolated: bool,
    ) -> Result<Layer, Error> {
        let pixels = bbox.pixels();
        let bytes = pixels.saturating_mul(4);
        self.reserve_bytes(bytes)?;
        self.budget.charge(pixels)?;
        let data = try_vec(pixels, color)?;
        self.layer_bytes = self.layer_bytes.saturating_add(bytes);
        Ok(Layer {
            bbox,
            data,
            isolated,
        })
    }

    pub(in crate::viewer) fn close_group(&mut self) -> Result<(), Error> {
        let group = self.groups.pop().ok_or(Error::InvalidPdf)?;
        let Some(composite) = group.layer else {
            return Ok(());
        };
        let layer = self.layers.pop().ok_or(Error::InvalidPdf)?;
        self.layer_bytes = self.layer_bytes.saturating_sub(layer.bytes());
        let Composite { opacity, mode, .. } = composite;
        if opacity == 0 || layer.bbox.is_empty() {
            return Ok(());
        }
        #[cfg(not(rentnerpdf_layout_viewer))]
        if composite.mask.is_some() || self.needs_blend_layer(mode) {
            return self.composite(&layer, &composite);
        }
        let parent = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        let overlap = layer.bbox.intersect(parent.bbox);
        if overlap.is_empty() {
            return Ok(());
        }
        self.budget.charge(overlap.pixels())?;
        for y in overlap.y_range() {
            self.budget.check_cancel()?;
            let source = layer.row(y, overlap.x_range());
            let target = parent.row_mut(y, overlap.x_range());
            for (dest, &source) in target.iter_mut().zip(source) {
                if source[3] != 0 {
                    paint_pixel(dest, source, opacity, mode);
                }
            }
        }
        Ok(())
    }

    /// Composite a layer through a soft mask or over a backdrop that spans several layers.
    #[cfg(not(rentnerpdf_layout_viewer))]
    fn composite(&mut self, layer: &Layer, composite: &Composite) -> Result<(), Error> {
        let Composite {
            opacity,
            mode,
            mask,
        } = composite;
        // A blended object sees the layers down to the one of the nearest isolated group.
        let spread = self.needs_blend_layer(*mode);
        let base = self
            .layers
            .iter()
            .rposition(|layer| layer.isolated)
            .ok_or(Error::InvalidPdf)?;
        let below = if spread { self.layers.len() - base } else { 0 };
        let parent = self.layers.last().ok_or(Error::InvalidPdf)?;
        let overlap = layer.bbox.intersect(parent.bbox);
        if overlap.is_empty() {
            return Ok(());
        }
        self.budget
            .charge(overlap.pixels().saturating_mul(1 + below))?;
        let mut backdrop = try_vec(if spread { overlap.width() } else { 0 }, [0; 4])?;
        for y in overlap.y_range() {
            self.budget.check_cancel()?;
            if spread {
                backdrop.fill([0; 4]);
                for below in &self.layers[base..] {
                    for (color, &source) in backdrop.iter_mut().zip(below.row(y, overlap.x_range()))
                    {
                        paint_pixel(color, source, 255, BlendMode::Normal);
                    }
                }
            }
            let source = layer.row(y, overlap.x_range());
            let target = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
            let target = target.row_mut(y, overlap.x_range());
            for (index, (dest, &source)) in target.iter_mut().zip(source).enumerate() {
                if source[3] == 0 {
                    continue;
                }
                let coverage = mask.as_ref().map_or(*opacity, |mask| {
                    multiply_alpha(*opacity, mask.at(overlap.x0 + index, y))
                });
                match backdrop.get(index) {
                    Some(&backdrop) => paint_pixel(
                        dest,
                        blend_colors(backdrop, source, *mode),
                        coverage,
                        BlendMode::Normal,
                    ),
                    None => paint_pixel(dest, source, coverage, *mode),
                }
            }
        }
        Ok(())
    }
}

fn alpha(opacity: f32) -> u8 {
    (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}
