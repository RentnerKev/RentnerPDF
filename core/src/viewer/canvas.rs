//! Device operations for the viewer's page raster.

use std::ops::Range;
use std::sync::atomic::AtomicBool;

use crate::geometry::{Affine, BezPath, PathEl, Point, Rect, Stroke, stroke};
use crate::hash::FxHashMap;
use crate::interpreter::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, FillRule, FormGroup, Image, ImageData,
    ImageDrawProps, Paint, SoftMask, StrokeProps,
    font::{Glyph, GlyphRun},
    pattern::Pattern,
};

use crate::viewer::raster::{self, Budget, Scratch};
use crate::viewer::{Error, MAX_PIXELS};

mod blend;
mod glyphs;
mod group;
mod ink;
#[cfg(not(rentnerpdf_layout_viewer))]
mod texture;
#[cfg(rentnerpdf_layout_viewer)]
#[path = "canvas/texture_unsupported.rs"]
mod texture;

use blend::{multiply_alpha, paint_pixel};
pub(super) use glyphs::GlyphMasks;
use group::{Group, GroupKind};
pub(super) use ink::Ink;

const MAX_LAYER_BYTES: usize = 128 * 1024 * 1024;
const MAX_STACK_DEPTH: usize = 64;
/// How deep patterns, soft masks and Type 3 glyphs may contain each other. Documents rarely
/// nest more than two of them.
const MAX_NESTING: usize = 8;
const MAX_CACHED_GLYPHS: usize = 2048;
/// The work to interpret a Type 3 glyph in addition to what it draws.
const TYPE3_WORK: usize = 1 << 10;

#[derive(Clone, Copy)]
struct PixelRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl PixelRect {
    fn full(size: (usize, usize)) -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: size.0,
            y1: size.1,
        }
    }

    fn from_rect(rect: Rect, size: (usize, usize)) -> Self {
        let x0 = (rect.x0.floor() as usize).min(size.0);
        let x1 = (rect.x1.ceil() as usize).min(size.0);
        let y0 = (rect.y0.floor() as usize).min(size.1);
        let y1 = (rect.y1.ceil() as usize).min(size.1);
        if x0 >= x1 || y0 >= y1 {
            Self {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            Self { x0, y0, x1, y1 }
        }
    }

    fn intersect(self, other: Self) -> Self {
        let x0 = self.x0.max(other.x0);
        let y0 = self.y0.max(other.y0);
        let x1 = self.x1.min(other.x1);
        let y1 = self.y1.min(other.y1);
        if x0 >= x1 || y0 >= y1 {
            Self {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            Self { x0, y0, x1, y1 }
        }
    }

    fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn contains(self, other: Self) -> bool {
        self.intersect(other).pixels() == other.pixels()
    }

    fn contains_pixel(self, x: usize, y: usize) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }

    fn rect(self) -> Rect {
        Rect::new(
            self.x0 as f64,
            self.y0 as f64,
            self.x1 as f64,
            self.y1 as f64,
        )
    }

    fn width(self) -> usize {
        self.x1.saturating_sub(self.x0)
    }

    fn height(self) -> usize {
        self.y1.saturating_sub(self.y0)
    }

    fn pixels(self) -> usize {
        self.width().saturating_mul(self.height())
    }

    fn x_range(self) -> Range<usize> {
        self.x0..self.x1
    }

    fn y_range(self) -> Range<usize> {
        self.y0..self.y1
    }
}

struct Layer {
    bbox: PixelRect,
    data: Vec<[u8; 4]>,
    /// Whether blended objects only see the objects on this layer.
    isolated: bool,
}

impl Layer {
    fn bytes(&self) -> usize {
        self.data.len().saturating_mul(4)
    }

    /// The pixel at `x` and `y`, which is transparent outside the layer.
    #[inline]
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        if !self.bbox.contains_pixel(x, y) {
            return [0; 4];
        }
        self.data[(y - self.bbox.y0) * self.bbox.width() + (x - self.bbox.x0)]
    }

    /// The pixels of a row. The layer contains all of them.
    fn row(&self, y: usize, columns: Range<usize>) -> &[[u8; 4]] {
        let start = (y - self.bbox.y0) * self.bbox.width();
        &self.data[start + columns.start - self.bbox.x0..start + columns.end - self.bbox.x0]
    }

    #[inline(always)]
    fn row_mut(&mut self, y: usize, columns: Range<usize>) -> &mut [[u8; 4]] {
        let start = (y - self.bbox.y0) * self.bbox.width();
        &mut self.data[start + columns.start - self.bbox.x0..start + columns.end - self.bbox.x0]
    }

    #[inline]
    fn pixel_mut(&mut self, x: usize, y: usize) -> &mut [u8; 4] {
        let stride = self.bbox.width();
        &mut self.data[(y - self.bbox.y0) * stride + (x - self.bbox.x0)]
    }
}

