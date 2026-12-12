use crate::interpreter::codec::jbig2::{Globals, Page};
use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::Stream;
use crate::interpreter::syntax::object::dict::keys::JBIG2_GLOBALS;
use crate::interpreter::syntax::object::stream::{
    FilterResult, ImageColorSpace, ImageData, ImageDecodeParams,
};
use std::borrow::Cow;

/// Decode JBIG2 data from a PDF stream.
///
/// The `params` dictionary may contain a `JBIG2Globals` entry pointing to
/// a stream with shared symbol dictionaries.
pub(crate) fn decode(
    data: &[u8],
    params: &Dict<'_>,
    image_params: &ImageDecodeParams,
) -> Option<FilterResult<'static>> {
    // The dictionaries of the globals and the page are freed before the output is allocated.
    let bitmap = {
        let globals = params
            .get::<Stream<'_>>(JBIG2_GLOBALS)
            .and_then(|g| g.decoded_data().ok());

        let globals = globals
            .map(|globals| Globals::new(&globals))
            .transpose()
            .ok()?;
        let page = Page::new_embedded(data, globals.as_ref()).ok()?;
        page.decode().ok()?
    };

    // Whenever possible (if we don't have an indexed color space), we convert
    // the data as 8-bit instead of 1-bit, so that it can be easier converted
    // into an RGBA8 image. Pages too large for 8-bit samples stay 1-bit.
    let samples = if image_params.is_indexed {
        None
    } else {
        bitmap.data_u8().ok()
    };

    let (decoded, bpc) = match samples {
        Some(samples) => (samples, 8),
        None => (pack_rows(bitmap.rows(), bitmap.width())?, 1),
    };

    Some(FilterResult {
        data: Cow::Owned(decoded),
        image_data: Some(ImageData {
            alpha: None,
            color_space: Some(ImageColorSpace::Gray),
            bits_per_component: bpc,
            width: bitmap.width(),
            height: bitmap.height(),
        }),
    })
}

/// The pixels as 1-bit samples, inverted because JBIG2 uses black = 1 and white = 0, but
/// PDF uses the opposite. Rows are padded to the byte boundary with zero bits.
fn pack_rows<'a>(rows: impl ExactSizeIterator<Item = &'a [u32]>, width: u32) -> Option<Vec<u8>> {
    let width = width as usize;
    let row_bytes = width.div_ceil(8);
    let (full_words, last_bytes) = (row_bytes / 4, row_bytes % 4);
    let padding_mask = !0_u8 << ((8 - width % 8) % 8);

    let mut packed = Vec::new();
    packed
        .try_reserve_exact(row_bytes.checked_mul(rows.len())?)
        .ok()?;

    for row in rows {
        for word in row.iter().take(full_words) {
            packed.extend_from_slice(&(!word).to_be_bytes());
        }

        if let Some(word) = row.get(full_words).filter(|_| last_bytes != 0) {
            packed.extend_from_slice(&(!word).to_be_bytes()[..last_bytes]);
        }

        if let Some(last) = packed.last_mut() {
            *last &= padding_mask;
        }
    }

    Some(packed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn packed(rows: &[u32], stride: usize, width: u32) -> Vec<u8> {
        pack_rows(rows.chunks_exact(stride), width).unwrap()
    }

    #[test]
    fn rows_are_inverted_and_padded() {
        assert_eq!(
            packed(&[0xF00F_0000, 0x0000_0000], 1, 12),
            [0x0F, 0xF0, 0xFF, 0xF0]
        );
        assert_eq!(packed(&[0x0000_0001], 1, 32), [0xFF, 0xFF, 0xFF, 0xFE]);
    }

    #[test]
    fn rows_end_inside_a_word() {
        let rows = [0xFFFF_FFFF, 0x8000_0000];
        assert_eq!(packed(&rows, 2, 40), [0x00, 0x00, 0x00, 0x00, 0x7F]);
        assert_eq!(packed(&rows, 2, 33), [0x00, 0x00, 0x00, 0x00, 0x00]);
    }
}
