//! First-frame GIF decoding. Animation after the first image is ignored.

use super::parser::{take, RasterHeaderError};
use RasterHeaderError::{Invalid, Truncated};

/// Reads the first frame's declared width and height without decoding pixels.
#[doc(hidden)]
pub fn gif_first_frame_dimensions(data: &[u8]) -> Result<(u32, u32), RasterHeaderError> {
    let frame = Frame::read(data)?;
    Ok((u32::from(frame.width), u32::from(frame.height)))
}

pub(super) fn canvas(data: &[u8]) -> Result<(u32, u32), RasterHeaderError> {
    let (signature, screen) = data.split_first_chunk::<6>().ok_or(Truncated)?;
    if !matches!(signature, b"GIF87a" | b"GIF89a") {
        return Err(Invalid("invalid GIF signature"));
    }
    let &[w0, w1, h0, h1, ..] = screen.first_chunk::<7>().ok_or(Truncated)?;
    Ok((
        u16::from_le_bytes([w0, w1]).into(),
        u16::from_le_bytes([h0, h1]).into(),
    ))
}

struct Frame<'a> {
    width: u16,
    height: u16,
    left: u16,
    top: u16,
    interlaced: bool,
    colors: &'a [[u8; 3]],
    background: Option<[u8; 3]>,
    transparent: Option<u8>,
    code_size: u8,
    blocks: &'a [u8],
}

impl<'a> Frame<'a> {
    fn read(data: &'a [u8]) -> Result<Self, RasterHeaderError> {
        canvas(data)?;
        let mut blocks = &data[13..];
        let global = palette(&mut blocks, data[10])?;
        let mut transparent = None;
        loop {
            match take(&mut blocks, 1)?[0] {
                0x2C => break,
                0x3B => return Err(Invalid("no image frame")),
                0x21 => match take(&mut blocks, 1)?[0] {
                    0xF9 => {
                        let &[length, flags, _, _, index, terminator] =
                            take(&mut blocks, 6)?.first_chunk::<6>().ok_or(Truncated)?;
                        if length != 4 || terminator != 0 {
                            return Err(Invalid("control extension has wrong length"));
                        }
                        transparent = (flags & 1 != 0).then_some(index);
                    }
                    0x01 => {
                        skip_blocks(&mut blocks)?;
                        transparent = None;
                    }
                    0xFE | 0xFF => skip_blocks(&mut blocks)?,
                    _ => return Err(Invalid("unknown extension block encountered")),
                },
                _ => return Err(Invalid("unknown block type encountered")),
            }
        }
        let &[x0, x1, y0, y1, w0, w1, h0, h1, flags] =
            take(&mut blocks, 9)?.first_chunk::<9>().ok_or(Truncated)?;
        let local = palette(&mut blocks, flags)?;
        let code_size = take(&mut blocks, 1)?[0];
        if blocks.is_empty() {
            return Err(Truncated);
        }
        // Keep accepting nonstandard code sizes supported by the old reader.
        if !(1..=11).contains(&code_size) {
            return Err(Invalid("invalid minimal code size"));
        }
        let colors = if local.is_empty() { global } else { local };
        if colors.is_empty() {
            return Err(Invalid("no color table available for current frame"));
        }
        Ok(Self {
            width: u16::from_le_bytes([w0, w1]),
            height: u16::from_le_bytes([h0, h1]),
            left: u16::from_le_bytes([x0, x1]),
            top: u16::from_le_bytes([y0, y1]),
            interlaced: flags & 0x40 != 0,
            colors,
            background: global.get(usize::from(data[11])).copied(),
            transparent,
            code_size,
            blocks,
        })
    }
}

fn palette<'a>(data: &mut &'a [u8], flags: u8) -> Result<&'a [[u8; 3]], RasterHeaderError> {
    let colors = if flags & 0x80 == 0 {
        0
    } else {
        2 << (flags & 7)
    };
    Ok(take(data, 3 * colors)?.as_chunks::<3>().0)
}

fn skip_blocks(blocks: &mut &[u8]) -> Result<(), RasterHeaderError> {
    loop {
        let size = usize::from(take(blocks, 1)?[0]);
        if size == 0 {
            return Ok(());
        }
        take(blocks, size)?;
    }
}

