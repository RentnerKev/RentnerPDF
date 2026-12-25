//! Draws the samples of images and bitmaps.

use super::Canvas;
use super::blend::{multiply_alpha, paint_pixel};
use super::clip::active_clip;
use super::fill::solid;
use super::group::GroupKind;
use super::ink::Ink;
use super::pixels::PixelRect;
use crate::geometry::{Affine, Rect};
use crate::interpreter::{BlendMode, Image, ImageData, ImageDrawProps};
use crate::viewer::{Error, MAX_PIXELS};

impl<'a> Canvas<'a> {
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

    pub(super) fn image(
        &mut self,
        image: &Image<'_, '_>,
        props: &ImageDrawProps<'_>,
    ) -> Result<(), Error> {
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

    pub(in crate::viewer) fn draw_viewer_pixels(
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

    pub(in crate::viewer) fn draw_bitmap(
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

#[inline]
fn sample_index(u: f64, v: f64, width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 {
        return None;
    }
    let x = ((u * f64::from(width)) as usize).min(width as usize - 1);
    let y = ((v * f64::from(height)) as usize).min(height as usize - 1);
    y.checked_mul(width as usize)?.checked_add(x)
}
