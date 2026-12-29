//! Device operations for the viewer's page raster.

mod blend;
mod clip;
mod device;
mod fill;
mod geometry;
mod glyphs;
mod group;
mod image;
mod ink;
mod pixels;
#[cfg(not(rentnerpdf_layout_viewer))]
mod texture;
#[cfg(rentnerpdf_layout_viewer)]
#[path = "canvas/texture_unsupported.rs"]
mod texture;

use std::sync::atomic::AtomicBool;

use clip::Clip;
use fill::solid;
pub(super) use glyphs::GlyphMasks;
use group::{Group, GroupKind};
pub(super) use ink::Ink;
use pixels::{Layer, PixelRect, try_vec};

use crate::geometry::{Affine, BezPath, Rect};
use crate::hash::FxHashMap;
use crate::interpreter::font::{Glyph, GlyphRun};
use crate::interpreter::{BlendMode, Device, DrawMode, DrawProps, FillRule, StrokeProps};
use crate::viewer::Error;
use crate::viewer::raster::{Budget, Scratch};

const MAX_LAYER_BYTES: usize = 128 * 1024 * 1024;
const MAX_STACK_DEPTH: usize = 64;
/// How deep patterns, soft masks and Type 3 glyphs may contain each other. Documents rarely
/// nest more than two of them.
const MAX_NESTING: usize = 8;
const MAX_CACHED_GLYPHS: usize = 2048;
/// The work to interpret a Type 3 glyph in addition to what it draws.
const TYPE3_WORK: usize = 1 << 10;

pub(super) struct Canvas<'a> {
    size: (usize, usize),
    layers: Vec<Layer>,
    groups: Vec<Group>,
    clips: Vec<Clip>,
    layer_bytes: usize,
    scratch: Scratch,
    glyph_cache: FxHashMap<(u128, u32), BezPath>,
    glyph_masks: GlyphMasks,
    budget: Budget<'a>,
    error: Option<Error>,
    /// Whether isolated groups get a layer even if they have no opacity, mask or blend mode.
    isolate_groups: bool,
    needs_isolation: bool,
    /// Whether the content is a pattern cell.
    is_cell: bool,
    /// How many patterns, soft masks and Type 3 glyphs contain the current content.
    nesting: usize,
    textures: texture::Textures,
}

/// What a path operator paints.
enum Shape<'a> {
    Fill(&'a BezPath, FillRule),
    Rect(Rect),
    Stroke(&'a BezPath, &'a StrokeProps),
}

impl<'a> Canvas<'a> {
    pub(super) fn new(
        width: usize,
        height: usize,
        pixels: usize,
        background: [u8; 4],
        isolate_groups: bool,
        cancel: Option<&'a AtomicBool>,
    ) -> Result<Self, Error> {
        let base_bytes = pixels.saturating_mul(4);
        if base_bytes > MAX_LAYER_BYTES {
            return Err(Error::Limit);
        }
        let data = try_vec(pixels, background)?;
        Ok(Self {
            size: (width, height),
            layers: vec![Layer {
                bbox: PixelRect::full((width, height)),
                data,
                isolated: true,
            }],
            groups: Vec::new(),
            clips: Vec::new(),
            layer_bytes: base_bytes,
            scratch: Scratch::default(),
            glyph_cache: FxHashMap::default(),
            glyph_masks: GlyphMasks::default(),
            budget: Budget::new(cancel),
            error: None,
            isolate_groups,
            needs_isolation: false,
            is_cell: false,
            nesting: 0,
            textures: texture::Textures::default(),
        })
    }

    /// A transparent canvas for an image that this one repeats.
    pub(super) fn tile(&mut self, width: usize, height: usize) -> Result<Self, Error> {
        let pixels = width.saturating_mul(height);
        self.reserve_bytes(pixels.saturating_mul(4))?;
        self.budget.charge(pixels)?;
        Self::new(width, height, pixels, [0; 4], true, self.budget.cancel())
    }

    /// Start with the glyph masks of the pages before.
    pub(super) fn set_glyph_masks(&mut self, masks: GlyphMasks) {
        self.glyph_masks = masks;
    }

    /// The glyph masks for the next page.
    pub(super) fn take_glyph_masks(&mut self) -> GlyphMasks {
        std::mem::take(&mut self.glyph_masks).next_page()
    }

