//! PNG container parsing: the header, palette, transparency, colour profile and the
//! concatenated image data. The pixels are decoded by [`pixels`].

#[allow(missing_docs)]
pub mod pixels;

use super::ImageColorspace;
use super::parser::{RasterHeaderError, take};
use RasterHeaderError::{Invalid, Truncated};

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The upper bound on inflated metadata (the colour profile).
pub const MAX_PNG_WORKING_BYTES: usize = 64 * 1024 * 1024;

/// The colour model of a PNG image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// Grey samples.
    Luma,
    /// Red, green and blue samples.
    Rgb,
    /// Palette indices.
    Indexed,
    /// Grey samples and an alpha channel.
    LumaAlpha,
    /// Red, green and blue samples and an alpha channel.
    Rgba,
}

impl Color {
    /// The number of samples per pixel.
    pub fn samples(self) -> usize {
        match self {
            Self::Luma | Self::Indexed => 1,
            Self::LumaAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }

    /// The colour space of the image data (a palette is RGB).
    pub fn color_space(self) -> ImageColorspace {
        match self {
            Self::Luma | Self::LumaAlpha => ImageColorspace::Luma,
            Self::Rgb | Self::Indexed | Self::Rgba => ImageColorspace::Rgb,
        }
    }

    /// Whether the pixels carry an alpha channel.
    pub fn has_alpha(self) -> bool {
        matches!(self, Self::LumaAlpha | Self::Rgba)
    }
}

/// The `IHDR` chunk.
#[derive(Clone, Copy, Debug)]
pub struct Header {
    /// Width and height in pixels.
    pub size: (u32, u32),
    /// Bits per sample.
    pub depth: u8,
    /// The colour model.
    pub color: Color,
    /// Whether the rows are stored in Adam7 passes.
    pub interlaced: bool,
}

impl Header {
    /// Reads the 13 bytes of an `IHDR` chunk.
    pub fn read(data: &[u8]) -> Result<Self, RasterHeaderError> {
        let &[
            w0,
            w1,
            w2,
            w3,
            h0,
            h1,
            h2,
            h3,
            depth,
            color,
            compression,
            filter,
            interlace,
        ] = <&[u8; 13]>::try_from(data).map_err(|_| Invalid("invalid PNG header length"))?;
        let width = u32::from_be_bytes([w0, w1, w2, w3]);
        let height = u32::from_be_bytes([h0, h1, h2, h3]);
        let valid = 1..=0x7fff_ffff;
        if !valid.contains(&width) || !valid.contains(&height) {
            return Err(Invalid("invalid PNG dimensions"));
        }
        let color = match (color, depth) {
            (0, 1 | 2 | 4 | 8 | 16) => Color::Luma,
            (2, 8 | 16) => Color::Rgb,
            (3, 1 | 2 | 4 | 8) => Color::Indexed,
            (4, 8 | 16) => Color::LumaAlpha,
            (6, 8 | 16) => Color::Rgba,
            _ => return Err(Invalid("invalid PNG sample depth or color type")),
        };
        if compression != 0 || filter != 0 || interlace > 1 {
            return Err(Invalid(
                "unsupported PNG compression, filter or interlace method",
            ));
        }
        Ok(Self {
            size: (width, height),
            depth,
            color,
            interlaced: interlace == 1,
        })
    }

    /// Checks a `PLTE` chunk.
    pub fn palette(self, data: &[u8]) -> Result<Vec<u8>, RasterHeaderError> {
        let max_colors = match self.color {
            Color::Indexed => 1usize << self.depth,
            Color::Rgb | Color::Rgba => 256,
            _ => return Err(Invalid("PNG palette is not allowed for grayscale")),
        };
        if data.is_empty() || data.len() > max_colors * 3 || !data.len().is_multiple_of(3) {
            return Err(Invalid("invalid PNG palette length"));
        }
        Ok(data.to_vec())
    }

    /// Checks a `tRNS` chunk. The result is the palette alphas, or the colour key with one
    /// 16-bit sample (two bytes) per channel at 16 bits and one byte per channel below.
    pub fn transparency(
        self,
        data: &[u8],
        palette: Option<&[u8]>,
    ) -> Result<Vec<u8>, RasterHeaderError> {
        if self.color == Color::Indexed {
            let palette = palette.ok_or(Invalid("PNG transparency precedes its palette"))?;
            if data.is_empty() || data.len() > palette.len() / 3 {
                return Err(Invalid("invalid PNG palette transparency length"));
            }
            return Ok(data.to_vec());
        }
        if self.color.has_alpha() {
            return Err(Invalid(
                "PNG transparency is not allowed with an alpha channel",
            ));
        }
        let samples = data
            .get(..2 * self.color.samples())
            .ok_or(Invalid("invalid PNG transparency length"))?;
        if self.depth < 16 {
            // Keys below 16 bits are stored in the low byte.
            Ok(samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| pair[1])
                .collect())
        } else {
            Ok(samples.to_vec())
        }
    }
}

/// A parsed PNG file.
#[derive(Debug)]
pub struct Png {
    /// The header.
    pub header: Header,
    /// The palette, if any.
    pub palette: Option<Vec<u8>>,
    /// The transparency key or palette alphas, if any.
    pub transparency: Option<Vec<u8>>,
    /// The inflated embedded colour profile, if any.
    pub icc_profile: Option<Vec<u8>>,
    /// The concatenated `IDAT` payloads: one zlib stream of filtered scanlines.
    pub idat: Vec<u8>,
}