enum Clip {
    Rect(Rect),
    Mask {
        rect: Rect,
        bbox: PixelRect,
        data: Vec<u8>,
    },
    RectOverMask {
        rect: Rect,
        mask_index: usize,
    },
}

impl Clip {
    fn rect(&self) -> Rect {
        match *self {
            Self::Rect(rect) | Self::Mask { rect, .. } | Self::RectOverMask { rect, .. } => rect,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Mask { data, .. } => data.len(),
            Self::Rect(_) | Self::RectOverMask { .. } => 0,
        }
    }
}

#[derive(Clone, Copy)]
struct ActiveClip<'a> {
    rect: Rect,
    mask: Option<(PixelRect, &'a [u8])>,
}

impl ActiveClip<'_> {
    /// Whether the clip leaves all of these pixels as they are.
    fn contains(&self, columns: Range<usize>, rows: Range<usize>) -> bool {
        self.mask.is_none()
            && self.rect.x0 <= columns.start as f64
            && self.rect.x1 >= columns.end as f64
            && self.rect.y0 <= rows.start as f64
            && self.rect.y1 >= rows.end as f64
    }

    #[inline]
    fn mask_coverage(&self, x: usize, y: usize, coverage: u8) -> u8 {
        match self.mask {
            Some((bbox, data)) => {
                if x < bbox.x0 || x >= bbox.x1 || y < bbox.y0 || y >= bbox.y1 {
                    return 0;
                }
                multiply_alpha(coverage, data[(y - bbox.y0) * bbox.width() + (x - bbox.x0)])
            }
            None => coverage,
        }
    }

    #[inline]
    fn coverage(&self, x: usize, y: usize, coverage: u8) -> u8 {
        if coverage == 0 {
            return 0;
        }
        let cov = self.mask_coverage(x, y, coverage);
        if cov == 0 {
            return 0;
        }
        let rx = rect_axis_coverage(self.rect.x0, self.rect.x1, x);
        let ry = rect_axis_coverage(self.rect.y0, self.rect.y1, y);
        if rx == 1.0 && ry == 1.0 {
            cov
        } else {
            multiply_alpha(cov, (rx * ry * 255.0).round() as u8)
        }
    }
}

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

    fn active_clip_rect(&self) -> Rect {
        self.clips
            .last()
            .map_or_else(|| self.full_rect(), Clip::rect)
    }

    fn active_clip_pixels(&self) -> PixelRect {
        match self.clips.last() {
            None => PixelRect::full(self.size),
            Some(Clip::Rect(rect)) => PixelRect::from_rect(*rect, self.size),
            Some(Clip::Mask { bbox, .. }) => *bbox,
            Some(Clip::RectOverMask { rect, mask_index }) => {
                let r = PixelRect::from_rect(*rect, self.size);
                match self.clips.get(*mask_index) {
                    Some(Clip::Mask { bbox, .. }) => r.intersect(*bbox),
                    _ => r,
                }
            }
        }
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

    /// Clip to the area of a shading, which can be smaller than the painted shape.
    fn clip_shading(&mut self, paint: &Paint<'_>) -> Result<bool, Error> {
        let Paint::Pattern(pattern) = paint else {
            return Ok(false);
        };
        let Pattern::Shading(pattern) = &**pattern else {
            return Ok(false);
        };
        let Some(path) = &pattern.shading.clip_path else {
            return Ok(false);
        };
        self.clip(&ClipPath {
            path: path.clone(),
            fill: FillRule::NonZero,
        })?;
        Ok(true)
    }

    pub(super) fn fill(
        &mut self,
        path: &BezPath,
        transform: Affine,
        rule: FillRule,
        ink: impl Ink,
        blend: BlendMode,
    ) -> Result<(), Error> {
        if is_invisible(&ink) {
            return Ok(());
        }
        let clip_pixels = self.active_clip_pixels();
        let layer_bbox = self.layers.last().ok_or(Error::InvalidPdf)?.bbox;
        let bounds = clip_pixels.intersect(layer_bbox);
        if bounds.is_empty() {
            return Ok(());
        }
        let clip = active_clip(&self.clips);
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        raster::fill(
            path,
            transform,
            rule,
            (bounds.x_range(), bounds.y_range()),
            &mut self.scratch,
            &mut self.budget,
            |x, y, coverage| {
                let cov = clip.map_or(coverage, |c| c.coverage(x, y, coverage));
                if cov != 0 {
                    paint_pixel(layer.pixel_mut(x, y), ink.color(x, y), cov, blend);
                }
            },
        )
    }

    pub(super) fn fill_rect(
        &mut self,
        rect: Rect,
        transform: Affine,
        ink: impl Ink,
        blend: BlendMode,
    ) -> Result<(), Error> {
        if is_invisible(&ink) {
            return Ok(());
        }
        let Some(transformed) = transform_axis_aligned_rect(rect, transform) else {
            use crate::geometry::Shape;
            return self.fill(&rect.to_path(0.0), transform, FillRule::NonZero, ink, blend);
        };
        if !transformed.x0.is_finite()
            || !transformed.y0.is_finite()
            || !transformed.x1.is_finite()
            || !transformed.y1.is_finite()
        {
            return Err(Error::InvalidPdf);
        }
        if transformed.x0 >= transformed.x1 || transformed.y0 >= transformed.y1 {
            return Ok(());
        }
        let clip_rect = self.active_clip_rect();
        let clipped = intersect_rects(transformed, clip_rect);
        if clipped.x0 >= clipped.x1 || clipped.y0 >= clipped.y1 {
            return Ok(());
        }
        let layer_bbox = self.layers.last().ok_or(Error::InvalidPdf)?.bbox;
        let bounds = PixelRect::from_rect(clipped, self.size)
            .intersect(self.active_clip_pixels())
            .intersect(layer_bbox);
        if bounds.is_empty() {
            return Ok(());
        }
        self.budget.charge(bounds.pixels())?;
        let mask = match self.clips.last() {
            Some(Clip::Mask { bbox, data, .. }) => Some((*bbox, data.as_slice())),
            Some(Clip::RectOverMask { mask_index, .. }) => match self.clips.get(*mask_index) {
                Some(Clip::Mask { bbox, data, .. }) => Some((*bbox, data.as_slice())),
                _ => None,
            },
            _ => None,
        };
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        let stride = layer.bbox.width();
        let lx0 = layer.bbox.x0;
        let ly0 = layer.bbox.y0;
        let opaque = ink
            .uniform()
            .filter(|rgba| rgba[3] == 255 && blend == BlendMode::Normal && mask.is_none());

        if let Some(rgba) = opaque {
            let ix0 = (clipped.x0.ceil() as usize).clamp(bounds.x0, bounds.x1);
            let ix1 = (clipped.x1.floor() as usize).clamp(bounds.x0, bounds.x1);
            let iy0 = (clipped.y0.ceil() as usize).clamp(bounds.y0, bounds.y1);
            let iy1 = (clipped.y1.floor() as usize).clamp(bounds.y0, bounds.y1);
            for y in bounds.y0..bounds.y1 {
                self.budget.check_cancel()?;
                let row_start = (y - ly0) * stride;
                let row = &mut layer.data[row_start..row_start + stride];
                if y >= iy0 && y < iy1 && ix0 < ix1 {
                    for x in bounds.x0..ix0 {
                        let cov =
                            (rect_axis_coverage(clipped.x0, clipped.x1, x) * 255.0).round() as u8;
                        if cov != 0 {
                            paint_pixel(&mut row[x - lx0], rgba, cov, BlendMode::Normal);
                        }
                    }
                    row[ix0 - lx0..ix1 - lx0].fill(rgba);
                    for x in ix1..bounds.x1 {
                        let cov =
                            (rect_axis_coverage(clipped.x0, clipped.x1, x) * 255.0).round() as u8;
                        if cov != 0 {
                            paint_pixel(&mut row[x - lx0], rgba, cov, BlendMode::Normal);
                        }
                    }
                } else {
                    let ry = rect_axis_coverage(clipped.y0, clipped.y1, y);
                    for x in bounds.x0..bounds.x1 {
                        let rx = rect_axis_coverage(clipped.x0, clipped.x1, x);
                        let cov = (rx * ry * 255.0).round() as u8;
                        if cov != 0 {
                            paint_pixel(&mut row[x - lx0], rgba, cov, BlendMode::Normal);
                        }
                    }
                }
            }
            return Ok(());
        }

        for y in bounds.y0..bounds.y1 {
            self.budget.check_cancel()?;
            let ry = rect_axis_coverage(clipped.y0, clipped.y1, y);
            let row_start = (y - ly0) * stride;
            let row = &mut layer.data[row_start..row_start + stride];
            for x in bounds.x0..bounds.x1 {
                let rx = rect_axis_coverage(clipped.x0, clipped.x1, x);
                let mut cov = if rx == 1.0 && ry == 1.0 {
                    255
                } else {
                    (rx * ry * 255.0).round() as u8
                };
                if let Some((mbbox, mdata)) = mask {
                    cov =
                        multiply_alpha(cov, mdata[(y - mbbox.y0) * mbbox.width() + (x - mbbox.x0)]);
                }
                if cov != 0 {
                    paint_pixel(&mut row[x - lx0], ink.color(x, y), cov, blend);
                }
            }
        }
        Ok(())
    }

    pub(super) fn stroke(
        &mut self,
        path: &BezPath,
        transform: Affine,
        style: &StrokeProps,
        ink: impl Ink,
        blend: BlendMode,
    ) -> Result<(), Error> {
        self.stroke_raw(
            path,
            transform,
            style.line_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
            style.dash_offset,
            &style.dash_array,
            ink,
            blend,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn stroke_raw(
        &mut self,
        path: &BezPath,
        transform: Affine,
        line_width: f32,
        line_cap: crate::geometry::Cap,
        line_join: crate::geometry::Join,
        miter_limit: f32,
        dash_offset: f32,
        dashes: &[f32],
        ink: impl Ink,
        blend: BlendMode,
    ) -> Result<(), Error> {
        if is_invisible(&ink) {
            return Ok(());
        }
        let [a, b, c, d, ..] = transform.as_coeffs();
        let scale = a.hypot(b).max(c.hypot(d));
        if !scale.is_finite() || scale == 0.0 {
            return Ok(());
        }
        // A PDF hairline occupies one device pixel.
        let width = if line_width == 0.0 {
            1.0 / scale
        } else {
            f64::from(line_width)
        };
        let style = Stroke::new(width)
            .with_cap(line_cap)
            .with_join(line_join)
            .with_miter_limit(f64::from(miter_limit))
            .with_dashes(
                f64::from(dash_offset),
                dashes.iter().copied().map(f64::from),
            );
        self.budget.charge(path.elements().len())?;
        let outline = stroke(path.iter(), &style, 0.125 / scale);
        self.fill(&outline, transform, FillRule::NonZero, ink, blend)
    }

    pub(super) fn clip_rect(&mut self, rect: Rect) -> Result<(), Error> {
        if self.clips.len() >= MAX_STACK_DEPTH {
            return Err(Error::Limit);
        }
        if !rect.x0.is_finite()
            || !rect.y0.is_finite()
            || !rect.x1.is_finite()
            || !rect.y1.is_finite()
        {
            return Err(Error::InvalidPdf);
        }
        let rect = Rect::new(
            rect.x0.min(rect.x1),
            rect.y0.min(rect.y1),
            rect.x0.max(rect.x1),
            rect.y0.max(rect.y1),
        );
        let intersected = intersect_rects(self.active_clip_rect(), rect);
        let next = match self.clips.last() {
            None | Some(Clip::Rect(_)) => Clip::Rect(intersected),
            Some(Clip::Mask { .. }) => Clip::RectOverMask {
                rect: intersected,
                mask_index: self.clips.len() - 1,
            },
            Some(Clip::RectOverMask { mask_index, .. }) => Clip::RectOverMask {
                rect: intersected,
                mask_index: *mask_index,
            },
        };
        self.clips.push(next);
        Ok(())
    }

    pub(super) fn clip(&mut self, clip_path: &ClipPath) -> Result<(), Error> {
        if let Some(rect) = axis_aligned_rect(&clip_path.path) {
            return self.clip_rect(rect);
        }
        if self.clips.len() >= MAX_STACK_DEPTH {
            return Err(Error::Limit);
        }
        let clip_rect = self.active_clip_rect();
        let clip_pixels = self.active_clip_pixels();
        let bbox = path_pixel_bounds(&clip_path.path, self.size).intersect(clip_pixels);
        if bbox.is_empty() {
            self.clips.push(Clip::Rect(Rect::ZERO));
            return Ok(());
        }
        let mask_pixels = bbox.pixels();
        self.reserve_bytes(mask_pixels)?;
        self.budget.charge(mask_pixels)?;
        let mut data = try_vec(mask_pixels, 0u8)?;
        let stride = bbox.width();
        let previous = active_clip(&self.clips);
        raster::fill(
            &clip_path.path,
            Affine::IDENTITY,
            clip_path.fill,
            (bbox.x_range(), bbox.y_range()),
            &mut self.scratch,
            &mut self.budget,
            |x, y, coverage| {
                // The rectangular coverage remains separate from the path mask.
                let cov = previous.map_or(coverage, |p| p.mask_coverage(x, y, coverage));
                if cov != 0 {
                    data[(y - bbox.y0) * stride + (x - bbox.x0)] = cov;
                }
            },
        )?;
        self.layer_bytes = self.layer_bytes.saturating_add(data.len());
        self.clips.push(Clip::Mask {
            rect: clip_rect,
            bbox,
            data,
        });
        Ok(())
    }

    pub(super) fn charge(&mut self, work: usize) -> Result<(), Error> {
        self.budget.charge(work)
    }

    /// Charges `work` for every visible pixel of `area`.
    pub(super) fn charge_pixels(&mut self, area: Rect, work: usize) -> Result<(), Error> {
        let bounds = PixelRect::from_rect(area, self.size).intersect(self.active_clip_pixels());
        self.budget.charge(bounds.pixels().saturating_mul(work))
    }

    pub(super) fn remove_clip(&mut self) -> Result<(), Error> {
        let popped = self.clips.pop().ok_or(Error::InvalidPdf)?;
        self.layer_bytes = self.layer_bytes.saturating_sub(popped.bytes());
        Ok(())
    }

    fn sample_bounds(&self, rect: Rect, transform: Affine) -> Option<(PixelRect, Affine)> {
        let rw = rect.width();
        let rh = rect.height();
        if !rw.is_finite() || !rh.is_finite() || rw <= 0.0 || rh <= 0.0 {
            return None;
        }
        let determinant = transform.determinant();
        if determinant == 0.0 || !determinant.is_finite() {
            return None;
        }
        let area = transform.transform_rect_bbox(rect);
        let layer_bbox = self.layers.last()?.bbox;
        let bounds = PixelRect::from_rect(area, self.size)
            .intersect(self.active_clip_pixels())
            .intersect(layer_bbox);
        if bounds.is_empty() {
            return None;
        }
        let to_uv = Affine::scale_non_uniform(1.0 / rw, 1.0 / rh) * transform.inverse();
        Some((bounds, to_uv))
    }

    fn image(&mut self, image: &Image<'_, '_>, props: &ImageDrawProps<'_>) -> Result<(), Error> {
        let mask = props.soft_mask.as_ref();
        if props.blend_mode == BlendMode::Normal && mask.is_none() {
            return self.place_image(image, props.transform);
        }
        let bounds = self.drawable_pixels();
        let kind = GroupKind::default();
        self.open_group(1.0, mask, props.blend_mode, kind, bounds)?;
        self.place_image(image, props.transform)?;
        self.close_group()
    }

    fn place_image(&mut self, image: &Image<'_, '_>, transform: Affine) -> Result<(), Error> {
        let (width, height) = (image.width(), image.height());
        if width == 0 || height == 0 {
            return Ok(());
        }
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .filter(|&pixels| pixels <= MAX_PIXELS)
            .ok_or(Error::Limit)?;
        self.budget.charge(pixels)?;
        let rect = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        let Some((bounds, to_uv)) = self.sample_bounds(rect, transform) else {
            return Ok(());
        };
        let area = transform.transform_rect_bbox(rect);
        let hint = (area.width().ceil() as u32, area.height().ceil() as u32);
        match image {
            Image::Raster(image) => {
                let mut decoded = None;
                image.with_rgba(|pixels, alpha| decoded = Some((pixels, alpha)), Some(hint));
                let (image, alpha) = decoded.ok_or(Error::InvalidPdf)?;
                let img_w = image.width();
                let img_h = image.height();
                match (&image, &alpha) {
                    (ImageData::Rgb(rgb), None) => {
                        let data = rgb.data.as_slice();
                        self.draw_samples(bounds, to_uv, |_, u, v| {
                            let idx = sample_index(u, v, img_w, img_h)? * 3;
                            let px = data.get(idx..idx + 3)?;
                            Some([px[0], px[1], px[2], 255])
                        })
                    }
                    (ImageData::Rgb(rgb), Some(mask)) => {
                        let data = rgb.data.as_slice();
                        let mdata = mask.data.as_slice();
                        let (mw, mh) = (mask.width, mask.height);
                        self.draw_samples(bounds, to_uv, |_, u, v| {
                            let idx = sample_index(u, v, img_w, img_h)? * 3;
                            let px = data.get(idx..idx + 3)?;
                            let a = *mdata.get(sample_index(u, v, mw, mh)?)?;
                            Some([px[0], px[1], px[2], a])
                        })
                    }
                    (ImageData::Luma(luma), None) => {
                        let data = luma.data.as_slice();
                        self.draw_samples(bounds, to_uv, |_, u, v| {
                            let l = *data.get(sample_index(u, v, img_w, img_h)?)?;
                            Some([l, l, l, 255])
                        })
                    }
                    (ImageData::Luma(luma), Some(mask)) => {
                        let data = luma.data.as_slice();
                        let mdata = mask.data.as_slice();
                        let (mw, mh) = (mask.width, mask.height);
                        self.draw_samples(bounds, to_uv, |_, u, v| {
                            let l = *data.get(sample_index(u, v, img_w, img_h)?)?;
                            let a = *mdata.get(sample_index(u, v, mw, mh)?)?;
                            Some([l, l, l, a])
                        })
                    }
                }
            }
            Image::Stencil(image) => {
                let mut decoded = None;
                image.with_stencil(|mask, _| decoded = Some(mask), Some(hint));
                let mask = decoded.ok_or(Error::InvalidPdf)?;
                let mdata = mask.data.as_slice();
                let (mw, mh) = (mask.width, mask.height);
                if let Some([r, g, b, a]) = solid(&image.paint) {
                    return self.draw_samples(bounds, to_uv, |_, u, v| {
                        let mask_val = *mdata.get(sample_index(u, v, mw, mh)?)?;
                        Some([r, g, b, multiply_alpha(a, mask_val)])
                    });
                }
                let is_clipped = self.clip_shading(&image.paint)?;
                if let Some(texture) = self.texture(&image.paint, None, bounds, false)? {
                    self.draw_samples(bounds, to_uv, |(x, y), u, v| {
                        let mask_val = *mdata.get(sample_index(u, v, mw, mh)?)?;
                        let [r, g, b, a] = (&texture).color(x, y);
                        Some([r, g, b, multiply_alpha(a, mask_val)])
                    })?;
                    self.discard(texture);
                }
                if is_clipped {
                    self.remove_clip()?;
                }
                Ok(())
            }
        }
    }

    fn draw_samples(
        &mut self,
        bounds: PixelRect,
        to_uv: Affine,
        mut sample: impl FnMut((usize, usize), f64, f64) -> Option<[u8; 4]>,
    ) -> Result<(), Error> {
        self.budget.charge(bounds.pixels())?;
        let [a, b, c, d, e, f] = to_uv.as_coeffs();
        let clip = active_clip(&self.clips);
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        let stride = layer.bbox.width();
        let lx0 = layer.bbox.x0;
        let ly0 = layer.bbox.y0;
        let x0f = bounds.x0 as f64 + 0.5;
        for y in bounds.y0..bounds.y1 {
            self.budget.check_cancel()?;
            let yf = y as f64 + 0.5;
            let mut u = a * x0f + c * yf + e;
            let mut v = b * x0f + d * yf + f;
            let row_start = (y - ly0) * stride;
            let row = &mut layer.data[row_start..row_start + stride];
            if let Some(clip) = clip {
                for x in bounds.x0..bounds.x1 {
                    if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                        let cov = clip.coverage(x, y, 255);
                        if cov != 0
                            && let Some(src) = sample((x, y), u, v)
                        {
                            paint_pixel(&mut row[x - lx0], src, cov, BlendMode::Normal);
                        }
                    }
                    u += a;
                    v += b;
                }
            } else {
                for x in bounds.x0..bounds.x1 {
                    if (0.0..1.0).contains(&u)
                        && (0.0..1.0).contains(&v)
                        && let Some(src) = sample((x, y), u, v)
                    {
                        paint_pixel(&mut row[x - lx0], src, 255, BlendMode::Normal);
                    }
                    u += a;
                    v += b;
                }
            }
        }
        Ok(())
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

    pub(super) fn draw_viewer_pixels(
        &mut self,
        pixels: &crate::pdf::image::ViewerPixels,
        width: u32,
        height: u32,
        rect: Rect,
        transform: Affine,
    ) -> Result<(), Error> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&count| count <= MAX_PIXELS)
            .ok_or(Error::Limit)?;
        self.budget.charge(count)?;
        let Some((bounds, to_uv)) = self.sample_bounds(rect, transform) else {
            return Ok(());
        };
        self.draw_samples(bounds, to_uv, |_, u, v| {
            pixels.pixel(sample_index(u, v, width, height)?)
        })
    }

    pub(super) fn draw_bitmap(
        &mut self,
        image: &crate::pdf::image::Image,
        rect: Rect,
        transform: Affine,
    ) -> Result<(), Error> {
        let (width, height) = image.size();
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&count| count <= MAX_PIXELS)
            .ok_or(Error::Limit)?;
        self.budget.charge(count)?;
        let Some((bounds, to_uv)) = self.sample_bounds(rect, transform) else {
            return Ok(());
        };
        let pixels = image.viewer_pixels()?;
        self.draw_samples(bounds, to_uv, |_, u, v| {
            pixels.pixel(sample_index(u, v, width, height)?)
        })
    }
}

