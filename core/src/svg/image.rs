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

const STANDARD: u8 = 0x40;
const URL_SAFE: u8 = 0x80;
const INVALID: u8 = 0xff;
const BASE64: [u8; 256] = {
    let mut table = [INVALID; 256];
    let alphabet = *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut index = 0;
    while index < alphabet.len() {
        table[alphabet[index] as usize] = index as u8 | if index >= 62 { STANDARD } else { 0 };
        index += 1;
    }
    table[b'-' as usize] = URL_SAFE | 62;
    table[b'_' as usize] = URL_SAFE | 63;
    table
};

fn decode_quartet([a, b, c, d]: [u8; 4]) -> [u8; 3] {
    [
        a << 2 | (b & 63) >> 4,
        b << 4 | (c & 63) >> 2,
        c << 6 | (d & 63),
    ]
}

fn decode_base64(mut payload: &[u8]) -> Option<Vec<u8>> {
    // Whitespace and padding need no output space. Bound the initial
    // reservation so a long run of these does not allocate proportionally.
    let mut decoded = Vec::with_capacity(payload.len().min(16 * 1024) / 4 * 3);
    let mut alphabet = 0;
    while let Some((group, tail)) = payload.split_first_chunk::<4>() {
        let digits = group.map(|byte| BASE64[usize::from(byte)]);
        let flags = digits[0] | digits[1] | digits[2] | digits[3];
        if flags == INVALID {
            break;
        }
        alphabet |= flags;
        decoded.extend_from_slice(&decode_quartet(digits));
        payload = tail;
    }

    let mut digits = [0; 4];
    let mut used = 0;
    let mut padding = 0;
    for &byte in payload {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            continue;
        }
        let digit = BASE64[usize::from(byte)];
        if digit == INVALID || padding != 0 {
            return None;
        }
        alphabet |= digit;
        digits[used] = digit;
        used += 1;
        if used == digits.len() {
            decoded.extend_from_slice(&decode_quartet(digits));
            used = 0;
        }
    }

    let pad_limit = match used {
        0 => 0,
        2 if digits[1] & 15 == 0 => {
            decoded.push(decode_quartet(digits)[0]);
            2
        }
        3 if digits[2] & 3 == 0 => {
            decoded.extend_from_slice(&decode_quartet(digits)[..2]);
            1
        }
        _ => return None,
    };
    // The URL-safe fallback historically strips all trailing padding.
    if alphabet & STANDARD != 0 && (alphabet & URL_SAFE != 0 || padding > pad_limit) {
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
            (b"QUJDREVG", b"ABCDEF"),
            (b"QU JD RE VG", b"ABCDEF"),
            (b"QUJD /w = =", b"ABC\xff"),
            (b"QUJD -_8=\n", b"ABC\xfb\xff"),
        ] {
            assert_eq!(decode_base64(encoded).as_deref(), Some(expected));
        }

        for encoded in [
            b"Z".as_slice(),
            b"Zh==",
            b"Zw=0",
            b"+_8=",
            b"/w===",
            b"+/_-",
            b"QUJD=/w==",
            b"QUJD \xff",
        ] {
            assert_eq!(decode_base64(encoded), None, "{encoded:?}");
        }
    }
}
