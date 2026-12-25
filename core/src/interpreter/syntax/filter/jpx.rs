use crate::interpreter::codec::jpx::{ColorSpace, DecoderContext, Image};
use crate::interpreter::syntax::bit_reader::BitWriter;
use crate::interpreter::syntax::filter::FilterResult;
use crate::interpreter::syntax::object::stream::{ImageColorSpace, ImageData, ImageDecodeParams};
use std::borrow::Cow;
use std::vec;

impl ImageColorSpace {
    fn num_components(&self) -> u8 {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
            Self::Unknown(num) => *num,
        }
    }
}

pub(crate) fn decode(data: &[u8], params: &ImageDecodeParams) -> Option<FilterResult<'static>> {
    use crate::interpreter::syntax::object::stream::ImageColorSpace;

    // Palette indices stay unresolved and malformed input is decoded leniently, which the
    // in-tree decoder always does. A raw codestream takes its colour space from the image
    // dictionary, like in hayro-syntax 0.10: on its own, four components would be taken for
    // RGB with alpha even in a CMYK image.
    let image = params
        .num_components
        .filter(|_| !params.is_indexed)
        .and_then(|channels| from_codestream(data, channels, params.target_dimension))
        .or_else(|| Image::new(data, params.target_dimension).ok())?;

    let width = image.width();
    let height = image.height();
    // Palette indices keep the precision of the codestream. `BitsPerComponent` does not
    // apply to `JPXDecode` (PDF 2.0, 8.9.5.1), and a different value would misread them.
    let bpc = if params.is_indexed {
        image.original_bit_depth()
    } else {
        8
    };
    let cs = match image.color_space() {
        ColorSpace::Gray => ImageColorSpace::Gray,
        ColorSpace::Rgb => ImageColorSpace::Rgb,
        ColorSpace::Cmyk => ImageColorSpace::Cmyk,
        ColorSpace::Unknown { num_channels } => ImageColorSpace::Unknown(*num_channels),
        ColorSpace::Icc {
            num_channels: num_components,
        } => match num_components {
            1 => ImageColorSpace::Gray,
            3 => ImageColorSpace::Rgb,
            4 => ImageColorSpace::Cmyk,
            _ => return None,
        },
    };
    let mut decoder_context = DecoderContext::default();
    let (mut data, alpha) = image
        .decode(&mut decoder_context)
        .ok()?
        .color_and_alpha_u8(image.has_alpha())?;

    // The decoded image is always 8-bit, so if necessary we have to rescale ourselves. Alpha
    // stays 8-bit: it becomes the soft mask as it is.
    if bpc != 8 {
        data = scale(&data, bpc, cs.num_components(), width, height)?;
    }

    Some(FilterResult {
        data: Cow::Owned(data),
        image_data: Some(ImageData {
            alpha,
            color_space: Some(cs),
            bits_per_component: bpc,
            width,
            height,
        }),
    })
}

/// Parse a raw codestream with the colour channels of the image dictionary, unless its
/// components are not these channels with an optional alpha.
fn from_codestream<'a>(
    data: &'a [u8],
    channels: u8,
    target_dimension: Option<(u32, u32)>,
) -> Option<Image<'a>> {
    let image = Image::from_codestream(data, channels, target_dimension).ok()?;
    let channels = usize::from(channels);

    (image.num_components() == channels || image.num_components() == channels + 1).then_some(image)
}

fn scale(
    data: &[u8],
    bit_per_component: u8,
    num_components: u8,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    // Up to 32 bits, which a 32-bit sample value holds.
    if bit_per_component == 0 || bit_per_component > 32 {
        return None;
    }

    let div_factor = ((1 << 8) - 1) as f32;
    let mul_factor = ((1_u64 << bit_per_component) - 1) as f32;

    let bits_per_row = (width as usize)
        .checked_mul(num_components as usize)?
        .checked_mul(bit_per_component as usize)?;
    let input_len = bits_per_row.div_ceil(8).checked_mul(height as usize)?;
    let mut input = vec![0; input_len];
    let mut writer = BitWriter::new(&mut input, bit_per_component)?;
    let components_per_row = (num_components as usize).checked_mul(width as usize)?;

    if components_per_row == 0 {
        return None;
    }

    for bytes in data.chunks_exact(components_per_row) {
        for byte in bytes {
            let scaled = ((*byte as f32 / div_factor) * mul_factor + 0.5) as u32;
            writer.write(scaled)?;
        }

        writer.align();
    }

    // The writer counts bits.
    let final_len = writer.cur_pos().div_ceil(8);
    input.truncate(final_len);

    Some(input)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests;
