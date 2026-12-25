//! The clips that limit what is drawn.

use std::ops::Range;

use super::blend::multiply_alpha;
use super::fill::rect_axis_coverage;
use super::geometry::{axis_aligned_rect, intersect_rects, path_pixel_bounds};
use super::pixels::{PixelRect, try_vec};
use super::{Canvas, MAX_STACK_DEPTH};
use crate::geometry::{Affine, Rect};
use crate::interpreter::ClipPath;
use crate::viewer::Error;
use crate::viewer::raster;

pub(super) enum Clip {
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
    pub(super) fn rect(&self) -> Rect {
        match *self {
            Self::Rect(rect) | Self::Mask { rect, .. } | Self::RectOverMask { rect, .. } => rect,
        }
    }

    pub(super) fn bytes(&self) -> usize {
        match self {
            Self::Mask { data, .. } => data.len(),
            Self::Rect(_) | Self::RectOverMask { .. } => 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ActiveClip<'a> {
    rect: Rect,
    pub(super) mask: Option<(PixelRect, &'a [u8])>,
}

impl ActiveClip<'_> {
    /// Whether the clip leaves all of these pixels as they are.
    pub(super) fn contains(&self, columns: Range<usize>, rows: Range<usize>) -> bool {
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
    pub(super) fn coverage(&self, x: usize, y: usize, coverage: u8) -> u8 {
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

impl<'a> Canvas<'a> {
    pub(super) fn active_clip_rect(&self) -> Rect {
        self.clips
            .last()
            .map_or_else(|| self.full_rect(), Clip::rect)
    }

    pub(super) fn active_clip_pixels(&self) -> PixelRect {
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

    pub(in crate::viewer) fn clip_rect(&mut self, rect: Rect) -> Result<(), Error> {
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

    pub(in crate::viewer) fn clip(&mut self, clip_path: &ClipPath) -> Result<(), Error> {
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

    pub(in crate::viewer) fn remove_clip(&mut self) -> Result<(), Error> {
        let popped = self.clips.pop().ok_or(Error::InvalidPdf)?;
        self.layer_bytes = self.layer_bytes.saturating_sub(popped.bytes());
        Ok(())
    }
}

pub(super) fn active_clip(clips: &[Clip]) -> Option<ActiveClip<'_>> {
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
