//! RFC 1952 framing for SVG glyphs, with one raw DEFLATE stream per member.

use rentnerpdf_pdf::deflate::{InflateError, inflate_raw};

use super::charge;
use crate::cancel::CancelToken;
use crate::error::{Error, ErrorCode};

pub(super) const MAGIC: [u8; 2] = [0x1f, 0x8b];

const HEADER_CRC: u8 = 1 << 1;
const EXTRA: u8 = 1 << 2;
const NAME: u8 = 1 << 3;
const COMMENT: u8 = 1 << 4;
const RESERVED: u8 = 0xe0;
const CHECK_INTERVAL: usize = 8192;
// Keep the previous decoder's limit on each variable-length text field.
const MAX_TEXT_FIELD_BYTES: usize = u16::MAX as usize;

pub(super) fn decode(
    mut input: &[u8],
    bytes: &mut usize,
    cancel: &CancelToken,
) -> Result<Vec<u8>, Error> {
    let mut decoded = Vec::new();
    loop {
        cancel.check()?;
        let body = header(input, cancel)?;
        cancel.check()?;
        let member_start = decoded.len();
        let mut crc = !0;
        let trailer = inflate_raw(body, |chunk| {
            cancel.check()?;
            charge(bytes, chunk.len())?;
            crc = update_crc32(crc, chunk);
            decoded.extend_from_slice(chunk);
            Ok(())
        })
        .map_err(|error| match error {
            InflateError::Invalid => invalid(),
            InflateError::Output(error) => error,
        })?;
        cancel.check()?;

        let (expected_crc, trailer) = trailer.split_first_chunk::<4>().ok_or_else(invalid)?;
        let (expected_size, rest) = trailer.split_first_chunk::<4>().ok_or_else(invalid)?;
        // ISIZE stores the member's decoded length modulo 2^32.
        let size = (decoded.len() - member_start) as u32;
        if !crc != u32::from_le_bytes(*expected_crc) || size != u32::from_le_bytes(*expected_size) {
            return Err(invalid());
        }
        if rest.is_empty() {
            return Ok(decoded);
        }
        input = rest;
    }
}

fn header<'a>(input: &'a [u8], cancel: &CancelToken) -> Result<&'a [u8], Error> {
    let (fixed, mut rest) = input.split_first_chunk::<10>().ok_or_else(invalid)?;
    let [id1, id2, 8, flags, ..] = *fixed else {
        return Err(invalid());
    };
    if [id1, id2] != MAGIC || flags & RESERVED != 0 {
        return Err(invalid());
    }
    if flags & EXTRA != 0 {
        let (length, tail) = rest.split_first_chunk::<2>().ok_or_else(invalid)?;
        let length = usize::from(u16::from_le_bytes(*length));
        (_, rest) = tail.split_at_checked(length).ok_or_else(invalid)?;
    }
    for field in [NAME, COMMENT] {
        if flags & field != 0 {
            rest = skip_text(rest, cancel)?;
        }
    }
    if flags & HEADER_CRC != 0 {
        let header_bytes = &input[..input.len() - rest.len()];
        let (expected, body) = rest.split_first_chunk::<2>().ok_or_else(invalid)?;
        let mut crc = !0;
        for chunk in header_bytes.chunks(CHECK_INTERVAL) {
            cancel.check()?;
            crc = update_crc32(crc, chunk);
        }
        // FHCRC stores the low 16 bits of the header's CRC32.
        if (!crc) as u16 != u16::from_le_bytes(*expected) {
            return Err(invalid());
        }
        rest = body;
    }
    Ok(rest)
}

fn skip_text<'a>(input: &'a [u8], cancel: &CancelToken) -> Result<&'a [u8], Error> {
    let field = &input[..input.len().min(MAX_TEXT_FIELD_BYTES + 1)];
    let mut consumed = 0;
    for chunk in field.chunks(CHECK_INTERVAL) {
        cancel.check()?;
        if let Some(end) = chunk.iter().position(|&byte| byte == 0) {
            return Ok(&input[consumed + end + 1..]);
        }
        consumed += chunk.len();
    }
    Err(invalid())
}

fn invalid() -> Error {
    Error::new(
        ErrorCode::UnsupportedImage,
        "the OpenType SVG glyph has invalid gzip data",
    )
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut byte = 0;
    while byte < table.len() {
        let mut crc = byte as u32;
        let mut bits = 0;
        while bits < 8 {
            // Reflected polynomial used by gzip.
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xedb8_8320
            };
            bits += 1;
        }
        table[byte] = crc;
        byte += 1;
    }
    table
};

fn update_crc32(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        let index = usize::from(crc as u8 ^ byte);
        crc = (crc >> 8) ^ CRC32_TABLE[index];
    }
    crc
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    reason = "test fixtures use a single stored block"
)]
pub(super) fn stored_fixture(data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(data.len()).expect("stored block length");
    let mut encoded = vec![MAGIC[0], MAGIC[1], 8, 0, 0, 0, 0, 0, 0, 255, 1];
    encoded.extend_from_slice(&length.to_le_bytes());
    encoded.extend_from_slice(&(!length).to_le_bytes());
    encoded.extend_from_slice(data);
    encoded.extend_from_slice(&(!update_crc32(!0, data)).to_le_bytes());
    encoded.extend_from_slice(&u32::from(length).to_le_bytes());
    encoded
}
