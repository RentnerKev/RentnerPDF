//! Device operations for the viewer's page raster.

use std::sync::atomic::AtomicBool;

use crate::geometry::{Affine, BezPath, Point, Rect, Stroke, stroke};
use crate::interpreter::font::{Glyph, GlyphRun};
use crate::interpreter::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, FillRule, Image, ImageData, ImageDrawProps,
    Paint, SoftMask, StrokeProps,
};

use crate::viewer::raster::{self, Budget};
use crate::viewer::{Error, MAX_PIXELS};

mod blend;
use blend::{multiply_alpha, paint_pixel};

const MAX_LAYER_BYTES: usize = 128 * 1024 * 1024;
const MAX_STACK_DEPTH: usize = 64;

pub(super) struct Canvas<'a> {
    size: (usize, usize),
    pixels: usize,
    layers: Vec<Vec<[u8; 4]>>,
    groups: Vec<Group>,
    clips: Vec<Vec<u8>>,
    budget: Budget<'a>,
    error: Option<Error>,
}

struct Group {
    // A group of opacity 1 with normal blending is a pass-through.
    layer: Option<(u8, BlendMode)>,
    form: bool,
}

impl<'a> Canvas<'a> {
    pub(super) fn new(
        width: usize,
        height: usize,
        pixels: usize,
        cancel: Option<&'a AtomicBool>,
    ) -> Self {
        Self {
            size: (width, height),
            pixels,
            layers: vec![vec![[255; 4]; pixels]],
            groups: Vec::new(),
            clips: Vec::new(),
            budget: Budget::new(cancel),
            error: None,
        }
    }

    pub(super) fn finish(mut self) -> Result<Vec<u8>, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.budget.check_cancel()?;
        if !self.groups.is_empty() || self.layers.len() != 1 {
            return Err(Error::InvalidPdf);
        }
        Ok(self.layers.pop().ok_or(Error::InvalidPdf)?.into_flattened())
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

    fn reserve_stack_bytes(&self, bytes_per_pixel: usize) -> Result<(), Error> {
        let per_pixel = self.layers.len() * 4 + self.clips.len() + bytes_per_pixel;
        if self.pixels.saturating_mul(per_pixel) > MAX_LAYER_BYTES
            || self.groups.len() >= MAX_STACK_DEPTH
            || self.clips.len() >= MAX_STACK_DEPTH
        {
            return Err(Error::Limit);
        }
        Ok(())
    }

    fn draw(
        &mut self,
        path: &BezPath,
        props: &DrawProps<'_>,
        mode: &DrawMode,
    ) -> Result<(), Error> {
        if matches!(mode, DrawMode::Invisible) {
            return Ok(());
        }
        self.check_blending(props.blend_mode, props.soft_mask.is_some())?;
        let rgba = solid(&props.paint)?;
        let blend = props.blend_mode;
        match mode {
            DrawMode::Fill(rule) => self.fill(path, props.transform, *rule, rgba, blend),
            DrawMode::Stroke(style) => self.stroke(path, props.transform, style, rgba, blend),
            DrawMode::FillAndStroke(rule, style) => {
                self.fill(path, props.transform, *rule, rgba, blend)?;
                self.stroke(path, props.transform, style, rgba, blend)
            }
            DrawMode::Invisible => Ok(()),
        }
    }

    pub(super) fn fill(
        &mut self,
        path: &BezPath,
        transform: Affine,
        rule: FillRule,
        rgba: [u8; 4],
        blend: BlendMode,
    ) -> Result<(), Error> {
        if rgba[3] == 0 {
            return Ok(());
        }
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        let clip = self.clips.last();
        raster::fill(
            path,
            transform,
            rule,
            self.size,
            &mut self.budget,
            |index, coverage| {
                paint_pixel(
                    &mut layer[index],
                    rgba,
                    with_clip(clip, index, coverage),
                    blend,
                );
            },
        )
    }

    pub(super) fn stroke(
        &mut self,
        path: &BezPath,
        transform: Affine,
        style: &StrokeProps,
        rgba: [u8; 4],
        blend: BlendMode,
    ) -> Result<(), Error> {
        let [a, b, c, d, ..] = transform.as_coeffs();
        let scale = a.hypot(b).max(c.hypot(d));
        if !scale.is_finite() || scale == 0.0 {
            return Ok(());
        }
        // A PDF hairline occupies one device pixel.
        let width = if style.line_width == 0.0 {
            1.0 / scale
        } else {
            f64::from(style.line_width)
        };
        let style = Stroke::new(width)
            .with_cap(style.line_cap)
            .with_join(style.line_join)
            .with_miter_limit(f64::from(style.miter_limit))
            .with_dashes(
                f64::from(style.dash_offset),
                style.dash_array.iter().copied().map(f64::from),
            );
        self.budget.charge(path.elements().len())?;
        let outline = stroke(path.iter(), &style, 0.125 / scale);
        self.fill(&outline, transform, FillRule::NonZero, rgba, blend)
    }

