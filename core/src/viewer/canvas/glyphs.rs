//! Coverage masks for repeated outline glyphs.
//!
//! A document repeats a small set of glyph shapes at one size. Each shape is
//! rasterized once per quarter-pixel phase and its coverage is composited at
//! every later occurrence, instead of scan-converting every glyph again.

use crate::geometry::{Affine, Vec2};
use crate::hash::FxHashMap;
use crate::interpreter::font::OutlineGlyph;
use crate::interpreter::{BlendMode, FillRule};
use crate::viewer::Error;
use crate::viewer::raster;

use super::blend::{paint_pixel, paint_row};
use super::{Canvas, MAX_CACHED_GLYPHS, MAX_LAYER_BYTES, active_clip};

/// Sub-pixel phases per axis. Glyphs move by at most an eighth of a pixel.
const PHASES: f64 = 4.0;
/// Larger glyphs, such as headings at a high zoom, are filled as paths.
const MAX_MASK_SIDE: f64 = 128.0;
/// For the masks of a page, and for those that the next page gets.
const MAX_MASK_BYTES: usize = 4 * 1024 * 1024;
/// Different glyphs of a page, by font, size, direction and phase. The others
/// are filled as paths, so a page cannot fill the memory with empty glyphs.
const MAX_PAGE_GLYPHS: usize = 65_536;

/// The font, the size and the direction, which the glyphs of a run share.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StyleKey {
    font: u128,
    linear: [u64; 4],
    even_odd: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct MaskKey {
    style: u32,
    glyph: u32,
    phase: u32,
}

struct Mask {
    left: f64,
    top: f64,
    width: usize,
    coverage: Box<[u8]>,
}

struct Entry {
    /// Missing for a glyph that is filled as a path.
    mask: Option<Mask>,
    /// The raster work of the mask.
    work: usize,
    /// The last page with this glyph.
    page: u32,
}

/// The masks of a page and of those before it.
///
/// A page looks the same whether or not others were drawn before: the first
/// use of a mask counts toward the limits of the page as if it were new.
#[derive(Default)]
pub(in crate::viewer) struct GlyphMasks {
    styles: FxHashMap<StyleKey, u32>,
    last_style: Option<(StyleKey, u32)>,
    indices: FxHashMap<MaskKey, usize>,
    entries: Vec<Entry>,
    bytes: usize,
    page: u32,
    page_bytes: usize,
    page_glyphs: usize,
    /// Whether a glyph of the page is filled as a path for lack of memory.
    is_full: bool,
}

impl GlyphMasks {
    /// The masks for the next page, unless they take too much memory.
    pub(in crate::viewer) fn next_page(self) -> Self {
        if self.is_full || self.bytes > MAX_MASK_BYTES {
            return Self::default();
        }
        Self {
            page: self.page.wrapping_add(1),
            page_bytes: 0,
            page_glyphs: 0,
            ..self
        }
    }

    /// Counts a glyph that is new to the page. Returns `false` beyond the limit.
    fn admit(&mut self) -> bool {
        if self.page_glyphs == MAX_PAGE_GLYPHS {
            self.is_full = true;
            return false;
        }
        self.page_glyphs += 1;
        true
    }

    /// Whether the page has room for a mask of this size.
    fn reserve(&mut self, bytes: usize, layer_bytes: &mut usize) -> bool {
        if self.page_bytes + bytes > MAX_MASK_BYTES
            || layer_bytes.saturating_add(bytes) > MAX_LAYER_BYTES
        {
            self.is_full = true;
            return false;
        }
        self.page_bytes += bytes;
        *layer_bytes += bytes;
        true
    }

    /// The number of a style, or `None` for a new one on a page that takes no
    /// more glyphs.
    fn style(&mut self, key: StyleKey) -> Option<u32> {
        if let Some((last, style)) = self.last_style
            && last == key
        {
            return Some(style);
        }
        let style = if let Some(&style) = self.styles.get(&key) {
            style
        } else if self.page_glyphs == MAX_PAGE_GLYPHS {
            self.is_full = true;
            return None;
        } else {
            let next = self.styles.len() as u32;
            self.styles.insert(key, next);
            self.bytes += size_of::<(StyleKey, u32)>();
            next
        };
        self.last_style = Some((key, style));
        Some(style)
    }
}

