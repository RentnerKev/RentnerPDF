//! The format and the stated size of a raster image, read from its first
//! bytes before anything is decoded, so the pixel limit (D-14) applies
//! first. The readers take what the file header states and check it only
//! as far as they read it; the decoders check the rest.
//!
//! - PNG: the `IHDR` chunk, which must come first.
//! - JPEG: the first frame header (any SOF marker), after the segments
//!   before it, skipping fill bytes (`FF FF …`) between markers.
//! - GIF: the logical screen descriptor and the first frame header.
//! - WebP: the first chunk, `VP8 ` (lossy, the 14-bit size without the
//!   scale bits), `VP8L` (lossless) or `VP8X` (extended, the canvas). An
//!   extended WebP also has frame and payload headers checked separately.
//!
//! Every read is bounds-checked and nothing is allocated. The JPEG and GIF
//! walks move forward to the first frame header, with work linear in the input.

use std::fmt;

#[cfg(test)]
mod tests;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = &[0xFF, 0xD8, 0xFF];

/// Raster formats the engine reads, recognized by their signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}

/// The size an image header states, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl ImageSize {
    pub(super) fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// Why a header cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeaderError {
    /// The data ends inside the header.
    Truncated,
    /// The header contradicts its format.
    Corrupt(&'static str),
}

impl fmt::Display for HeaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("the file ends inside its header"),
            Self::Corrupt(reason) => f.write_str(reason),
        }
    }
}

impl Format {
    pub(crate) fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(PNG_SIGNATURE) {
            Some(Self::Png)
        } else if bytes.starts_with(JPEG_SIGNATURE) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
            Some(Self::Webp)
        } else {
            None
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Gif => "GIF",
            Self::Webp => "WebP",
        }
    }

    /// The size the header of `bytes`, a file of this format, states.
    ///
    /// # Errors
    ///
    /// [`HeaderError::Truncated`] when the header is incomplete,
    /// [`HeaderError::Corrupt`] when it contradicts the format.
    pub(crate) fn size(self, bytes: &[u8]) -> Result<ImageSize, HeaderError> {
        match self {
            Self::Png => png_size(bytes),
            Self::Jpeg => jpeg_size(bytes),
            Self::Gif => gif_size(bytes),
            Self::Webp => webp_size(bytes),
        }
    }
}

/// The size of a PNG from its `IHDR` chunk: 13 bytes after the signature
/// and the chunk's length and type.
fn png_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    if bytes.get(12..16).is_some_and(|kind| kind != b"IHDR") {
        return Err(HeaderError::Corrupt("the first chunk is not IHDR"));
    }
    if be_u32(bytes, 8)? != 13 {
        return Err(HeaderError::Corrupt("the IHDR chunk is not 13 bytes long"));
    }
    // The chunk's data must be complete: width, height and five one-byte fields.
    bytes.get(16..29).ok_or(HeaderError::Truncated)?;
    Ok(ImageSize {
        width: be_u32(bytes, 16)?,
        height: be_u32(bytes, 20)?,
    })
}

/// Recognizes the chunks whose decoding work fits the batch's pixel budget.
/// The real decoder still validates the chunks and their CRCs.
pub(super) fn has_bounded_png_metadata(bytes: &[u8]) -> bool {
    // The validated IHDR plus its CRC ends at byte 33.
    let Some(mut chunks) = bytes.get(33..) else {
        return false;
    };
    // Leave PNGs with long chunk lists on the serial path as well.
    for _ in 0..64 {
        let Some((length, rest)) = chunks.split_first_chunk::<4>() else {
            return false;
        };
        let Some((kind, data)) = rest.split_first_chunk::<4>() else {
            return false;
        };
        let Ok(length) = usize::try_from(u32::from_be_bytes(*length)) else {
            return false;
        };
        match kind {
            b"IEND" => return length == 0 && data.len() == 4,
            b"IDAT" => {}
            b"PLTE" if length <= 768 => {}
            b"bKGD" | b"cHRM" | b"gAMA" | b"pHYs" | b"sBIT" | b"sRGB" if length <= 32 => {}
            _ => return false,
        }
        let Some(tail) = data.get(length.saturating_add(4)..) else {
            return false;
        };
        chunks = tail;
    }
    false
}

