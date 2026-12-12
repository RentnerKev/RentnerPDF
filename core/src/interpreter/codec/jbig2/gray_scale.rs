//! Gray-scale images of halftone regions (T.88 Annex C): one bitplane per bit, Gray-coded,
//! decoded with MMR or with generic region decoding.

use crate::interpreter::codec::jbig2::DecodeState;
use crate::interpreter::codec::jbig2::bitmap::{Bitmap, MAX_DIMENSION};
use crate::interpreter::codec::jbig2::decode::generic::{ContextGatherer, decode_bitmap_mmr};
use crate::interpreter::codec::jbig2::decode::{AdaptiveTemplatePixel, Template};
use crate::interpreter::codec::jbig2::error::{OverflowError, ParseError, Result, bail};
use crate::interpreter::codec::jbig2::memory::MemoryBudget;
use crate::interpreter::codec::mq::{ArithmeticDecoder, ArithmeticDecoderContext};

#[derive(Debug, Clone)]
pub(crate) struct GrayScaleParams<'a> {
    pub(crate) use_mmr: bool,
    pub(crate) bits_per_pixel: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) template: Template,
    pub(crate) skip_mask: Option<&'a [u32]>,
}

#[inline(always)]
pub(crate) fn decode_gray_scale_image(
    data: &[u8],
    params: &GrayScaleParams<'_>,
    ctx: &mut DecodeState,
) -> Result<GrayScaleImage> {
    if params.use_mmr {
        decode_mmr(data, params, &mut ctx.budget)
    } else {
        decode_arithmetic(data, params, ctx)
    }
}

fn decode_mmr(
    data: &[u8],
    params: &GrayScaleParams<'_>,
    budget: &mut MemoryBudget,
) -> Result<GrayScaleImage> {
    let width = params.width;
    let height = params.height;
    let bits_per_pixel = params.bits_per_pixel;

    let mut offset = 0;
    decode_bitplanes(width, height, bits_per_pixel, budget, |_, bitplane| {
        offset += decode_bitmap_mmr(bitplane, data.get(offset..).unwrap_or_default());

        Ok(())
    })
}

fn decode_arithmetic(
    data: &[u8],
    params: &GrayScaleParams<'_>,
    ctx: &mut DecodeState,
) -> Result<GrayScaleImage> {
    let width = params.width;
    let height = params.height;

    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        bail!(OverflowError::BitmapDimension);
    }

    let bits_per_pixel = params.bits_per_pixel;
    let skip_mask = params.skip_mask;
    let skip_stride = width.div_ceil(32);
    let template = params.template;

    let at_pixels: [AdaptiveTemplatePixel; 4] = match template {
        Template::Template0 => [
            AdaptiveTemplatePixel { x: 3, y: -1 },
            AdaptiveTemplatePixel { x: -3, y: -1 },
            AdaptiveTemplatePixel { x: 2, y: -2 },
            AdaptiveTemplatePixel { x: -2, y: -2 },
        ],
        Template::Template1 => [
            AdaptiveTemplatePixel { x: 3, y: -1 },
            AdaptiveTemplatePixel::default(),
            AdaptiveTemplatePixel::default(),
            AdaptiveTemplatePixel::default(),
        ],
        Template::Template2 | Template::Template3 => [
            AdaptiveTemplatePixel { x: 2, y: -1 },
            AdaptiveTemplatePixel::default(),
            AdaptiveTemplatePixel::default(),
            AdaptiveTemplatePixel::default(),
        ],
    };

    let mut decoder = ArithmeticDecoder::new(data);
    ctx.contexts.clear();
    ctx.contexts.resize(
        1 << template.context_bits(),
        ArithmeticDecoderContext::default(),
    );

    // The context gatherers are separate functions per template; a closure parameter
    // would make the hot loop slower.
    macro_rules! gs_decode_loop {
        ($gather:expr) => {
            decode_bitplanes(
                width,
                height,
                bits_per_pixel,
                &mut ctx.budget,
                |_, bitplane| {
                    let mut gatherer = ContextGatherer::new(template, &at_pixels);

                    for y in 0..height {
                        if decoder.is_exhausted() {
                            bail!(ParseError::UnexpectedEof);
                        }

                        decoder.count_decisions(width);
                        gatherer.start_row(bitplane, y);
                        for x in 0..width {
                            gatherer.maybe_reload_buffers(bitplane, x);

                            if let Some(mask) = skip_mask {
                                let word_idx = (y * skip_stride + x / 32) as usize;
                                let bit_pos = 31 - (x % 32);
                                if (mask[word_idx] >> bit_pos) & 1 != 0 {
                                    // Still need to update the context.
                                    let _ = ($gather)(&mut gatherer, bitplane, x);

                                    continue;
                                }
                            }

                            let context = ($gather)(&mut gatherer, bitplane, x);
                            let pixel = decoder.read_bit(&mut ctx.contexts[context as usize]);
                            let value = pixel as u8;

                            if value != 0 {
                                bitplane.set_pixel(x, y, value);
                                gatherer.update_current_row(x, value);
                            }
                        }
                    }

                    Ok(())
                },
            )
        };
    }

    match template {
        Template::Template0 => gs_decode_loop!(ContextGatherer::gather_template0_default),
        Template::Template1 => gs_decode_loop!(ContextGatherer::gather_template1_default),
        Template::Template2 => gs_decode_loop!(ContextGatherer::gather_template2_default),
        Template::Template3 => gs_decode_loop!(ContextGatherer::gather_template3_default),
    }
}

