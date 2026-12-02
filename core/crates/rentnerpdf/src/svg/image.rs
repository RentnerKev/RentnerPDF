//! `<image>` sources: only `data:` URLs with base64 PNG, JPEG, GIF or WebP
//! data, read through the engine's raster pipeline and its pixel limit.
//! Nothing outside the markup is loaded.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::{DecodePaddingMode, general_purpose};

use crate::assets::{RasterImage, read_raster};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

/// Why an image is not drawn, for the converter's warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Skipped {
    /// Files and URLs.
    External,
    /// An SVG document as an image.
    NestedSvg,
    /// Not base64, an unknown format or unreadable data.
    Unreadable,
}

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Reads the image an `href` names.
///
/// # Errors
///
/// [`ErrorCode::LimitExceeded`] for an image beyond `max_image_pixels`;
/// images that cannot be drawn are `Ok(Err(_))`.
pub(super) fn read(href: &str, limits: &Limits) -> Result<Result<Arc<RasterImage>, Skipped>, Error> {
    let Some(data) = href
        .get(..5)
        .filter(|scheme| scheme.eq_ignore_ascii_case("data:"))
        .and_then(|_| href.get(5..))
    else {
        return Ok(Err(Skipped::External));
    };
    let Some((header, payload)) = data.split_once(',') else {
        return Ok(Err(Skipped::Unreadable));
    };
    let header = header.to_ascii_lowercase();
    let mut parameters = header.split(';').map(str::trim);
    let mime = parameters.next().unwrap_or_default();
    if mime == "image/svg+xml" {
        return Ok(Err(Skipped::NestedSvg));
    }
    if !parameters.any(|parameter| parameter == "base64") {
        return Ok(Err(Skipped::Unreadable));
    }
    let compact: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let bytes = match BASE64.decode(compact.as_bytes()) {
        Ok(bytes) => bytes,
        Err(_) => match general_purpose::URL_SAFE_NO_PAD.decode(compact.trim_end_matches('=')) {
            Ok(bytes) => bytes,
            Err(_) => return Ok(Err(Skipped::Unreadable)),
        },
    };
    match read_raster(Arc::new(bytes), limits) {
        Ok(image) => Ok(Ok(Arc::new(image))),
        Err(error) if error.code() == ErrorCode::LimitExceeded => Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("an image inside the SVG: {}", error.message()),
        )),
        Err(_) => Ok(Err(Skipped::Unreadable)),
    }
}
