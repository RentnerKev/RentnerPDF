//! Decode the engine's image resource for the direct layout rasterizer.

use super::{Image, ImageColorspace, Repr, png};
use crate::viewer::Error;

pub(crate) struct ViewerPixels {
    color: Vec<u8>,
    alpha: Option<Vec<u8>>,
    channels: usize,
    bytes_per_sample: usize,
}

impl ViewerPixels {
    pub(crate) fn byte_len(&self) -> usize {
        self.color
            .len()
            .saturating_add(self.alpha.as_ref().map_or(0, Vec::len))
    }

    #[inline]
    pub(crate) fn pixel(&self, index: usize) -> Option<[u8; 4]> {
        let step = self.bytes_per_sample;
        let start = index * self.channels * step;
        let r = *self.color.get(start)?;
        let (g, b) = if self.channels == 1 {
            (r, r)
        } else {
            (
                *self.color.get(start + step)?,
                *self.color.get(start + 2 * step)?,
            )
        };
        let alpha = match &self.alpha {
            Some(alpha) => *alpha.get(index * step)?,
            None => 255,
        };
        Some([r, g, b, alpha])
    }
}

impl Image {
    pub(crate) fn viewer_pixels(&self) -> Result<ViewerPixels, Error> {
        let metadata = &self.0.metadata;
        if metadata.icc.is_some() || metadata.color_space == ImageColorspace::Cmyk {
            return Err(Error::UnsupportedContent);
        }
        let (width, height) = metadata.size;
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or(Error::Limit)?;
        let channels = usize::from(metadata.color_space.num_components());
        let mut bytes_per_sample = 1usize;
        let (color, alpha) = match self.0.inner.as_ref().map_err(|_| Error::InvalidLayout)? {
            Repr::Jpeg(jpeg) => {
                let samples = crate::interpreter::syntax::filter::jpeg_samples(
                    jpeg.data.as_ref(),
                    metadata.size,
                    metadata.color_space.num_components(),
                    jpeg.disable_color_transform.then_some(0),
                )
                .ok_or(Error::UnsupportedContent)?;
                (samples, None)
            }
            Repr::Png(png) => {
                bytes_per_sample = if png.bit_depth == 16 { 2 } else { 1 };
                let samples = png::pixels::decode(
                    &png::Header {
                        size: (width, height),
                        depth: png.bit_depth,
                        color: png.color_type,
                        interlaced: false,
                    },
                    png.data.as_ref(),
                    png.palette.as_deref().unwrap_or_default(),
                    None,
                )
                .map_err(|_| Error::InvalidLayout)?;
                (samples, None)
            }
            Repr::Sampled(samples) => {
                bytes_per_sample = usize::from(samples.bits_per_component.as_u8() / 8);
                #[cfg(not(rentnerpdf_layout_viewer))]
                let (color, alpha) = {
                    let alpha_len = pixels.checked_mul(bytes_per_sample).ok_or(Error::Limit)?;
                    let color_len = alpha_len.checked_mul(channels).ok_or(Error::Limit)?;
                    let alpha = samples
                        .alpha_channel
                        .as_ref()
                        .map(|bytes| inflate(bytes.as_ref(), alpha_len))
                        .transpose()?;
                    let color = inflate(samples.color_channel.as_ref(), color_len)?;
                    (color, alpha)
                };
                #[cfg(rentnerpdf_layout_viewer)]
                let (color, alpha) = {
                    let alpha_len = pixels.checked_mul(bytes_per_sample).ok_or(Error::Limit)?;
                    let alpha = match &samples.alpha_channel {
                        Some(bytes) => {
                            let bytes = bytes.as_ref();
                            if bytes.len() != alpha_len {
                                return Err(Error::InvalidLayout);
                            }
                            Some(bytes.to_vec())
                        }
                        None => None,
                    };
                    (samples.color_channel.as_ref().to_vec(), alpha)
                };
                (color, alpha)
            }
        };
        let expected_color = pixels
            .checked_mul(channels)
            .and_then(|value| value.checked_mul(bytes_per_sample))
            .ok_or(Error::Limit)?;
        if color.len() != expected_color {
            return Err(Error::InvalidLayout);
        }
        Ok(ViewerPixels {
            color,
            alpha,
            channels,
            bytes_per_sample,
        })
    }
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn inflate(data: &[u8], length: usize) -> Result<Vec<u8>, Error> {
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(length).map_err(|_| Error::Limit)?;
    crate::deflate::inflate_zlib(data, |chunk| {
        if chunk.len() > length - buffer.len() {
            return Err(());
        }
        buffer.extend_from_slice(chunk);
        Ok(())
    })
    .map_err(|_| Error::InvalidLayout)?;
    if buffer.len() != length {
        return Err(Error::InvalidLayout);
    }
    Ok(buffer)
}
