//! Coverage masks for repeated outline glyphs.
//!
//! A page repeats a small set of glyph shapes at one size. Each shape is
//! rasterized once per quarter-pixel phase and its coverage is composited at
//! every later occurrence, instead of scan-converting every glyph again.

use crate::geometry::{Affine, Vec2};
use crate::hash::FxHashMap;
use crate::interpreter::font::OutlineGlyph;
use crate::interpreter::{BlendMode, FillRule};
use crate::viewer::Error;
use crate::viewer::raster;

use super::blend::paint_pixel;
use super::{Canvas, MAX_CACHED_GLYPHS, MAX_LAYER_BYTES, active_clip};

/// Sub-pixel phases per axis. Glyphs move by at most an eighth of a pixel.
const PHASES: f64 = 4.0;
/// Larger glyphs, such as headings at a high zoom, are filled as paths.
const MAX_MASK_SIDE: f64 = 128.0;
const MAX_MASK_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct MaskKey {
    outline: (u128, u32),
    linear: [u64; 4],
    phase: [u8; 2],
    even_odd: bool,
}

struct Mask {
    left: f64,
    top: f64,
    width: usize,
    coverage: Box<[u8]>,
}

#[derive(Default)]
pub(super) struct GlyphMasks {
    // `None` marks a glyph that is filled as a path.
    masks: FxHashMap<MaskKey, Option<Mask>>,
    bytes: usize,
}

/// Split a device coordinate into a whole pixel and a quantized phase.
fn split(value: f64) -> (f64, u8) {
    let whole = value.floor();
    let phase = ((value - whole) * PHASES).round();
    if phase >= PHASES {
        (whole + 1.0, 0)
    } else {
        (whole, phase as u8)
    }
}

impl Canvas<'_> {
    /// Composite one filled outline glyph from its cached coverage.
    ///
    /// Returns `false` when the glyph must be filled as a path instead.
    pub(super) fn fill_glyph(
        &mut self,
        glyph: &OutlineGlyph,
        outline: (u128, u32),
        device: Affine,
        rule: FillRule,
        rgba: [u8; 4],
        blend: BlendMode,
    ) -> Result<bool, Error> {
        if !device.is_finite() {
            return Ok(false);
        }
        if rgba[3] == 0 {
            return Ok(true);
        }
        let [a, b, c, d, e, f] = device.as_coeffs();
        let (x, phase_x) = split(e);
        let (y, phase_y) = split(f);
        let key = MaskKey {
            outline,
            linear: [a, b, c, d].map(f64::to_bits),
            phase: [phase_x, phase_y],
            even_odd: matches!(rule, FillRule::EvenOdd),
        };
        if !self.glyph_masks.masks.contains_key(&key) {
            let local = Affine::new([
                a,
                b,
                c,
                d,
                f64::from(phase_x) / PHASES,
                f64::from(phase_y) / PHASES,
            ]);
            let mask = self.rasterize_glyph(glyph, outline, local, rule)?;
            self.glyph_masks.masks.insert(key, mask);
        }

        let layer_bbox = self.layers.last().ok_or(Error::InvalidPdf)?.bbox;
        let bounds = self.active_clip_pixels().intersect(layer_bbox);
        let Some(Some(mask)) = self.glyph_masks.masks.get(&key) else {
            return Ok(false);
        };
        if mask.width == 0 || bounds.is_empty() {
            return Ok(true);
        }
        let height = mask.coverage.len() / mask.width;
        // Clip in floating point so a distant glyph cannot overflow.
        let left = x + mask.left;
        let top = y + mask.top;
        let x0 = left.max(bounds.x0 as f64);
        let x1 = (left + mask.width as f64).min(bounds.x1 as f64);
        let y0 = top.max(bounds.y0 as f64);
        let y1 = (top + height as f64).min(bounds.y1 as f64);
        if x0 >= x1 || y0 >= y1 {
            return Ok(true);
        }
        let (x0, x1, y0, y1) = (x0 as usize, x1 as usize, y0 as usize, y1 as usize);
        self.budget.charge((x1 - x0) * (y1 - y0))?;
        let column = (x0 as f64 - left) as usize;
        let clip = active_clip(&self.clips);
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        for py in y0..y1 {
            let row = (py as f64 - top) as usize * mask.width + column;
            let coverage = &mask.coverage[row..row + (x1 - x0)];
            for (px, &alpha) in (x0..x1).zip(coverage) {
                if alpha == 0 {
                    continue;
                }
                let cov = clip.map_or(alpha, |clip| clip.coverage(px, py, alpha));
                if cov != 0 {
                    paint_pixel(layer.pixel_mut(px, py), rgba, cov, blend);
                }
            }
        }
        Ok(true)
    }

    fn rasterize_glyph(
        &mut self,
        glyph: &OutlineGlyph,
        outline: (u128, u32),
        local: Affine,
        rule: FillRule,
    ) -> Result<Option<Mask>, Error> {
        if !self.glyph_cache.contains_key(&outline) && self.glyph_cache.len() >= MAX_CACHED_GLYPHS
        {
            return Ok(None);
        }
        let path = self
            .glyph_cache
            .entry(outline)
            .or_insert_with(|| glyph.outline());
        let empty = Mask {
            left: 0.0,
            top: 0.0,
            width: 0,
            coverage: Box::default(),
        };
        if path.is_empty() {
            return Ok(Some(empty));
        }
        let bounds = local.transform_rect_bbox(path.control_box());
        let left = bounds.x0.floor();
        let top = bounds.y0.floor();
        let width = bounds.x1.ceil() - left;
        let height = bounds.y1.ceil() - top;
        if !(width <= MAX_MASK_SIDE && height <= MAX_MASK_SIDE) {
            return Ok(None);
        }
        let (width, height) = (width as usize, height as usize);
        if width == 0 || height == 0 {
            return Ok(Some(empty));
        }
        let bytes = width * height;
        if self.glyph_masks.bytes + bytes > MAX_MASK_BYTES
            || self.layer_bytes.saturating_add(bytes) > MAX_LAYER_BYTES
        {
            return Ok(None);
        }
        let mut coverage = vec![0; bytes].into_boxed_slice();
        raster::fill(
            path,
            Affine::translate(Vec2::new(-left, -top)) * local,
            rule,
            (0..width, 0..height),
            &mut self.scratch,
            &mut self.budget,
            |x, y, alpha| coverage[y * width + x] = alpha,
        )?;
        self.glyph_masks.bytes += bytes;
        self.layer_bytes = self.layer_bytes.saturating_add(bytes);
        Ok(Some(Mask {
            left,
            top,
            width,
            coverage,
        }))
    }
}