    pub(super) fn clip(&mut self, clip_path: &ClipPath) -> Result<(), Error> {
        self.reserve_stack_bytes(1)?;
        self.budget.charge(self.pixels)?;
        let mut mask = vec![0; self.pixels];
        let previous = self.clips.last();
        raster::fill(
            &clip_path.path,
            Affine::IDENTITY,
            clip_path.fill,
            self.size,
            &mut self.budget,
            |index, coverage| mask[index] = with_clip(previous, index, coverage),
        )?;
        self.clips.push(mask);
        Ok(())
    }

    fn check_blending(&self, mode: BlendMode, masked: bool) -> Result<(), Error> {
        // The form hook does not describe isolation or knockout. Blending
        // within one needs those properties to select the correct backdrop.
        if masked || (mode != BlendMode::Normal && self.groups.iter().any(|group| group.form)) {
            return Err(Error::UnsupportedContent);
        }
        Ok(())
    }

    pub(super) fn charge(&mut self, work: usize) -> Result<(), Error> {
        self.budget.charge(work)
    }

    pub(super) fn remove_clip(&mut self) -> Result<(), Error> {
        self.clips.pop().map(|_| ()).ok_or(Error::InvalidPdf)
    }

    pub(super) fn open_group(
        &mut self,
        opacity: f32,
        masked: bool,
        mode: BlendMode,
        form: bool,
    ) -> Result<(), Error> {
        self.check_blending(mode, masked)?;
        let passthrough = opacity == 1.0 && mode == BlendMode::Normal;
        self.reserve_stack_bytes(if passthrough { 0 } else { 4 })?;
        let layer = if passthrough {
            None
        } else {
            self.budget.charge(self.pixels)?;
            self.layers.push(vec![[0; 4]; self.pixels]);
            Some(((opacity.clamp(0.0, 1.0) * 255.0).round() as u8, mode))
        };
        self.groups.push(Group { layer, form });
        Ok(())
    }

    pub(super) fn close_group(&mut self) -> Result<(), Error> {
        let group = self.groups.pop().ok_or(Error::InvalidPdf)?;
        let Some((opacity, blend)) = group.layer else {
            return Ok(());
        };
        self.budget.charge(self.pixels)?;
        let layer = self.layers.pop().ok_or(Error::InvalidPdf)?;
        let parent = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        for (row, over) in parent
            .chunks_exact_mut(self.size.0)
            .zip(layer.chunks_exact(self.size.0))
        {
            self.budget.check_cancel()?;
            for (dest, &source) in row.iter_mut().zip(over) {
                paint_pixel(dest, source, opacity, blend);
            }
        }
        Ok(())
    }

    fn image(&mut self, image: Image<'_, '_>, props: ImageDrawProps<'_>) -> Result<(), Error> {
        self.check_blending(props.blend_mode, props.soft_mask.is_some())?;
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
        let area = props.transform.transform_rect_bbox(rect);
        let hint = (area.width().ceil() as u32, area.height().ceil() as u32);
        match image {
            Image::Raster(image) => {
                let mut decoded = None;
                image.with_rgba(|pixels, alpha| decoded = Some((pixels, alpha)), Some(hint));
                let (image, alpha) = decoded.ok_or(Error::InvalidPdf)?;
                self.draw_samples(rect, props.transform, props.blend_mode, |u, v| {
                    let index = sample_index(u, v, image.width(), image.height())?;
                    let channels = match &image {
                        ImageData::Rgb(rgb) => {
                            rgb.data.get(index * 3..index * 3 + 3)?.try_into().ok()?
                        }
                        ImageData::Luma(luma) => [*luma.data.get(index)?; 3],
                    };
                    let a = match &alpha {
                        Some(mask) => {
                            *mask
                                .data
                                .get(sample_index(u, v, mask.width, mask.height)?)?
                        }
                        None => 255,
                    };
                    let [r, g, b] = channels;
                    Some([r, g, b, a])
                })
            }
            Image::Stencil(image) => {
                let mut decoded = None;
                image.with_stencil(
                    |mask, paint| decoded = Some((mask, solid(paint))),
                    Some(hint),
                );
                let (mask, paint) = decoded.ok_or(Error::InvalidPdf)?;
                let rgba = paint?;
                self.draw_samples(rect, props.transform, props.blend_mode, |u, v| {
                    let mask = *mask
                        .data
                        .get(sample_index(u, v, mask.width, mask.height)?)?;
                    let [r, g, b, a] = rgba;
                    Some([r, g, b, multiply_alpha(a, mask)])
                })
            }
        }
    }

