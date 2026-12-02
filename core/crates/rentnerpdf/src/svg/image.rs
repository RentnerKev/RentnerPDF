//! `<image>` sources: only `data:` URLs with PNG, JPEG, GIF or WebP
//! data, read through the engine's raster pipeline and its pixel limit.
//! Nothing outside the markup is loaded.

use std::borrow::Cow;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::{DecodePaddingMode, general_purpose};

use crate::assets::{RasterImage, read_embedded_raster};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

/// Why an image is not drawn, for the converter's warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Skipped {
    /// Files and URLs.
    External,
    /// An SVG document as an image.
    NestedSvg,
    /// Invalid encoding, an unknown format or unreadable data.
    Unreadable,
}

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub(super) fn is_data_url(href: &str) -> bool {
    href.get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
}

/// Reads the image an `href` names.
///
/// # Errors
///
/// [`ErrorCode::LimitExceeded`] beyond the per-image or remaining render
/// pixel budget. Images that cannot be drawn are `Ok(Err(_))`.
pub(super) fn read(
    href: &str,
    limits: &Limits,
    remaining_pixels: &mut u64,
) -> Result<Result<Arc<RasterImage>, Skipped>, Error> {
    if !is_data_url(href) {
        return Ok(Err(Skipped::External));
    }
    let data = &href[5..];
    let Some((header, payload)) = data.split_once(',') else {
        return Ok(Err(Skipped::Unreadable));
    };
    let mut parameters = header.split(';').map(str::trim);
    let mime = parameters.next().unwrap_or_default();
    if mime.eq_ignore_ascii_case("image/svg+xml") {
        return Ok(Err(Skipped::NestedSvg));
    }
    let Some(payload) = percent_decode(payload.as_bytes()) else {
        return Ok(Err(Skipped::Unreadable));
    };
    let bytes = if parameters.any(|parameter| parameter.eq_ignore_ascii_case("base64")) {
        let compact: Cow<'_, [u8]> = if payload.iter().any(u8::is_ascii_whitespace) {
            Cow::Owned(
                payload
                    .iter()
                    .copied()
                    .filter(|byte| !byte.is_ascii_whitespace())
                    .collect(),
            )
        } else {
            payload
        };
        match BASE64.decode(&compact).or_else(|_| {
            let end = compact
                .iter()
                .rposition(|&byte| byte != b'=')
                .map_or(0, |end| end + 1);
            general_purpose::URL_SAFE_NO_PAD.decode(&compact[..end])
        }) {
            Ok(bytes) => bytes,
            Err(_) => return Ok(Err(Skipped::Unreadable)),
        }
    } else {
        payload.into_owned()
    };
    match read_embedded_raster(bytes, limits, remaining_pixels) {
        Ok(image) => Ok(Ok(Arc::new(image))),
        Err(error) if error.code() == ErrorCode::LimitExceeded => Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("an image inside the SVG: {}", error.message()),
        )),
        Err(_) => Ok(Err(Skipped::Unreadable)),
    }
}

fn percent_decode(payload: &[u8]) -> Option<Cow<'_, [u8]>> {
    if !payload.contains(&b'%') {
        return Some(Cow::Borrowed(payload));
    }
    let mut decoded = Vec::with_capacity(payload.len());
    let mut bytes = payload.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)? as u8;
            let low = char::from(bytes.next()?).to_digit(16)? as u8;
            decoded.push(high * 16 + low);
        } else {
            decoded.push(byte);
        }
    }
    Some(Cow::Owned(decoded))
}
