//! Finds the two dictionaries of a font file and decrypts the private one.

use super::parser::{Parser, Token, is_whitespace};

/// The base dictionary and the decrypted private dictionary of a font.
pub(super) struct RawDicts<'a> {
    pub(super) base: &'a [u8],
    pub(super) private: Vec<u8>,
}

const PFB_TEXT_SEGMENT: u16 = 0x8001;
const PFB_BINARY_SEGMENT: u16 = 0x8002;
/// The key of the eexec encryption.
const EEXEC_SEED: u32 = 55665;

impl<'a> RawDicts<'a> {
    pub(super) fn new(data: &'a [u8]) -> Option<Self> {
        if let Some((PFB_TEXT_SEGMENT, base_size)) = pfb_segment_header(data, 0) {
            let data = data.get(6..)?;
            verify_header(data)?;
            let (base, encrypted) = data.split_at_checked(base_size as usize)?;
            // The private dictionary is in the binary segments that follow;
            // the first four decrypted bytes are random.
            let private = decrypt(
                pfb_binary_segments(encrypted).flat_map(|segment| segment.iter().copied()),
                EEXEC_SEED,
            )
            .skip(4)
            .collect();
            Some(Self { base, private })
        } else {
            verify_header(data)?;
            let start = find_eexec_data(data)?;
            let (base, encrypted) = data.split_at_checked(start)?;
            let is_hex = encrypted
                .get(..4)
                .is_some_and(|bytes| bytes.iter().all(u8::is_ascii_hexdigit));
            let private = if is_hex {
                decrypt(decode_hex(encrypted.iter().copied()), EEXEC_SEED)
                    .skip(4)
                    .collect()
            } else {
                decrypt(encrypted.iter().copied(), EEXEC_SEED)
                    .skip(4)
                    .collect()
            };
            Some(Self { base, private })
        }
    }
}

fn verify_header(data: &[u8]) -> Option<()> {
    (data.starts_with(b"%!PS-AdobeFont") || data.starts_with(b"%!FontType")).then_some(())
}

/// The tag and size of the PFB segment at `start`.
fn pfb_segment_header(data: &[u8], start: usize) -> Option<(u16, u32)> {
    let header = data.get(start..start.checked_add(6)?)?;
    let tag = u16::from_be_bytes([*header.first()?, *header.get(1)?]);
    if matches!(tag, PFB_BINARY_SEGMENT | PFB_TEXT_SEGMENT) {
        let size = u32::from_le_bytes(header.get(2..6)?.try_into().ok()?);
        Some((tag, size))
    } else {
        None
    }
}

/// The consecutive binary segments at the start of `data`.
fn pfb_binary_segments(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut pos = 0usize;
    std::iter::from_fn(move || {
        let (tag, len) = pfb_segment_header(data, pos)?;
        if tag != PFB_BINARY_SEGMENT {
            return None;
        }
        let start = pos + 6;
        let end = start.checked_add(len as usize)?;
        let segment = data.get(start..end)?;
        pos = end;
        Some(segment)
    })
}

/// The position of the encrypted data after the `eexec` token, after the
/// whitespace that FreeType skips.
fn find_eexec_data(data: &[u8]) -> Option<usize> {
    // Tokens, so that "eexec" in a comment or string does not count.
    let mut parser = Parser::new(data);
    while let Some(token) = parser.next() {
        if token != Token::Raw(b"eexec") {
            continue;
        }
        let mut start = parser.pos;
        let mut linefeed_pos = None;
        while let Some(&byte) = data.get(start) {
            match byte {
                b' ' | b'\t' => {}
                b'\n' => linefeed_pos = Some(start),
                b'\r' => {
                    // Stop at a \r after a \n, or one that no \n follows.
                    let linefeed = *linefeed_pos.get_or_insert_with(|| {
                        data.get(start..)
                            .and_then(|rest| rest.iter().position(|&b| b == b'\n'))
                            .map_or(0, |pos| pos + start)
                    });
                    if linefeed < start {
                        break;
                    }
                }
                _ => break,
            }
            start += 1;
        }
        // The encrypted data must not be empty.
        if start == data.len() {
            return None;
        }
        return Some(start);
    }
    None
}

/// Decodes hexadecimal data, skipping whitespace, as FreeType's
/// `PS_Conv_ASCIIHexDecode`.
fn decode_hex(mut bytes: impl Iterator<Item = u8>) -> impl Iterator<Item = u8> {
    let mut pad = 0x1_u32;
    std::iter::from_fn(move || {
        for c in bytes.by_ref() {
            if is_whitespace(c) {
                continue;
            }
            // Digits of radix 36, as FreeType converts them; only the hex
            // digits pass.
            let digit = match c {
                b'0'..=b'9' => u32::from(c - b'0'),
                b'a'..=b'z' => u32::from(c - b'a') + 10,
                b'A'..=b'Z' => u32::from(c - b'A') + 10,
                _ => break,
            };
            if digit >= 16 {
                break;
            }
            pad = (pad << 4) | digit;
            if pad & 0x100 != 0 {
                let byte = pad as u8;
                pad = 0x1;
                return Some(byte);
            }
        }
        if pad != 0x1 {
            let byte = (pad << 4) as u8;
            pad = 0x1;
            return Some(byte);
        }
        None
    })
}

/// Decrypts eexec or charstring data.
pub(super) fn decrypt(bytes: impl Iterator<Item = u8>, mut seed: u32) -> impl Iterator<Item = u8> {
    bytes.map(move |byte| {
        let byte = u32::from(byte);
        let plain = byte ^ (seed >> 8);
        seed = byte
            .wrapping_add(seed)
            .wrapping_mul(52845)
            .wrapping_add(22719)
            & 0xFFFF;
        plain as u8
    })
}
