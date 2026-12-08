//! RIFF/WebP container and first-frame decoding (RFC 9649 §2).

mod vp8;
mod vp8l;

use std::fmt;

pub(super) enum Error {
    Truncated,
    Invalid(&'static str),
    TooLarge,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => formatter.write_str("the WebP data ends prematurely"),
            Self::Invalid(reason) => formatter.write_str(reason),
            Self::TooLarge => formatter.write_str("the WebP image is too large"),
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

pub(super) struct WebP<'a> {
    width: usize,
    height: usize,
    pub(super) alpha: bool,
    pub(super) icc: Option<&'a [u8]>,
    frame: Frame<'a>,
    animation: Option<Placement>,
}

struct Frame<'a> {
    width: usize,
    height: usize,
    data: &'a [u8],
    lossless: bool,
    alpha: Option<&'a [u8]>,
}

struct Placement {
    left: usize,
    top: usize,
    blend: bool,
}

impl<'a> WebP<'a> {
    pub(super) fn read(input: &'a [u8]) -> Result<Self> {
        let (header, bytes) = input.split_first_chunk::<12>().ok_or(Error::Truncated)?;
        if &header[..4] != b"RIFF" || &header[8..] != b"WEBP" {
            return Err(Error::Invalid("invalid RIFF/WebP header"));
        }
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let size = length
            .checked_sub(4)
            .ok_or(Error::Invalid("invalid WebP size"))? as usize;
        let mut chunks = bytes.get(..size).ok_or(Error::Truncated)?;
        let (kind, data) = take_chunk(&mut chunks)?;
        match kind {
            b"VP8 " | b"VP8L" => {
                let (frame, alpha) = Frame::read(kind, data, None)?;
                Ok(Self {
                    width: frame.width,
                    height: frame.height,
                    frame,
                    alpha,
                    icc: None,
                    animation: None,
                })
            }
            b"VP8X" => Self::extended(data, chunks),
            _ => Err(Error::Invalid("invalid first WebP chunk")),
        }
    }

    fn extended(data: &[u8], mut chunks: &'a [u8]) -> Result<Self> {
        let [flags, _, _, _, wx, wy, wz, hx, hy, hz] =
            *data.first_chunk::<10>().ok_or(Error::Truncated)?;
        if data.len() != 10 {
            return Err(Error::Invalid("invalid VP8X size"));
        }
        let width = 1 + le24(wx, wy, wz);
        let height = 1 + le24(hx, hy, hz);
        let animated = flags & 2 != 0;
        let alpha = flags & 16 != 0;
        let mut icc = None;
        let mut alpha_data = None;
        let mut frame = None;
        let mut animation = None;
        let mut timing = false;
        while !chunks.is_empty() {
            let (kind, data) = take_chunk(&mut chunks)?;
            match kind {
                b"ICCP" if icc.is_none() => icc = Some(data),
                b"ANIM" if animated => {
                    if data.len() < 6 {
                        return Err(Error::Truncated);
                    }
                    timing = true;
                }
                b"ANMF" if animated && frame.is_none() => {
                    let (first, placement) = Frame::animation(data, width, height)?;
                    frame = Some(first);
                    animation = Some(placement);
                }
                b"ALPH" if !animated && frame.is_none() && alpha_data.is_none() => {
                    alpha_data = Some(data)
                }
                b"VP8 " | b"VP8L" if !animated && frame.is_none() => {
                    let (image, _) = Frame::read(kind, data, alpha_data.take())?;
                    if image.width != width || image.height != height {
                        return Err(Error::Invalid(
                            "WebP image dimensions disagree with the canvas",
                        ));
                    }
                    if alpha && !image.lossless && image.alpha.is_none() {
                        return Err(Error::Invalid("WebP alpha chunk is missing"));
                    }
                    frame = Some(image);
                }
                _ => {}
            }
        }
        if animated && !timing {
            return Err(Error::Invalid("WebP animation header is missing"));
        }
        let frame = frame.ok_or(Error::Invalid("WebP image data is missing"))?;
        Ok(Self {
            width,
            height,
            alpha,
            icc,
            frame,
            animation,
        })
    }

    pub(super) fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub(super) fn decode(self) -> Result<Vec<u8>> {
        let Some(placement) = self.animation else {
            return self.frame.decode(self.alpha);
        };
        let mut pixels = self.frame.decode(true)?;
        // The first frame is placed on an initially transparent canvas.
        if placement.blend {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                if pixel[3] == 0 {
                    pixel[..3].fill(0);
                }
            }
        }
        if self.width == self.frame.width && self.height == self.frame.height {
            return Ok(if self.alpha { pixels } else { rgb(pixels) });
        }

        let channels = if self.alpha { 4 } else { 3 };
        let count = byte_count(self.width, self.height, channels)?;
        let mut canvas = reserved(count)?;
        canvas.resize(count, 0);
        let pixels = if self.alpha { pixels } else { rgb(pixels) };
        let stride = self.width * channels;
        let start = placement.top * stride + placement.left * channels;
        for (row, source) in pixels.chunks_exact(self.frame.width * channels).enumerate() {
            let position = start + row * stride;
            canvas[position..position + source.len()].copy_from_slice(source);
        }
        Ok(canvas)
    }
}