    pub(super) fn finish(mut self) -> Result<Vec<u8>, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.budget.check_cancel()?;
        if !self.groups.is_empty() || self.layers.len() != 1 {
            return Err(Error::InvalidPdf);
        }
        Ok(self
            .layers
            .pop()
            .ok_or(Error::InvalidPdf)?
            .data
            .into_flattened())
    }

    fn full_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size.0 as f64, self.size.1 as f64)
    }

    fn reserve_bytes(&self, extra_bytes: usize) -> Result<(), Error> {
        if self.layer_bytes.saturating_add(extra_bytes) > MAX_LAYER_BYTES {
            return Err(Error::Limit);
        }
        Ok(())
    }

    fn ready(&mut self) -> bool {
        if self.error.is_some() {
            return false;
        }
        let charge = self.budget.charge(1);
        self.record(charge);
        self.error.is_none()
    }

    fn record(&mut self, result: Result<(), Error>) {
        if self.error.is_none() {
            self.error = result.err();
        }
    }

    /// Draw content that can contain further content of its kind.
    fn nested<T>(&mut self, draw: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        if self.nesting >= MAX_NESTING {
            return Err(Error::Limit);
        }
        self.nesting += 1;
        let result = draw(self);
        self.nesting -= 1;
        result
    }

    fn draw(
        &mut self,
        path: &BezPath,
        props: &DrawProps<'_>,
        mode: &DrawMode,
    ) -> Result<(), Error> {
        match mode {
            DrawMode::Fill(rule) => self.draw_shape(&Shape::Fill(path, *rule), props),
            DrawMode::Stroke(style) => self.draw_shape(&Shape::Stroke(path, style), props),
            DrawMode::Invisible => Ok(()),
        }
    }

    fn draw_shape(&mut self, shape: &Shape<'_>, props: &DrawProps<'_>) -> Result<(), Error> {
        let transform = props.transform;
        let solid = props
            .soft_mask
            .is_none()
            .then(|| solid(&props.paint))
            .flatten();
        if let Some(rgba) = solid
            && props.blend_mode == BlendMode::Normal
        {
            return self.paint(shape, transform, rgba, BlendMode::Normal);
        }
        let is_clipped = self.clip_shading(&props.paint)?;
        let bounds = self.shape_bounds(shape, transform);
        if !bounds.is_empty() {
            self.blended(props.blend_mode, bounds, |canvas, blend| {
                if let Some(rgba) = solid {
                    return canvas.paint(shape, transform, rgba, blend);
                }
                let is_stroke = matches!(shape, Shape::Stroke(..));
                let mask = props.soft_mask.as_ref();
                let Some(texture) = canvas.texture(&props.paint, mask, bounds, is_stroke)? else {
                    return Ok(());
                };
                canvas.paint(shape, transform, &texture, blend)?;
                canvas.discard(texture);
                Ok(())
            })?;
        }
        if is_clipped {
            self.remove_clip()?;
        }
        Ok(())
    }

    fn paint(
        &mut self,
        shape: &Shape<'_>,
        transform: Affine,
        ink: impl Ink,
        blend: BlendMode,
    ) -> Result<(), Error> {
        match *shape {
            Shape::Fill(path, rule) => self.fill(path, transform, rule, ink, blend),
            Shape::Rect(rect) => self.fill_rect(rect, transform, ink, blend),
            Shape::Stroke(path, style) => self.stroke(path, transform, style, ink, blend),
        }
    }

    /// The pixels that a shape can cover within the clip.
    fn shape_bounds(&self, shape: &Shape<'_>, transform: Affine) -> PixelRect {
        let area = match *shape {
            Shape::Fill(path, _) => path.control_box(),
            Shape::Rect(rect) => rect.abs(),
            Shape::Stroke(path, style) => {
                // Square caps and miters extend beyond half the line width.
                let reach = f64::from(style.line_width.abs()) / 2.0
                    * f64::from(style.miter_limit).max(std::f64::consts::SQRT_2);
                path.control_box().inflate(reach, reach)
            }
        };
        let area = transform.transform_rect_bbox(area);
        let visible = self.drawable_pixels();
        if !area.is_finite() {
            return visible;
        }
        PixelRect::from_rect(area.inflate(1.0, 1.0), self.size).intersect(visible)
    }

    /// The pixels of the current layer within the clip.
    fn drawable_pixels(&self) -> PixelRect {
        let clip = self.active_clip_pixels();
        self.layers
            .last()
            .map_or(clip, |layer| clip.intersect(layer.bbox))
    }

    pub(super) fn charge(&mut self, work: usize) -> Result<(), Error> {
        self.budget.charge(work)
    }

    /// Charges `work` for every visible pixel of `area`.
    pub(super) fn charge_pixels(&mut self, area: Rect, work: usize) -> Result<(), Error> {
        let bounds = PixelRect::from_rect(area, self.size).intersect(self.active_clip_pixels());
        self.budget.charge(bounds.pixels().saturating_mul(work))
    }

    fn glyph_run<'pdf>(
        &mut self,
        run: &GlyphRun<'_, 'pdf>,
        mut props: DrawProps<'pdf>,
        mode: &DrawMode,
    ) -> Result<(), Error>
    where
        Self: Device<'pdf>,
    {
        // The objects of a Type 3 glyph are composited as one object.
        let is_composite = (props.blend_mode != BlendMode::Normal || props.soft_mask.is_some())
            && run
                .glyphs()
                .iter()
                .any(|glyph| matches!(&**glyph, Glyph::Type3(_)));
        if !is_composite && !self.needs_blend_layer(props.blend_mode) {
            self.check_blending(props.blend_mode)?;
            return self.glyphs(run, &props, mode);
        }
        let mask = props.soft_mask.take();
        let blend = std::mem::take(&mut props.blend_mode);
        let bounds = self.drawable_pixels();
        self.open_group(1.0, mask.as_ref(), blend, GroupKind::default(), bounds)?;
        self.glyphs(run, &props, mode)?;
        self.close_group()
    }

    fn glyphs<'pdf>(
        &mut self,
        run: &GlyphRun<'_, 'pdf>,
        props: &DrawProps<'pdf>,
        mode: &DrawMode,
    ) -> Result<(), Error>
    where
        Self: Device<'pdf>,
    {
        // Filled text composites cached glyph coverage. Other modes, patterns and
        // glyphs too large for a mask are drawn as one path.
        let filled = match *mode {
            DrawMode::Fill(rule) if props.soft_mask.is_none() => {
                solid(&props.paint).map(|rgba| (rule, rgba))
            }
            _ => None,
        };
        let mut path = BezPath::new();
        for glyph in run.glyphs() {
            if !self.ready() {
                return Ok(());
            }
            match &**glyph {
                Glyph::Outline(outline) => {
                    let Some(key) = outline.outline_key() else {
                        continue;
                    };
                    if let Some((rule, rgba)) = filled {
                        let device = props.transform * glyph.transform();
                        if self.fill_glyph(outline, key, device, rule, rgba, props.blend_mode)? {
                            continue;
                        }
                    }
                    let outline_path = if let Some(cached) = self.glyph_cache.get(&key) {
                        cached
                    } else {
                        let decoded = outline.outline();
                        if self.glyph_cache.len() < MAX_CACHED_GLYPHS {
                            self.glyph_cache.entry(key).or_insert(decoded)
                        } else {
                            self.budget.charge(decoded.elements().len())?;
                            path.extend(glyph.transform() * decoded);
                            continue;
                        }
                    };
                    self.budget.charge(outline_path.elements().len())?;
                    let xform = glyph.transform();
                    path.extend(outline_path.iter().map(|el| xform * el));
                }
                Glyph::Type3(type3) => {
                    let mut type3 = std::borrow::Cow::Borrowed(&**type3);
                    let compositing = &type3.state.compositing;
                    if compositing.soft_mask.is_some()
                        || compositing.blend_mode != BlendMode::Normal
                    {
                        // The group of the run applies them.
                        let compositing = &mut type3.to_mut().state.compositing;
                        compositing.soft_mask = None;
                        compositing.blend_mode = BlendMode::Normal;
                    }
                    self.budget.charge(TYPE3_WORK)?;
                    self.nested(|canvas| {
                        type3.interpret(canvas, props.transform, glyph.transform(), &props.paint);
                        Ok(())
                    })?;
                }
            }
        }
        if path.is_empty() {
            return Ok(());
        }
        self.draw(&path, props, mode)
    }
}

#[inline]
fn is_invisible(ink: &impl Ink) -> bool {
    ink.uniform().is_some_and(|rgba| rgba[3] == 0)
}