/// The bitplanes of a gray-scale image, most significant last, already converted from the
/// Gray code.
pub(crate) struct GrayScaleImage {
    width: u32,
    planes: Vec<Bitmap>,
}

impl GrayScaleImage {
    /// Write the gray-scale values of row `y` into `row`, which holds at least `width` values.
    pub(crate) fn row_values(&self, y: u32, row: &mut [u32]) {
        row.fill(0);

        for (j, plane) in self.planes.iter().enumerate() {
            let start = (y * plane.stride) as usize;
            let words = &plane.data[start..start + plane.stride as usize];

            for (x, value) in row.iter_mut().enumerate().take(self.width as usize) {
                if (words[x / 32] >> (31 - x % 32)) & 1 != 0 {
                    *value |= 1 << j;
                }
            }
        }
    }
}

// Decodes the bitplanes from the most significant one down and undoes the Gray coding by
// XOR-ing each plane with the one decoded before it.
#[inline(never)]
fn decode_bitplanes<F>(
    width: u32,
    height: u32,
    bits_per_pixel: u32,
    budget: &mut MemoryBudget,
    mut decode_next: F,
) -> Result<GrayScaleImage>
where
    F: FnMut(u32, &mut Bitmap) -> Result<()>,
{
    let mut planes: Vec<Bitmap> = Vec::with_capacity(bits_per_pixel as usize);

    for j in (0..bits_per_pixel).rev() {
        let mut bitplane = Bitmap::new(width, height, budget)?;
        decode_next(j, &mut bitplane)?;

        if let Some(previous) = planes.last() {
            for (word, previous) in bitplane.data.iter_mut().zip(&previous.data) {
                *word ^= previous;
            }
        }

        planes.push(bitplane);
    }

    planes.reverse();

    Ok(GrayScaleImage { width, planes })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn row_values_combine_the_bitplanes() {
        let budget = &mut MemoryBudget::new(usize::MAX);
        let mut low = Bitmap::new(40, 2, budget).unwrap();
        let mut high = Bitmap::new(40, 2, budget).unwrap();
        low.set_pixel(1, 1, 1);
        low.set_pixel(39, 1, 1);
        high.set_pixel(1, 1, 1);
        high.set_pixel(33, 1, 1);

        let image = GrayScaleImage {
            width: 40,
            planes: vec![low, high],
        };
        let mut row = vec![7; 40];
        image.row_values(1, &mut row);

        let mut expected = vec![0; 40];
        expected[1] = 3;
        expected[33] = 2;
        expected[39] = 1;
        assert_eq!(row, expected);
    }
}