    fn draw_samples(
        &mut self,
        rect: Rect,
        transform: Affine,
        blend: BlendMode,
        mut sample: impl FnMut(f64, f64) -> Option<[u8; 4]>,
    ) -> Result<(), Error> {
        let determinant = transform.determinant();
        if determinant == 0.0 || !determinant.is_finite() {
            return Ok(());
        }
        let area = transform.transform_rect_bbox(rect);
        let x_range = raster::range([area.x0, area.x1].into_iter(), self.size.0);
        let y_range = raster::range([area.y0, area.y1].into_iter(), self.size.1);
        self.budget
            .charge(x_range.len().saturating_mul(y_range.len()))?;
        let inverse = transform.inverse();
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        let clip = self.clips.last();
        for y in y_range {
            self.budget.check_cancel()?;
            for x in x_range.clone() {
                let point = inverse * Point::new(x as f64 + 0.5, y as f64 + 0.5);
                let (u, v) = (point.x / rect.width(), point.y / rect.height());
                if (0.0..1.0).contains(&u)
                    && (0.0..1.0).contains(&v)
                    && let Some(src) = sample(u, v)
                {
                    let index = y * self.size.0 + x;
                    paint_pixel(&mut layer[index], src, with_clip(clip, index, 255), blend);
                }
            }
        }
        Ok(())
    }

    pub(super) fn draw_bitmap(
        &mut self,
        image: &crate::pdf::image::Image,
        rect: Rect,
        transform: Affine,
    ) -> Result<(), Error> {
        let (width, height) = image.size();
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .filter(|&pixels| pixels <= MAX_PIXELS)
            .ok_or(Error::Limit)?;
        self.budget.charge(pixels)?;
        let pixels = image.viewer_pixels()?;
        self.draw_samples(rect, transform, BlendMode::Normal, |u, v| {
            pixels.pixel(sample_index(u, v, width, height)?)
        })
    }
}

impl<'pdf> Device<'pdf> for Canvas<'_> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'pdf>, mode: &DrawMode) {
        if self.ready() {
            let result = self.draw(path, &props, mode);
            self.record(result);
        }
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        if self.ready() {
            let result = self.clip(clip_path);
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
        if self.ready() {
            if mode != BlendMode::Normal {
                self.record(Err(Error::UnsupportedContent));
                return;
            }
            let result = self.open_group(opacity, mask.is_some(), mode, true);
            self.record(result);
        }
    }

    fn push_image_group(&mut self, opacity: f32, mask: Option<SoftMask<'pdf>>, mode: BlendMode) {
        if self.ready() {
            let result = self.open_group(opacity, mask.is_some(), mode, false);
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
        props: DrawProps<'pdf>,
        mode: &DrawMode,
    ) {
        if !self.ready() || matches!(mode, DrawMode::Invisible) {
            return;
        }
        let mut path = BezPath::new();
        for glyph in run.glyphs() {
            if !self.ready() {
                return;
            }
            match &**glyph {
                Glyph::Outline(outline) => {
                    let outline = outline.outline();
                    let charged = self.budget.charge(outline.elements().len());
                    self.record(charged);
                    if self.error.is_some() {
                        return;
                    }
                    path.extend(glyph.transform() * outline);
                }
                Glyph::Type3(type3) => {
                    if props.blend_mode != BlendMode::Normal || props.soft_mask.is_some() {
                        self.record(Err(Error::UnsupportedContent));
                        return;
                    }
                    type3.interpret(self, props.transform, glyph.transform(), &props.paint);
                }
            }
        }
        if !path.is_empty() {
            let result = self.draw(&path, &props, mode);
            self.record(result);
        }
    }

    fn draw_image(&mut self, image: Image<'pdf, '_>, props: ImageDrawProps<'pdf>) {
        if self.ready() {
            let result = self.image(image, props);
            self.record(result);
        }
    }
}

fn solid(paint: &Paint<'_>) -> Result<[u8; 4], Error> {
    match paint {
        Paint::Color(color) => Ok(color.to_rgba().to_rgba8()),
        Paint::Pattern(_) => Err(Error::UnsupportedContent),
    }
}

fn sample_index(u: f64, v: f64, width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 {
        return None;
    }
    let x = ((u * f64::from(width)) as usize).min(width as usize - 1);
    let y = ((v * f64::from(height)) as usize).min(height as usize - 1);
    y.checked_mul(width as usize)?.checked_add(x)
}

fn with_clip(clip: Option<&Vec<u8>>, index: usize, coverage: u8) -> u8 {
    clip.map_or(coverage, |mask| multiply_alpha(coverage, mask[index]))
}
