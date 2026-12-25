//! The images of a letterhead.

use std::sync::Arc;

use crate::interpreter::{ImageData, LumaData};
use crate::pdf::image::{BitsPerComponent, CustomImage, ImageColorspace};

/// Decoded pixels as an image of the PDF output: 8-bit RGB or gray, optionally with an
/// alpha channel of the same size.
#[derive(Clone, Hash)]
pub(super) struct Pixels {
    pub(super) color: Arc<Vec<u8>>,
    alpha: Option<Arc<Vec<u8>>>,
    pub(super) width: u32,
    pub(super) height: u32,
    space: ImageColorspace,
}

impl Pixels {
    /// `width` × `height` × `channels` bytes, if that fits in memory.
    fn len(width: u32, height: u32, channels: u64) -> Option<usize> {
        usize::try_from(
            u64::from(width)
                .checked_mul(u64::from(height))?
                .checked_mul(channels)?,
        )
        .ok()
    }

    fn new(
        color: Vec<u8>,
        alpha: Option<Vec<u8>>,
        width: u32,
        height: u32,
        space: ImageColorspace,
    ) -> Option<Self> {
        let channels = match space {
            ImageColorspace::Rgb => 3,
            ImageColorspace::Luma => 1,
            ImageColorspace::Cmyk => 4,
        };
        let pixels = Self::len(width, height, 1)?;
        if pixels == 0 || color.len() != Self::len(width, height, channels)? {
            return None;
        }
        // An opaque alpha channel would only add a soft mask.
        let alpha = alpha.filter(|alpha| alpha.iter().any(|&value| value < u8::MAX));
        if alpha.as_ref().is_some_and(|alpha| alpha.len() != pixels) {
            return None;
        }
        Some(Self {
            color: Arc::new(color),
            alpha: alpha.map(Arc::new),
            width,
            height,
            space,
        })
    }

    /// A decoded image with its alpha channel, resampled to the image's
    /// size (nearest neighbour) when it differs.
    pub(super) fn decoded(data: ImageData, alpha: Option<LumaData>) -> Option<Self> {
        let (color, width, height, space) = match data {
            ImageData::Rgb(rgb) => (rgb.data, rgb.width, rgb.height, ImageColorspace::Rgb),
            ImageData::Luma(luma) => (luma.data, luma.width, luma.height, ImageColorspace::Luma),
        };
        let alpha = alpha.and_then(|alpha| resample(alpha, width, height));
        Self::new(color, alpha, width, height, space)
    }

    /// A stencil mask in one color.
    pub(super) fn stencil(color: [u8; 3], luma: LumaData) -> Option<Self> {
        let pixels = Self::len(luma.width, luma.height, 1)?;
        // The caller places this sample at the original image size. Partial
        // coverage must remain attached to the original image as its alpha plane.
        if pixels > 0
            && luma.data.len() == pixels
            && luma.data.iter().all(|&value| value == u8::MAX)
        {
            return Self::new(color.to_vec(), None, 1, 1, ImageColorspace::Rgb);
        }
        let mut channels = Vec::with_capacity(pixels.checked_mul(3)?);
        for _ in 0..pixels {
            channels.extend_from_slice(&color);
        }
        Self::new(
            channels,
            Some(luma.data),
            luma.width,
            luma.height,
            ImageColorspace::Rgb,
        )
    }

    /// A stencil mask as gray values.
    pub(super) fn gray(luma: LumaData) -> Option<Self> {
        Self::new(
            luma.data,
            None,
            luma.width,
            luma.height,
            ImageColorspace::Luma,
        )
    }

    /// Straight RGBA pixels.
    pub(super) fn rgba(data: &[u8], width: u32, height: u32, transparent: bool) -> Option<Self> {
        let pixels = Self::len(width, height, 1)?;
        let mut color = Vec::with_capacity(pixels.checked_mul(3)?);
        let mut alpha = Vec::with_capacity(if transparent { pixels } else { 0 });
        for &[red, green, blue, opacity] in data.as_chunks::<4>().0 {
            color.extend_from_slice(&[red, green, blue]);
            if transparent {
                alpha.push(opacity);
            }
        }
        Self::new(
            color,
            transparent.then_some(alpha),
            width,
            height,
            ImageColorspace::Rgb,
        )
    }
}

impl CustomImage for Pixels {
    fn color_channel(&self) -> &[u8] {
        &self.color
    }

    fn alpha_channel(&self) -> Option<&[u8]> {
        self.alpha.as_deref().map(Vec::as_slice)
    }

    fn bits_per_component(&self) -> BitsPerComponent {
        BitsPerComponent::Eight
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }

    fn color_space(&self) -> ImageColorspace {
        self.space
    }
}

/// `alpha` at `width` × `height`, nearest neighbour.
fn resample(alpha: LumaData, width: u32, height: u32) -> Option<Vec<u8>> {
    if alpha.width == width && alpha.height == height {
        return Some(alpha.data);
    }
    if alpha.width == 0 || alpha.height == 0 {
        return None;
    }
    let source = usize::try_from(alpha.width).ok()?;
    let mut resampled = Vec::with_capacity(Pixels::len(width, height, 1)?);
    for y in 0..height {
        let row = u64::from(y) * u64::from(alpha.height) / u64::from(height);
        let row = usize::try_from(row).ok()?.checked_mul(source)?;
        for x in 0..width {
            let column = u64::from(x) * u64::from(alpha.width) / u64::from(width);
            let column = usize::try_from(column).ok()?;
            resampled.push(alpha.data.get(row + column).copied().unwrap_or(u8::MAX));
        }
    }
    Some(resampled)
}