/// Split a device coordinate into a whole pixel and a quantized phase.
#[inline(always)]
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
        let (font, glyph_id) = outline;
        let Some(style) = self.glyph_masks.style(StyleKey {
            font,
            linear: [a, b, c, d].map(f64::to_bits),
            even_odd: matches!(rule, FillRule::EvenOdd),
        }) else {
            return Ok(false);
        };
        let key = MaskKey {
            style,
            glyph: glyph_id,
            phase: u32::from(phase_x) << 2 | u32::from(phase_y),
        };
        let index = if let Some(&index) = self.glyph_masks.indices.get(&key) {
            if !self.reuse_mask(index)? {
                return Ok(false);
            }
            index
        } else {
            if !self.glyph_masks.admit() {
                return Ok(false);
            }
            let local = Affine::new([
                a,
                b,
                c,
                d,
                f64::from(phase_x) / PHASES,
                f64::from(phase_y) / PHASES,
            ]);
            let before = self.budget.remaining();
            let mask = self.rasterize_glyph(glyph, outline, local, rule)?;
            let masks = &mut self.glyph_masks;
            let index = masks.entries.len();
            masks.entries.push(Entry {
                mask,
                work: before - self.budget.remaining(),
                page: masks.page,
            });
            masks.bytes += size_of::<(MaskKey, usize)>() + size_of::<Entry>();
            masks.indices.insert(key, index);
            index
        };

        let layer_bbox = self.layers.last().ok_or(Error::InvalidPdf)?.bbox;
        let bounds = self.active_clip_pixels().intersect(layer_bbox);
        let Some(mask) = &self.glyph_masks.entries[index].mask else {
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
        let is_unclipped = clip.is_none_or(|clip| clip.contains(x0..x1, y0..y1));
        let layer = self.layers.last_mut().ok_or(Error::InvalidPdf)?;
        for py in y0..y1 {
            let row = (py as f64 - top) as usize * mask.width + column;
            let coverage = &mask.coverage[row..row + (x1 - x0)];
            if is_unclipped {
                paint_row(layer.row_mut(py, x0..x1), rgba, coverage, blend);
                continue;
            }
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

    /// Counts the first use of an earlier page's mask on this page. Returns
    /// `false` when the page takes no more glyphs.
    fn reuse_mask(&mut self, index: usize) -> Result<bool, Error> {
        let page = self.glyph_masks.page;
        if self.glyph_masks.entries[index].page == page {
            return Ok(true);
        }
        if !self.glyph_masks.admit() {
            return Ok(false);
        }
        let entry = &mut self.glyph_masks.entries[index];
        entry.page = page;
        let work = entry.work;
        let bytes = entry.mask.as_ref().map_or(0, |mask| mask.coverage.len());
        if self.glyph_masks.reserve(bytes, &mut self.layer_bytes) {
            self.budget.charge(work)?;
        } else {
            self.glyph_masks.entries[index].mask = None;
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
        let decoded;
        let path = if let Some(path) = self.glyph_cache.get(&outline) {
            path
        } else if self.glyph_cache.len() < MAX_CACHED_GLYPHS {
            self.glyph_cache.entry(outline).or_insert(glyph.outline())
        } else {
            decoded = glyph.outline();
            &decoded
        };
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
        if !self.glyph_masks.reserve(bytes, &mut self.layer_bytes) {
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
        Ok(Some(Mask {
            left,
            top,
            width,
            coverage,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(font: usize) -> StyleKey {
        StyleKey {
            font: font as u128,
            linear: [0; 4],
            even_odd: false,
        }
    }

    #[test]
    fn a_page_takes_a_limited_number_of_glyphs() {
        let mut masks = GlyphMasks::default();
        for index in 0..MAX_PAGE_GLYPHS {
            assert_eq!(masks.style(style(index)), Some(index as u32));
            assert!(masks.admit());
        }
        assert!(!masks.admit());
        assert_eq!(masks.style(style(MAX_PAGE_GLYPHS)), None);
        assert_eq!(masks.style(style(7)), Some(7));
        assert_eq!(masks.styles.len(), MAX_PAGE_GLYPHS);

        // The next page starts over instead of keeping them.
        let mut next = masks.next_page();
        assert!(next.styles.is_empty());
        assert_eq!(next.style(style(7)), Some(0));
        assert!(next.admit());
    }

    #[test]
    fn styles_count_toward_the_memory_of_the_next_page() {
        let mut masks = GlyphMasks::default();
        let kept = MAX_MASK_BYTES / size_of::<(StyleKey, u32)>();
        for index in 0..kept {
            masks.style(style(index));
        }
        let mut masks = masks.next_page();
        assert_eq!(masks.styles.len(), kept);
        masks.style(style(kept));
        assert!(masks.next_page().styles.is_empty());
    }
}