impl<'pdf> Device<'pdf> for Canvas<'_> {
    fn stop_requested(&self) -> bool {
        self.error.is_some() || self.budget.is_cancelled()
    }

    fn accept_text(&mut self, _count: usize) -> bool {
        !self.stop_requested()
    }

    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'pdf>, mode: &DrawMode) {
        if self.ready() {
            let result = self.draw(path, &props, mode);
            self.record(result);
        }
    }

    fn draw_rect(&mut self, rect: &Rect, props: DrawProps<'pdf>, mode: &DrawMode) {
        if !self.ready() || matches!(mode, DrawMode::Invisible) {
            return;
        }
        let result = match mode {
            DrawMode::Fill(_) => self.draw_shape(&Shape::Rect(*rect), &props),
            _ => {
                use crate::geometry::Shape;
                self.draw(&rect.to_path(0.1), &props, mode)
            }
        };
        self.record(result);
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        if self.ready() {
            let result = self.clip(clip_path);
            self.record(result);
        }
    }

    fn push_clip_rect(&mut self, rect: &Rect) {
        if self.ready() {
            let result = self.clip_rect(*rect);
            self.record(result);
        }
    }

    fn pop_clip(&mut self) {
        if self.ready() {
            let result = self.remove_clip();
            self.record(result);
        }
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'pdf>>,
        mode: BlendMode,
    ) {
        self.push_image_group(opacity, mask, mode);
    }

    fn push_image_group(&mut self, opacity: f32, mask: Option<SoftMask<'pdf>>, mode: BlendMode) {
        if self.ready() {
            let bounds = self.drawable_pixels();
            let kind = GroupKind::default();
            let result = self.open_group(opacity, mask.as_ref(), mode, kind, bounds);
            self.record(result);
        }
    }

    fn push_form_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'pdf>>,
        mode: BlendMode,
        group: FormGroup,
    ) {
        if self.ready() {
            let kind = GroupKind {
                isolated: group.isolated,
                knockout: group.knockout,
            };
            let bounds = if group.bbox.is_finite() {
                PixelRect::from_rect(group.bbox, self.size)
            } else {
                PixelRect::full(self.size)
            };
            let result = self.open_group(opacity, mask.as_ref(), mode, kind, bounds);
            self.record(result);
        }
    }

    fn pop_transparency_group(&mut self) {
        if self.ready() {
            let result = self.close_group();
            self.record(result);
        }
    }

    fn draw_glyph_run(
        &mut self,
        run: &GlyphRun<'_, 'pdf>,
        mut props: DrawProps<'pdf>,
        mode: &DrawMode,
    ) {
        if !self.ready() || matches!(mode, DrawMode::Invisible) {
            return;
        }
        if let Some(paint) = self.textures.cell_paint() {
            props.paint = paint;
        }
        let result = self.glyph_run(run, props, mode);
        self.record(result);
    }

    fn draw_image(&mut self, image: Image<'pdf, '_>, props: ImageDrawProps<'pdf>) {
        if self.ready() {
            let result = self.image(&image, &props);
            self.record(result);
        }
    }
}