/// The size of a JPEG from its first frame header (ITU T.81, B.2.2): after
/// the start-of-image marker, segments are skipped by their length until
/// a start-of-frame marker; markers may be preceded by fill bytes.
fn jpeg_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    let mut pos = 2;
    loop {
        if *bytes.get(pos).ok_or(HeaderError::Truncated)? != 0xFF {
            return Err(HeaderError::Corrupt(
                "a segment does not start with a marker",
            ));
        }
        while *bytes.get(pos).ok_or(HeaderError::Truncated)? == 0xFF {
            pos += 1;
        }
        let marker = bytes[pos];
        pos += 1;
        match marker {
            // Start of frame: baseline, extended, progressive and lossless,
            // Huffman or arithmetic coded. C4 (DHT), C8 (JPG) and CC (DAC)
            // share the range but are not frame headers.
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let length = usize::from(be_u16(bytes, pos)?);
                // Lf, P, Y, X, Nf and at least one component (3 bytes).
                if length < 11 {
                    return Err(HeaderError::Corrupt("the frame header is too short"));
                }
                bytes.get(pos..pos + length).ok_or(HeaderError::Truncated)?;
                return Ok(ImageSize {
                    width: u32::from(be_u16(bytes, pos + 5)?),
                    height: u32::from(be_u16(bytes, pos + 3)?),
                });
            }
            // Markers without a segment: TEM and the restart markers.
            0x01 | 0xD0..=0xD7 => {}
            0xD8 => return Err(HeaderError::Corrupt("a second start-of-image marker")),
            0xD9 | 0xDA => {
                return Err(HeaderError::Corrupt(
                    "the image data starts before a frame header",
                ));
            }
            0x00 => return Err(HeaderError::Corrupt("a stuffed byte outside image data")),
            _ => {
                let length = usize::from(be_u16(bytes, pos)?);
                if length < 2 {
                    return Err(HeaderError::Corrupt("a segment length below 2"));
                }
                pos += length;
            }
        }
    }
}

/// The size of a GIF from its logical screen descriptor (7 bytes after the
/// 6-byte signature).
fn gif_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    bytes.get(6..13).ok_or(HeaderError::Truncated)?;
    Ok(ImageSize {
        width: u32::from(le_u16(bytes, 6)?),
        height: u32::from(le_u16(bytes, 8)?),
    })
}

/// Reads the first GIF frame's dimensions, which can differ from the canvas.
/// The metadata reader skips color tables and extensions without allocating.
pub(super) fn gif_first_frame_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    let flags = *bytes.get(10).ok_or(HeaderError::Truncated)?;
    let global_table = gif_color_table_len(flags);
    let mut blocks = bytes
        .get(13 + global_table..)
        .ok_or(HeaderError::Truncated)?;
    let frame = loop {
        let (&kind, rest) = blocks.split_first().ok_or(HeaderError::Truncated)?;
        match kind {
            0x21 => blocks = skip_gif_extension(rest)?,
            0x2C => break rest,
            0x3B => return Err(HeaderError::Corrupt("no image frame")),
            _ => return Err(HeaderError::Corrupt("unknown block type encountered")),
        }
    };
    let (descriptor, image_data) = frame
        .split_first_chunk::<9>()
        .ok_or(HeaderError::Truncated)?;
    let local_table = gif_color_table_len(descriptor[8]);
    // Match the pixel reader's LZW size check. The first data sub-block
    // length must be present before the frame metadata is complete.
    let [code_size, _] = array(image_data, local_table)?;
    if !(1..=11).contains(&code_size) {
        return Err(HeaderError::Corrupt("invalid minimal code size"));
    }
    if global_table == 0 && local_table == 0 {
        return Err(HeaderError::Corrupt(
            "no color table available for current frame",
        ));
    }
    Ok(ImageSize {
        width: u32::from(le_u16(descriptor, 4)?),
        height: u32::from(le_u16(descriptor, 6)?),
    })
}

fn gif_color_table_len(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        3 * (1 << ((flags & 7) + 1))
    }
}

fn skip_gif_extension(bytes: &[u8]) -> Result<&[u8], HeaderError> {
    let (&label, mut blocks) = bytes.split_first().ok_or(HeaderError::Truncated)?;
    if !matches!(label, 0x01 | 0xF9 | 0xFE | 0xFF) {
        return Err(HeaderError::Corrupt("unknown extension block encountered"));
    }
    let mut last_len = 0;
    loop {
        let (&len, rest) = blocks.split_first().ok_or(HeaderError::Truncated)?;
        if len == 0 {
            if label == 0xF9 && last_len != 4 {
                return Err(HeaderError::Corrupt("control extension has wrong length"));
            }
            return Ok(rest);
        }
        blocks = rest.get(usize::from(len)..).ok_or(HeaderError::Truncated)?;
        last_len = len;
    }
}

