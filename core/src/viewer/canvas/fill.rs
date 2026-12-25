//! Fills and strokes paths and rectangles.

use super::blend::{multiply_alpha, paint_pixel};
use super::clip::{Clip, active_clip};
use super::geometry::{intersect_rects, transform_axis_aligned_rect};
use super::ink::Ink;
use super::pixels::PixelRect;
use super::{Canvas, is_invisible};
use crate::geometry::{Affine, BezPath, Rect, Stroke, stroke};
use crate::interpreter::pattern::Pattern;
use crate::interpreter::{BlendMode, ClipPath, FillRule, Paint, StrokeProps};
use crate::viewer::Error;
use crate::viewer::raster;

impl<'a> Canvas<'a> {
    /// Clip to the area of a shading, which can be smaller than the painted shape.
    pub(super) fn clip_shading(&mut self, paint: &Paint<'_>) -> Result<bool, Error> {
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

    pub(in crate::viewer) fn fill(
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

    pub(in crate::viewer) fn fill_rect(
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

    pub(in crate::viewer) fn stroke(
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
    pub(in crate::viewer) fn stroke_raw(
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
}

#[inline]
pub(super) fn rect_axis_coverage(min: f64, max: f64, coord: usize) -> f64 {
    let start = coord as f64;
    let end = start + 1.0;
    if min <= start && max >= end {
        1.0
    } else {
        (max.min(end) - min.max(start)).clamp(0.0, 1.0)
    }
}

/// The color of a paint unless it is a pattern.
pub(super) fn solid(paint: &Paint<'_>) -> Option<[u8; 4]> {
    match paint {
        Paint::Color(color) => Some(color.to_rgba().to_rgba8()),
        Paint::Pattern(_) => None,
    }
}