fn active_clip(clips: &[Clip]) -> Option<ActiveClip<'_>> {
    let clip = clips.last()?;
    let (rect, mask) = match clip {
        Clip::Rect(rect) => (*rect, None),
        Clip::Mask { rect, bbox, data } => (*rect, Some((*bbox, data.as_slice()))),
        Clip::RectOverMask { rect, mask_index } => {
            let mask = match clips.get(*mask_index) {
                Some(Clip::Mask { bbox, data, .. }) => Some((*bbox, data.as_slice())),
                _ => None,
            };
            (*rect, mask)
        }
    };
    Some(ActiveClip { rect, mask })
}

fn try_vec<T: Copy>(len: usize, value: T) -> Result<Vec<T>, Error> {
    // Copying blocks is faster than writing each value, above all in WASM.
    const BLOCK: usize = 4096;
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(len).map_err(|_| Error::Limit)?;
    buffer.resize(len.min(BLOCK), value);
    while buffer.len() < len {
        buffer.extend_from_within(..BLOCK.min(len - buffer.len()));
    }
    Ok(buffer)
}

#[inline]
fn rect_axis_coverage(min: f64, max: f64, coord: usize) -> f64 {
    let start = coord as f64;
    let end = start + 1.0;
    if min <= start && max >= end {
        1.0
    } else {
        (max.min(end) - min.max(start)).clamp(0.0, 1.0)
    }
}

