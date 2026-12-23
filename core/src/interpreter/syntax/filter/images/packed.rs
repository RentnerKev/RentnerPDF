//! The buffer in which a decoded image travels between the modules.

use std::borrow::Cow;

use crate::interpreter::syntax::object::stream::{FilterResult, ImageColorSpace, ImageData};

const NO_ALPHA: u32 = u32::MAX;
/// The numbers behind the samples: width, height, colour space, bits per
/// component and the lengths of the samples and the alpha channel.
const FIELDS: usize = 6;

/// A decoded image in one buffer: its samples, its alpha channel and the
/// fields as little-endian numbers. The samples come first, so neither side
/// has to move them.
pub(crate) fn pack_image(image: FilterResult<'_>) -> Option<Vec<u8>> {
    let info = image.image_data?;
    let mut bytes = image.data.into_owned();
    let color_space = match info.color_space? {
        ImageColorSpace::Unknown(channels) => u32::from(channels),
        ImageColorSpace::Gray => 256,
        ImageColorSpace::Rgb => 257,
        ImageColorSpace::Cmyk => 258,
    };
    let samples = u32::try_from(bytes.len()).ok()?;
    let alpha = info.alpha.unwrap_or_default();
    let alpha_len = match u32::try_from(alpha.len()).ok()? {
        0 => NO_ALPHA,
        len => len,
    };
    bytes.try_reserve_exact(alpha.len() + FIELDS * 4).ok()?;
    bytes.extend_from_slice(&alpha);
    for field in [
        info.width,
        info.height,
        color_space,
        info.bits_per_component.into(),
        samples,
        alpha_len,
    ] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    Some(bytes)
}

/// The image of [`pack_image`], or `None` for other bytes.
pub(crate) fn unpack_image(mut bytes: Vec<u8>) -> Option<FilterResult<'static>> {
    let (rest, fields) = bytes.split_last_chunk::<{ FIELDS * 4 }>()?;
    let mut fields = fields
        .as_chunks::<4>()
        .0
        .iter()
        .map(|field| u32::from_le_bytes(*field));
    let mut field = || fields.next();
    let (width, height) = (field()?, field()?);
    let color_space = match field()? {
        256 => ImageColorSpace::Gray,
        257 => ImageColorSpace::Rgb,
        258 => ImageColorSpace::Cmyk,
        channels => ImageColorSpace::Unknown(u8::try_from(channels).ok()?),
    };
    let bits_per_component = u8::try_from(field()?).ok()?;
    let (_, alpha) = rest.split_at_checked(field()? as usize)?;
    let samples = rest.len() - alpha.len();
    let alpha = match field()? {
        NO_ALPHA if alpha.is_empty() => None,
        len if len as usize == alpha.len() => Some(alpha.to_vec()),
        _ => return None,
    };
    bytes.truncate(samples);
    Some(FilterResult {
        data: Cow::Owned(bytes),
        image_data: Some(ImageData {
            alpha,
            color_space: Some(color_space),
            bits_per_component,
            width,
            height,
        }),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn image(alpha: Option<Vec<u8>>, color_space: ImageColorSpace) -> FilterResult<'static> {
        FilterResult {
            data: Cow::Borrowed(&[1, 2, 3, 4, 5, 6]),
            image_data: Some(ImageData {
                alpha,
                color_space: Some(color_space),
                bits_per_component: 8,
                width: 3,
                height: 2,
            }),
        }
    }

    #[test]
    fn a_packed_image_arrives_unchanged() {
        for (alpha, color_space) in [
            (None, ImageColorSpace::Gray),
            (Some(vec![7; 6]), ImageColorSpace::Rgb),
            (None, ImageColorSpace::Cmyk),
            (Some(vec![9; 6]), ImageColorSpace::Unknown(255)),
        ] {
            let packed = pack_image(image(alpha.clone(), color_space)).unwrap();
            let unpacked = unpack_image(packed).unwrap();
            assert_eq!(unpacked.data.as_ref(), [1, 2, 3, 4, 5, 6]);
            let info = unpacked.image_data.unwrap();
            assert_eq!(info.alpha, alpha);
            assert_eq!(
                format!("{:?}", info.color_space),
                format!("{:?}", Some(color_space))
            );
            assert_eq!(
                (info.width, info.height, info.bits_per_component),
                (3, 2, 8)
            );
        }
    }

    #[test]
    fn other_bytes_are_no_image() {
        let packed = pack_image(image(Some(vec![7; 6]), ImageColorSpace::Rgb)).unwrap();
        for length in 0..packed.len() {
            assert!(unpack_image(packed[packed.len() - length..].to_vec()).is_none());
        }
        // A colour space, a depth and lengths that no image has.
        for (field, value) in [(2, 300_u32), (3, 256), (4, 100), (4, 5), (5, 5)] {
            let mut bytes = packed.clone();
            let start = bytes.len() - (FIELDS - field) * 4;
            bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
            assert!(unpack_image(bytes).is_none(), "field {field}: {value}");
        }
    }
}
