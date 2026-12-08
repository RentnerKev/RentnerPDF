//! PNG container parsing and optional direct use of its zlib image stream.

mod pixels;

use std::ops::Range;

use super::parser::{take, RasterHeaderError};
use super::{
    get_icc_profile_type, handle_image, BitsPerComponent, GenericICCProfile, ImageColorspace,
    ImageMetadata, PngRepr, Repr, SampleSpace, SampledRepr,
};
use RasterHeaderError::{Invalid, Truncated};

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
// Keep the previous decoder's upper bound on inflated metadata.
const MAX_PNG_WORKING_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Color {
    Luma,
    Rgb,
    Indexed,
    LumaAlpha,
    Rgba,
}

impl Color {
    pub(super) fn samples(self) -> usize {
        match self {
            Self::Luma | Self::Indexed => 1,
            Self::LumaAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }

    fn color_space(self) -> ImageColorspace {
        match self {
            Self::Luma | Self::LumaAlpha => ImageColorspace::Luma,
            Self::Rgb | Self::Indexed | Self::Rgba => ImageColorspace::Rgb,
        }
    }

    fn sample_space(self, transparent: bool) -> SampleSpace {
        match (self, transparent) {
            (Self::Luma, false) => SampleSpace::Luma,
            (Self::LumaAlpha, _) | (Self::Luma, true) => SampleSpace::LumaAlpha,
            (Self::Rgb | Self::Indexed, false) => SampleSpace::Rgb,
            (Self::Rgba, _) | (Self::Rgb | Self::Indexed, true) => SampleSpace::Rgba,
        }
    }

    fn has_alpha(self) -> bool {
        matches!(self, Self::LumaAlpha | Self::Rgba)
    }
}

#[derive(Clone, Copy)]
struct Header {
    size: (u32, u32),
    depth: u8,
    color: Color,
    interlaced: bool,
}

impl Header {
    fn read(data: &[u8]) -> Result<Self, RasterHeaderError> {
        let &[w0, w1, w2, w3, h0, h1, h2, h3, depth, color, compression, filter, interlace] =
            <&[u8; 13]>::try_from(data).map_err(|_| Invalid("invalid PNG header length"))?;
        let width = u32::from_be_bytes([w0, w1, w2, w3]);
        let height = u32::from_be_bytes([h0, h1, h2, h3]);
        if !(1..=0x7fff_ffff).contains(&width) || !(1..=0x7fff_ffff).contains(&height) {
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

    fn palette(self, data: &[u8]) -> Result<Vec<u8>, RasterHeaderError> {
        let max_colors = match self.color {
            Color::Indexed => 1 << self.depth,
            Color::Rgb | Color::Rgba => 256,
            _ => return Err(Invalid("PNG palette is not allowed for grayscale")),
        };
        if data.is_empty() || data.len() > max_colors * 3 || !data.len().is_multiple_of(3) {
            return Err(Invalid("invalid PNG palette length"));
        }
        Ok(data.to_vec())
    }

    fn transparency(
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
        // Sub-byte and eight-bit sample keys are stored in the low bytes.
        if self.depth < 16 {
            Ok(samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|sample| sample[1])
                .collect())
        } else {
            Ok(samples.to_vec())
        }
    }

    fn bits_per_component(self) -> BitsPerComponent {
        if self.depth == 16 {
            BitsPerComponent::Sixteen
        } else {
            BitsPerComponent::Eight
        }
    }
}

pub(super) struct Png {
    header: Header,
    palette: Option<Vec<u8>>,
    transparency: Option<Vec<u8>>,
    icc: Option<GenericICCProfile>,
    idat: Idat,
}

impl Png {
    pub(super) fn read(source: &[u8]) -> Result<Self, RasterHeaderError> {
        let mut bytes = source
            .strip_prefix(PNG_MAGIC)
            .ok_or(Invalid("invalid PNG signature"))?;
        let header = Chunk::read(&mut bytes, source.len())?;
        if header.name != *b"IHDR" || !header.valid_crc() {
            return Err(Invalid("missing or damaged PNG header"));
        }
        let header = Header::read(header.data)?;
        let mut palette = None;
        let mut transparency = None;
        let mut icc_seen = false;
        let mut icc = None;
        let mut idat = None;
        let mut after_idat = false;
        loop {
            let chunk = Chunk::read(&mut bytes, source.len())?;
            if chunk.name != *b"IDAT" && idat.is_some() {
                after_idat = true;
            }
            let critical = chunk.name[0] & 0x20 == 0;
            if critical || matches!(&chunk.name, b"tRNS" | b"iCCP") {
                if !chunk.valid_crc() {
                    if critical {
                        return Err(Invalid("invalid PNG chunk CRC"));
                    }
                    continue;
                }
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
                    icc = read_icc(chunk.data, header.color.color_space());
                }
                b"IDAT" => {
                    if after_idat {
                        return Err(Invalid("PNG image data chunks are not consecutive"));
                    }
                    Idat::append(&mut idat, chunk, source);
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
            icc,
            idat: idat.ok_or(Invalid("PNG image has no pixel data"))?,
        })
    }

    pub(super) fn take_metadata(&mut self) -> ImageMetadata {
        ImageMetadata {
            size: self.header.size,
            color_space: self.header.color.color_space(),
            has_alpha: self.header.color.has_alpha() || self.transparency.is_some(),
            bits_per_component: self.header.bits_per_component(),
            icc: self.icc.take(),
        }
    }