impl Png {
    /// Parses the chunks of a PNG file. Pixels are not decoded.
    pub fn read(source: &[u8]) -> Result<Self, RasterHeaderError> {
        let mut bytes = source
            .strip_prefix(PNG_MAGIC)
            .ok_or(Invalid("invalid PNG signature"))?;
        let first = Chunk::read(&mut bytes)?;
        if first.name != *b"IHDR" || !first.valid_crc() {
            return Err(Invalid("missing or damaged PNG header"));
        }
        let header = Header::read(first.data)?;
        let mut palette = None;
        let mut transparency = None;
        let mut icc_seen = false;
        let mut icc_profile = None;
        let mut idat: Option<Vec<u8>> = None;
        let mut after_idat = false;
        loop {
            let chunk = Chunk::read(&mut bytes)?;
            if chunk.name != *b"IDAT" && idat.is_some() {
                after_idat = true;
            }
            let critical = chunk.name[0] & 0x20 == 0;
            if (critical || matches!(&chunk.name, b"tRNS" | b"iCCP")) && !chunk.valid_crc() {
                if critical {
                    return Err(Invalid("invalid PNG chunk CRC"));
                }
                continue;
            }
            match &chunk.name {
                b"IHDR" => return Err(Invalid("duplicate PNG header")),
                b"PLTE" => {
                    if idat.is_some() || palette.is_some() {
                        return Err(Invalid("misplaced or duplicate PNG palette"));
                    }
                    palette = Some(header.palette(chunk.data)?);
                }
                b"tRNS" => {
                    if idat.is_some() || transparency.is_some() {
                        return Err(Invalid("misplaced or duplicate PNG transparency"));
                    }
                    transparency = Some(header.transparency(chunk.data, palette.as_deref())?);
                }
                b"iCCP" => {
                    if idat.is_some() || icc_seen {
                        return Err(Invalid("misplaced or duplicate PNG color profile"));
                    }
                    icc_seen = true;
                    icc_profile = read_icc(chunk.data);
                }
                b"IDAT" => {
                    if after_idat {
                        return Err(Invalid("PNG image data chunks are not consecutive"));
                    }
                    idat.get_or_insert_with(Vec::new)
                        .extend_from_slice(chunk.data);
                }
                b"IEND" => {
                    if !chunk.data.is_empty() {
                        return Err(Invalid("invalid PNG end chunk"));
                    }
                    break;
                }
                _ if critical => return Err(Invalid("unsupported critical PNG chunk")),
                _ => {}
            }
        }
        if header.color == Color::Indexed && palette.is_none() {
            return Err(Invalid("indexed PNG image has no palette"));
        }
        Ok(Self {
            header,
            palette,
            transparency,
            icc_profile,
            idat: idat.ok_or(Invalid("PNG image has no pixel data"))?,
        })
    }

    /// Whether the zlib stream can be copied into a PDF image as is: no interlacing and no
    /// alpha channel or colour key.
    pub fn can_embed(&self) -> bool {
        !self.header.interlaced && !self.header.color.has_alpha() && self.transparency.is_none()
    }

    /// Decodes the pixels to one byte or two big-endian bytes per sample, with the colour
    /// samples of each pixel followed by its alpha sample when the image has transparency.
    pub fn decode(&self) -> Result<Vec<u8>, RasterHeaderError> {
        pixels::decode(
            &self.header,
            &self.idat,
            self.palette.as_deref().unwrap_or_default(),
            self.transparency.as_deref(),
        )
    }
}

struct Chunk<'a> {
    name: [u8; 4],
    data: &'a [u8],
    crc: u32,
}

impl<'a> Chunk<'a> {
    fn read(bytes: &mut &'a [u8]) -> Result<Self, RasterHeaderError> {
        let head = take(bytes, 8)?;
        let (length, name) = head.split_first_chunk::<4>().ok_or(Truncated)?;
        let length = u32::from_be_bytes(*length) as usize;
        let data = take(bytes, length)?;
        let crc = take(bytes, 4)?.first_chunk::<4>().ok_or(Truncated)?;
        Ok(Self {
            name: *name.first_chunk::<4>().ok_or(Truncated)?,
            data,
            crc: u32::from_be_bytes(*crc),
        })
    }

    fn valid_crc(&self) -> bool {
        let state = update_crc32(u32::MAX, &self.name);
        !update_crc32(state, self.data) == self.crc
    }
}

/// The table of the reflected IEEE CRC-32 polynomial.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut remainder = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            remainder = (remainder >> 1) ^ (0xedb8_8320 * (remainder & 1));
            bit += 1;
        }
        table[byte] = remainder;
        byte += 1;
    }
    table
};

fn update_crc32(mut state: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        state = CRC_TABLE[usize::from(state as u8 ^ byte)] ^ (state >> 8);
    }
    state
}

/// The inflated profile of an `iCCP` chunk: a name of 1 to 79 bytes, a zero, the method
/// (zero) and the zlib stream.
fn read_icc(data: &[u8]) -> Option<Vec<u8>> {
    let name_length = data.iter().take(80).position(|&byte| byte == 0)?;
    if name_length == 0 || data.get(name_length + 1) != Some(&0) {
        return None;
    }
    let mut profile = Vec::new();
    crate::deflate::inflate_zlib(data.get(name_length + 2..)?, |chunk| {
        if chunk.len() > MAX_PNG_WORKING_BYTES - profile.len() {
            return Err(());
        }
        profile.extend_from_slice(chunk);
        Ok(())
    })
    .ok()?;
    Some(profile)
}