pub(super) fn decode(data: &[u8]) -> Result<Vec<u8>, RasterHeaderError> {
    let (width, height) = canvas(data)?;
    let (width, height) = (width as usize, height as usize);
    let frame = Frame::read(data)?;
    let (frame_width, frame_height) = (usize::from(frame.width), usize::from(frame.height));
    let (left, top) = (usize::from(frame.left), usize::from(frame.top));
    if frame_width == 0
        || frame_height == 0
        || left + frame_width > width
        || top + frame_height > height
    {
        return Err(Invalid("the GIF frame does not fit its canvas"));
    }
    let len = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(Invalid("GIF image is too large"))?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(len)
        .map_err(|_| Invalid("GIF image is too large"))?;
    rgba.resize(len, 0);
    let background = frame.background.filter(|_| {
        frame.transparent.is_none() && (frame_width != width || frame_height != height)
    });
    if let Some([r, g, b]) = background {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            *pixel = [r, g, b, 255];
        }
    }

    let passes: &[(usize, usize)] = if frame.interlaced {
        &[(0, 8), (4, 8), (2, 4), (1, 2)]
    } else {
        &[(0, 1)]
    };
    let mut pixels = passes
        .iter()
        .flat_map(|&(row, step)| (row..frame_height).step_by(step))
        .flat_map(|row| (0..frame_width).map(move |x| (top + row) * width + left + x));
    let rgba_pixels = rgba.as_chunks_mut::<4>().0;
    decode_lzw(frame.blocks, frame.code_size, |index| {
        let pixel = pixels.next().ok_or(Invalid("too many GIF pixels"))?;
        let [r, g, b] = *frame
            .colors
            .get(usize::from(index))
            .ok_or(Invalid("GIF palette index is out of range"))?;
        let alpha = if frame.transparent == Some(index) {
            0
        } else {
            255
        };
        rgba_pixels[pixel] = [r, g, b, alpha];
        Ok(())
    })?;
    if pixels.next().is_some() {
        return Err(Invalid("not enough GIF pixels"));
    }
    Ok(rgba)
}

const MAX_CODES: u16 = 4096;

#[derive(Clone, Copy)]
struct Entry {
    prefix: u16,
    suffix: u8,
}

fn decode_lzw(
    data: &[u8],
    minimum: u8,
    mut emit: impl FnMut(u8) -> Result<(), RasterHeaderError>,
) -> Result<(), RasterHeaderError> {
    let clear = 1 << minimum;
    let end = clear + 1;
    let first_entry = end + 1;
    let mut next = first_entry;
    let mut width = minimum + 1;
    let mut previous = None;
    let mut entries = [Entry {
        prefix: 0,
        suffix: 0,
    }; MAX_CODES as usize];
    let mut stack = [0; MAX_CODES as usize];
    let mut codes = Codes {
        blocks: data,
        block: &[],
        word: 0,
        bits: 0,
    };
    while let Some(code) = codes.read(width)? {
        if code == clear {
            next = first_entry;
            width = minimum + 1;
            previous = None;
            continue;
        }
        if code == end {
            return skip_blocks(&mut codes.blocks);
        }
        let current = if code == next && next < MAX_CODES {
            previous.ok_or(Invalid("invalid GIF LZW code"))?
        } else if code < next {
            code
        } else {
            return Err(Invalid("invalid GIF LZW code"));
        };

        // A dictionary entry always points to an earlier code, so expanding
        // a single code uses at most MAX_CODES bytes of temporary storage.
        let mut current = current;
        let mut used = 0;
        while current >= first_entry {
            let entry = entries[usize::from(current)];
            stack[used] = entry.suffix;
            used += 1;
            current = entry.prefix;
        }
        let first = u8::try_from(current).map_err(|_| Invalid("invalid GIF palette index"))?;
        emit(first)?;
        for &byte in stack[..used].iter().rev() {
            emit(byte)?;
        }
        // The next dictionary slot can refer to the current phrase with
        // its first byte repeated at the end.
        if code == next {
            emit(first)?;
        }
        if let Some(prefix) = previous.filter(|_| next < MAX_CODES) {
            entries[usize::from(next)] = Entry {
                prefix,
                suffix: first,
            };
            next += 1;
            if next >= 1 << width && width < 12 {
                width += 1;
            }
        }
        previous = Some(code);
    }
    // A data-block terminator serves as the end for files with no LZW end
    // code. The caller still requires the exact number of pixels.
    Ok(())
}

struct Codes<'a> {
    blocks: &'a [u8],
    block: &'a [u8],
    word: u32,
    bits: u8,
}

impl Codes<'_> {
    fn read(&mut self, width: u8) -> Result<Option<u16>, RasterHeaderError> {
        while self.bits < width {
            if self.block.is_empty() {
                let size = usize::from(take(&mut self.blocks, 1)?[0]);
                if size == 0 {
                    return Ok(None);
                }
                self.block = take(&mut self.blocks, size)?;
            }
            self.word |= u32::from(take(&mut self.block, 1)?[0]) << self.bits;
            self.bits += 8;
        }
        let code = (self.word & ((1 << width) - 1)) as u16;
        self.word >>= width;
        self.bits -= width;
        Ok(Some(code))
    }
}