    pub(super) fn can_embed(&self) -> bool {
        !self.header.interlaced && !self.header.color.has_alpha() && self.transparency.is_none()
    }

    pub(super) fn into_repr(self, source: &[u8]) -> Result<Repr, RasterHeaderError> {
        if self.can_embed() {
            // The input's critical chunks were checked above. Keep the
            // original zlib stream and let the PDF reader apply its predictor.
            return Ok(Repr::Png(PngRepr {
                data: self.idat.into_bytes(source),
                bit_depth: self.header.depth,
                color_type: self.header.color,
                palette: self.palette.filter(|_| self.header.color == Color::Indexed),
            }));
        }
        let decoded = pixels::decode(
            &self.header,
            self.idat.as_bytes(source),
            self.palette.as_deref().unwrap_or_default(),
            self.transparency.as_deref(),
        )?;
        let (color_channel, alpha_channel, bits_per_component) = handle_image(
            &decoded,
            self.header.color.sample_space(self.transparency.is_some()),
            self.header.bits_per_component(),
        );
        Ok(Repr::Sampled(SampledRepr {
            color_channel,
            alpha_channel,
            bits_per_component,
        }))
    }
}

/// A single IDAT can be read straight from the original allocation.
enum Idat {
    Single(Range<usize>),
    Joined(Vec<u8>),
}

impl Idat {
    fn append(idat: &mut Option<Self>, chunk: Chunk<'_>, source: &[u8]) {
        match idat {
            None => *idat = Some(Self::Single(chunk.offset..chunk.offset + chunk.data.len())),
            Some(Self::Single(first)) => {
                let mut joined = Vec::with_capacity(first.len() + chunk.data.len());
                joined.extend_from_slice(&source[first.clone()]);
                joined.extend_from_slice(chunk.data);
                *idat = Some(Self::Joined(joined));
            }
            Some(Self::Joined(bytes)) => bytes.extend_from_slice(chunk.data),
        }
    }

    fn as_bytes<'a>(&'a self, source: &'a [u8]) -> &'a [u8] {
        match self {
            Self::Single(range) => &source[range.clone()],
            Self::Joined(bytes) => bytes,
        }
    }

    fn into_bytes(self, source: &[u8]) -> Vec<u8> {
        match self {
            Self::Single(range) => source[range].to_vec(),
            Self::Joined(bytes) => bytes,
        }
    }
}

struct Chunk<'a> {
    name: [u8; 4],
    data: &'a [u8],
    offset: usize,
    crc: u32,
}

impl<'a> Chunk<'a> {
    fn read(bytes: &mut &'a [u8], source_len: usize) -> Result<Self, RasterHeaderError> {
        let header = take(bytes, 8)?;
        let (length, name) = header.split_first_chunk::<4>().ok_or(Truncated)?;
        let length = u32::from_be_bytes(*length) as usize;
        let offset = source_len - bytes.len();
        let data = take(bytes, length)?;
        let crc = take(bytes, 4)?.first_chunk::<4>().ok_or(Truncated)?;
        Ok(Self {
            name: *name.first_chunk::<4>().ok_or(Truncated)?,
            data,
            offset,
            crc: u32::from_be_bytes(*crc),
        })
    }

    fn valid_crc(&self) -> bool {
        let state = update_crc32(u32::MAX, &self.name);
        !update_crc32(state, self.data) == self.crc
    }
}

// PNG uses the reflected IEEE CRC-32 polynomial. Each subsequent table
// advances a remainder by one zero byte for the eight-byte update below.
const CRC32: [[u32; 256]; 8] = {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut remainder = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            remainder = (remainder >> 1) ^ (0xedb8_8320 * (remainder & 1));
            bit += 1;
        }
        tables[0][byte] = remainder;
        byte += 1;
    }
    let mut position = 1;
    while position < tables.len() {
        let mut byte = 0;
        while byte < 256 {
            let previous = tables[position - 1][byte];
            tables[position][byte] = tables[0][previous as u8 as usize] ^ (previous >> 8);
            byte += 1;
        }
        position += 1;
    }
    tables
};

fn update_crc32(mut state: u32, bytes: &[u8]) -> u32 {
    let (blocks, tail) = bytes.as_chunks::<8>();
    for &[a, b, c, d, e, f, g, h] in blocks {
        let [a, b, c, d] = (state ^ u32::from_le_bytes([a, b, c, d])).to_le_bytes();
        state = CRC32[7][a as usize]
            ^ CRC32[6][b as usize]
            ^ CRC32[5][c as usize]
            ^ CRC32[4][d as usize]
            ^ CRC32[3][e as usize]
            ^ CRC32[2][f as usize]
            ^ CRC32[1][g as usize]
            ^ CRC32[0][h as usize];
    }
    for &byte in tail {
        state = CRC32[0][(state as u8 ^ byte) as usize] ^ (state >> 8);
    }
    state
}

fn read_icc(data: &[u8], color_space: ImageColorspace) -> Option<GenericICCProfile> {
    let name_length = data.iter().take(80).position(|&byte| byte == 0)?;
    if name_length == 0 || data.get(name_length + 1) != Some(&0) {
        return None;
    }
    let mut profile = Vec::new();
    rentnerpdf_deflate::inflate_zlib(&data[name_length + 2..], |chunk| {
        if chunk.len() > MAX_PNG_WORKING_BYTES - profile.len() {
            return Err(());
        }
        profile.extend_from_slice(chunk);
        Ok(())
    })
    .ok()?;
    get_icc_profile_type(&profile, color_space)
}
