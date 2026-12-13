mod jpeg;

use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::dict::keys::COLOR_TRANSFORM;
use crate::interpreter::syntax::object::stream::{
    FilterResult, ImageColorSpace, ImageData, ImageDecodeParams,
};
use std::borrow::Cow;

#[cfg(feature = "viewer")]
pub(crate) fn decode_samples(
    data: &[u8],
    size: (u32, u32),
    channels: u8,
    color_transform: Option<u8>,
) -> Option<Vec<u8>> {
    let dimensions = (
        usize::from(u16::try_from(size.0).ok()?),
        usize::from(u16::try_from(size.1).ok()?),
    );
    let decoded = jpeg::decode(data, dimensions, Some(channels), color_transform)?;
    (decoded.channels == usize::from(channels) && (decoded.width, decoded.height) == dimensions)
        .then_some(decoded.pixels)
}

pub(crate) fn decode(
    data: &[u8],
    params: &Dict<'_>,
    image_params: &ImageDecodeParams,
) -> Option<FilterResult<'static>> {
    let width = usize::from(u16::try_from(image_params.width).ok()?);
    let height = usize::from(u16::try_from(image_params.height).ok()?);
    let decoded = jpeg::decode(
        data,
        (width, height),
        image_params.num_components,
        params.get::<u8>(COLOR_TRANSFORM),
    )?;
    let image_data = ImageData {
        alpha: None,
        color_space: match decoded.channels {
            1 => Some(ImageColorSpace::Gray),
            3 => Some(ImageColorSpace::Rgb),
            4 => Some(ImageColorSpace::Cmyk),
            _ => None,
        },
        bits_per_component: 8,
        width: decoded.width as u32,
        height: decoded.height as u32,
    };
    Some(FilterResult {
        data: Cow::Owned(decoded.pixels),
        image_data: Some(image_data),
    })
}
