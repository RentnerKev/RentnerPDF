//! `<image>` sources: only `data:` URLs with PNG, JPEG, GIF or WebP
//! data, read through the engine's raster pipeline and its pixel limit.
//! Nothing outside the markup is loaded.

use std::borrow::Cow;
use std::sync::Arc;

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
        let Some(decoded) = decode_base64(&payload) else {
            return Ok(Err(Skipped::Unreadable));
        };
        decoded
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

fn decode_base64(payload: &[u8]) -> Option<Vec<u8>> {
    let compact: Cow<'_, [u8]> = if payload.iter().any(u8::is_ascii_whitespace) {
        Cow::Owned(
            payload
                .iter()
                .copied()
                .filter(|byte| !byte.is_ascii_whitespace())
                .collect(),
        )
    } else {
        Cow::Borrowed(payload)
    };
    let end = compact
        .iter()
        .rposition(|&byte| byte != b'=')
        .map_or(0, |index| index + 1);
    let (symbols, padding) = compact.split_at(end);
    let mut decoded = Vec::with_capacity(symbols.len() / 4 * 3 + symbols.len() % 4 * 6 / 8);
    let mut pending = 0_u16;
    let mut bits = 0;
    let mut standard = false;
    let mut url_safe = false;
    for &byte in symbols {
        standard |= matches!(byte, b'+' | b'/');
        url_safe |= matches!(byte, b'-' | b'_');
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        pending = (pending << 6) | u16::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push((pending >> bits) as u8);
            pending &= (1 << bits) - 1;
        }
    }

    // The URL-safe fallback has always stripped all trailing padding.
    // Standard Base64 allows up to one '=' per two spare bits.
    if bits == 6 || pending != 0 || (standard && (url_safe || padding.len() > bits / 2)) {
        return None;
    }
    Some(decoded)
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

#[cfg(test)]
mod tests {
    use super::decode_base64;

    #[test]
    fn base64_data_url_alphabets_padding_and_whitespace() {
        for (encoded, expected) in [
            (b" Zg \r\n= \t=".as_slice(), b"f".as_slice()),
            (b"Zg====", b"f"),
            (b"/w=", b"\xff"),
            (b"/w", b"\xff"),
            (b"_w====", b"\xff"),
            (b"+/8=", b"\xfb\xff"),
            (b"-_8=", b"\xfb\xff"),
        ] {
            assert_eq!(decode_base64(encoded).as_deref(), Some(expected));
        }

        for encoded in [b"Z".as_slice(), b"Zh==", b"Zw=0", b"+_8=", b"/w==="] {
            assert_eq!(decode_base64(encoded), None, "{encoded:?}");
        }
    }
}