/// The size of a WebP from its first chunk after the RIFF header.
fn webp_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    let chunk = bytes.get(12..16).ok_or(HeaderError::Truncated)?;
    match chunk {
        b"VP8 " => vp8_size(bytes.get(20..).ok_or(HeaderError::Truncated)?),
        b"VP8L" => vp8l_size(bytes.get(20..).ok_or(HeaderError::Truncated)?),
        // Extended: 4 bytes of flags, then the canvas width − 1 and
        // height − 1 in 24 bits each.
        b"VP8X" => Ok(ImageSize {
            width: le_u24(bytes, 24)? + 1,
            height: le_u24(bytes, 27)? + 1,
        }),
        _ => Err(HeaderError::Corrupt(
            "the first chunk is not VP8, VP8L or VP8X",
        )),
    }
}

/// The largest image area stated by the payload or first animation frame
/// of an extended WebP. The decoder may read a frame before comparing
/// its dimensions with the ones declared by the container.
pub(super) fn webp_frame_size(bytes: &[u8]) -> Option<ImageSize> {
    if bytes.get(12..16)? != b"VP8X" {
        return None;
    }
    let mut first_frame = true;
    webp_chunks(bytes.get(12..)?)
        .filter_map(|(tag, payload)| match tag {
            b"ANMF" if first_frame => {
                first_frame = false;
                webp_animation_frame_size(payload)
            }
            _ => webp_payload_size(tag, payload),
        })
        .max_by_key(|size| size.pixels())
}

fn webp_animation_frame_size(payload: &[u8]) -> Option<ImageSize> {
    let chunks = payload.get(16..)?;
    let declared = ImageSize {
        width: le_u24(payload, 6).ok()? + 1,
        height: le_u24(payload, 9).ok()? + 1,
    };
    std::iter::once(declared)
        .chain(webp_chunks(chunks).filter_map(|(tag, data)| webp_payload_size(tag, data)))
        .max_by_key(|size| size.pixels())
}

fn webp_payload_size(tag: &[u8; 4], bytes: &[u8]) -> Option<ImageSize> {
    match tag {
        b"VP8 " => vp8_size(bytes).ok(),
        b"VP8L" => vp8l_size(bytes).ok(),
        _ => None,
    }
}

fn webp_chunks(mut remaining: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (header, tail) = remaining.split_first_chunk::<8>()?;
        let (tag, _) = header.split_first_chunk::<4>()?;
        let length = usize::try_from(le_u32(header, 4).ok()?).ok()?;
        // The size fields may still be present when the chunk ends early.
        let (payload, tail) = tail.split_at_checked(length.min(tail.len()))?;
        remaining = tail.get((length % 2)..).unwrap_or_default();
        Some((tag, payload))
    })
}

/// Lossy (RFC 6386, 9.1): a key frame's tag, start code and 14-bit size,
/// with two scale bits above each dimension.
fn vp8_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    if bytes.get(3..6).ok_or(HeaderError::Truncated)? != [0x9D, 0x01, 0x2A] {
        return Err(HeaderError::Corrupt("the VP8 frame has no start code"));
    }
    Ok(ImageSize {
        width: u32::from(le_u16(bytes, 6)? & 0x3FFF),
        height: u32::from(le_u16(bytes, 8)? & 0x3FFF),
    })
}

/// Lossless: the signature byte, then width − 1 and height − 1 in 14 bits each.
fn vp8l_size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    if *bytes.first().ok_or(HeaderError::Truncated)? != 0x2F {
        return Err(HeaderError::Corrupt("the VP8L chunk has no signature"));
    }
    let bits = le_u32(bytes, 1)?;
    Ok(ImageSize {
        width: (bits & 0x3FFF) + 1,
        height: ((bits >> 14) & 0x3FFF) + 1,
    })
}

fn array<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], HeaderError> {
    offset
        .checked_add(N)
        .and_then(|end| bytes.get(offset..end))
        .and_then(|slice| slice.try_into().ok())
        .ok_or(HeaderError::Truncated)
}

fn be_u16(bytes: &[u8], offset: usize) -> Result<u16, HeaderError> {
    array(bytes, offset).map(u16::from_be_bytes)
}

fn le_u16(bytes: &[u8], offset: usize) -> Result<u16, HeaderError> {
    array(bytes, offset).map(u16::from_le_bytes)
}

fn le_u24(bytes: &[u8], offset: usize) -> Result<u32, HeaderError> {
    array(bytes, offset).map(|[a, b, c]| u32::from_le_bytes([a, b, c, 0]))
}

fn be_u32(bytes: &[u8], offset: usize) -> Result<u32, HeaderError> {
    array(bytes, offset).map(u32::from_be_bytes)
}

fn le_u32(bytes: &[u8], offset: usize) -> Result<u32, HeaderError> {
    array(bytes, offset).map(u32::from_le_bytes)
}