impl<'a> Frame<'a> {
    fn read(kind: &[u8; 4], data: &'a [u8], alpha: Option<&'a [u8]>) -> Result<(Self, bool)> {
        let lossless = kind == b"VP8L";
        let (width, height, alpha_hint) = if lossless {
            vp8l::header(data)?
        } else {
            let (width, height) = vp8::header(data)?;
            (width, height, false)
        };
        let alpha = alpha.filter(|_| !lossless);
        Ok((
            Self {
                width,
                height,
                data,
                lossless,
                alpha,
            },
            alpha_hint || alpha.is_some(),
        ))
    }

    fn animation(
        data: &'a [u8],
        canvas_width: usize,
        canvas_height: usize,
    ) -> Result<(Self, Placement)> {
        let (header, mut chunks) = data.split_first_chunk::<16>().ok_or(Error::Truncated)?;
        let left = 2 * le24(header[0], header[1], header[2]);
        let top = 2 * le24(header[3], header[4], header[5]);
        let width = 1 + le24(header[6], header[7], header[8]);
        let height = 1 + le24(header[9], header[10], header[11]);
        if left + width > canvas_width || top + height > canvas_height {
            return Err(Error::Invalid("WebP frame is outside its canvas"));
        }
        let placement = Placement {
            left,
            top,
            blend: header[15] & 2 == 0,
        };
        let mut alpha = None;
        while !chunks.is_empty() {
            let (kind, data) = take_chunk(&mut chunks)?;
            match kind {
                b"ALPH" if alpha.is_none() => alpha = Some(data),
                b"VP8 " | b"VP8L" => {
                    let (frame, _) = Self::read(kind, data, alpha)?;
                    if frame.width != width || frame.height != height {
                        return Err(Error::Invalid("WebP animation frame dimensions disagree"));
                    }
                    return Ok((frame, placement));
                }
                _ => {}
            }
        }
        Err(Error::Invalid("WebP animation frame is missing its image"))
    }

    fn decode(&self, rgba: bool) -> Result<Vec<u8>> {
        if self.lossless {
            let rgba_pixels =
                vp8l::decode(&self.data[5..], self.width, self.height)?.into_flattened();
            return Ok(if rgba { rgba_pixels } else { rgb(rgba_pixels) });
        }
        let alpha = if rgba {
            self.alpha
                .map(|data| alpha_plane(data, self.width, self.height))
                .transpose()?
        } else {
            None
        };
        vp8::decode(self.data, self.width, self.height, rgba, alpha.as_deref())
    }
}

fn take_chunk<'a>(input: &mut &'a [u8]) -> Result<(&'a [u8; 4], &'a [u8])> {
    let (kind, rest) = input.split_first_chunk::<4>().ok_or(Error::Truncated)?;
    let (length, rest) = rest.split_first_chunk::<4>().ok_or(Error::Truncated)?;
    let length = u32::from_le_bytes(*length) as usize;
    let (data, tail) = rest.split_at_checked(length).ok_or(Error::Truncated)?;
    *input = tail.get(length % 2..).ok_or(Error::Truncated)?;
    Ok((kind, data))
}

fn le24(a: u8, b: u8, c: u8) -> usize {
    u32::from_le_bytes([a, b, c, 0]) as usize
}

fn pixel_count(width: usize, height: usize) -> Result<usize> {
    width.checked_mul(height).ok_or(Error::TooLarge)
}

fn byte_count(width: usize, height: usize, channels: usize) -> Result<usize> {
    pixel_count(width, height)?
        .checked_mul(channels)
        .ok_or(Error::TooLarge)
}

fn reserved<T>(len: usize) -> Result<Vec<T>> {
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(len).map_err(|_| Error::TooLarge)?;
    Ok(buffer)
}

fn rgb(mut pixels: Vec<u8>) -> Vec<u8> {
    let count = pixels.len() / 4;
    for position in 0..count {
        pixels.copy_within(4 * position..4 * position + 3, 3 * position);
    }
    pixels.truncate(count * 3);
    pixels
}

fn alpha_plane(chunk: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let (&flags, data) = chunk.split_first().ok_or(Error::Truncated)?;
    let count = pixel_count(width, height)?;
    let mut pixels = match flags & 3 {
        0 => {
            let raw = data.get(..count).ok_or(Error::Truncated)?;
            let mut plane = reserved(count)?;
            plane.extend_from_slice(raw);
            plane
        }
        1 => {
            let decoded = vp8l::decode(data, width, height)?;
            let mut plane = reserved(count)?;
            plane.extend(decoded.into_iter().map(|pixel| pixel[1]));
            plane
        }
        _ => return Err(Error::Invalid("unknown WebP alpha compression mode")),
    };

    let filter = (flags >> 2) & 3;
    if filter != 0 {
        for y in 0..height {
            for x in 0..width {
                let index = y * width + x;
                let predictor = match (x, y, filter) {
                    (0, 0, _) => 0,
                    (0, _, _) => pixels[index - width],
                    (_, 0, _) | (_, _, 1) => pixels[index - 1],
                    (_, _, 2) => pixels[index - width],
                    _ => (i16::from(pixels[index - 1]) + i16::from(pixels[index - width])
                        - i16::from(pixels[index - width - 1]))
                    .clamp(0, 255) as u8,
                };
                pixels[index] = pixels[index].wrapping_add(predictor);
            }
        }
    }
    Ok(pixels)
}