fn intersect_rects(a: Rect, b: Rect) -> Rect {
    let x0 = a.x0.max(b.x0);
    let y0 = a.y0.max(b.y0);
    let x1 = a.x1.min(b.x1);
    let y1 = a.y1.min(b.y1);
    if x0 >= x1 || y0 >= y1 {
        Rect::ZERO
    } else {
        Rect::new(x0, y0, x1, y1)
    }
}

fn transform_axis_aligned_rect(rect: Rect, transform: Affine) -> Option<Rect> {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    if b != 0.0 || c != 0.0 {
        return None;
    }
    let x0 = a * rect.x0 + e;
    let x1 = a * rect.x1 + e;
    let y0 = d * rect.y0 + f;
    let y1 = d * rect.y1 + f;
    Some(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
}

fn axis_aligned_rect(path: &BezPath) -> Option<Rect> {
    let mut points = [Point::ZERO; 5];
    let mut count = 0usize;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if count != 0 {
                    return None;
                }
                points[0] = p;
                count = 1;
            }
            PathEl::LineTo(p) => {
                if count == 0 || count >= 5 {
                    return None;
                }
                points[count] = p;
                count += 1;
            }
            PathEl::ClosePath => {
                if count == 5 && points[4] == points[0] {
                    count = 4;
                }
                if count != 4 {
                    return None;
                }
            }
            PathEl::QuadTo(..) | PathEl::CurveTo(..) => return None,
        }
    }
    if count == 5 && points[4] == points[0] {
        count = 4;
    }
    if count != 4 {
        return None;
    }
    let [p0, p1, p2, p3] = [points[0], points[1], points[2], points[3]];
    let horizontal_first = p0.y == p1.y && p1.x == p2.x && p2.y == p3.y && p3.x == p0.x;
    let vertical_first = p0.x == p1.x && p1.y == p2.y && p2.x == p3.x && p3.y == p0.y;
    if !horizontal_first && !vertical_first {
        return None;
    }
    let x0 = p0.x.min(p2.x);
    let x1 = p0.x.max(p2.x);
    let y0 = p0.y.min(p2.y);
    let y1 = p0.y.max(p2.y);
    Some(Rect::new(x0, y0, x1, y1))
}

fn path_pixel_bounds(path: &BezPath, size: (usize, usize)) -> PixelRect {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut include = |p: Point| {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => include(p),
            PathEl::QuadTo(a, p) => {
                include(a);
                include(p);
            }
            PathEl::CurveTo(a, b, p) => {
                include(a);
                include(b);
                include(p);
            }
            PathEl::ClosePath => {}
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
        return PixelRect::full(size);
    }
    PixelRect::from_rect(Rect::new(min_x, min_y, max_x, max_y), size)
}

/// The color of a paint unless it is a pattern.
fn solid(paint: &Paint<'_>) -> Option<[u8; 4]> {
    match paint {
        Paint::Color(color) => Some(color.to_rgba().to_rgba8()),
        Paint::Pattern(_) => None,
    }
}

#[inline]
fn is_invisible(ink: &impl Ink) -> bool {
    ink.uniform().is_some_and(|rgba| rgba[3] == 0)
}

#[inline]
fn sample_index(u: f64, v: f64, width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 {
        return None;
    }
    let x = ((u * f64::from(width)) as usize).min(width as usize - 1);
    let y = ((v * f64::from(height)) as usize).min(height as usize - 1);
    y.checked_mul(width as usize)?.checked_add(x)
}
