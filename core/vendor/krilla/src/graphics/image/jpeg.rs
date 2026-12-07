//! JPEG headers needed to embed the original DCT stream.

use super::parser::{take, RasterHeaderError};
use super::ImageColorspace;
use RasterHeaderError::{Invalid, Truncated};

/// Reads the stated dimensions without collecting profiles or reading samples.
#[doc(hidden)]
pub fn jpeg_dimensions(data: &[u8]) -> Result<(u32, u32), RasterHeaderError> {
    let mut segments = Segments::new(data)?;
    loop {
        let marker = segments.marker()?;
        if is_frame(marker) {
            return frame_dimensions(segments.payload(marker)?);
        }
        if matches!(marker, 0xD9 | 0xDA) {
            return Err(Invalid("the image data starts before a frame header"));
        }
        segments.payload(marker)?;
    }
}

pub(super) struct Jpeg {
    pub(super) size: (u32, u32),
    pub(super) color_space: ImageColorspace,
    pub(super) invert_cmyk: bool,
    pub(super) disable_color_transform: bool,
    pub(super) icc: Option<Vec<u8>>,
}

impl Jpeg {
    pub(super) fn read(data: &[u8]) -> Result<Self, RasterHeaderError> {
        let mut segments = Segments::new(data)?;
        let mut frame: Option<Frame<'_>> = None;
        let mut jfif = false;
        let mut adobe = None;
        let mut profile = IccSegments::default();
        loop {
            let marker = segments.marker()?;
            if marker == 0xD9 {
                return Err(Invalid("the JPEG has no scan"));
            }
            let payload = segments.payload(marker)?;
            match marker {
                0xC0..=0xC2 if frame.is_none() => frame = Some(Frame::read(payload)?),
                marker if is_frame(marker) => return Err(Invalid("unsupported JPEG frame")),
                0xC4 => validate_huffman_tables(payload)?,
                0xDB => validate_quantization_tables(payload)?,
                0xE0 if payload.starts_with(b"JFIF\0") => jfif = true,
                0xE2 if payload.starts_with(b"ICC_PROFILE\0") => profile.add(&payload[12..]),
                0xEE if payload.starts_with(b"Adobe") => {
                    adobe = Some(*payload.get(11).ok_or(Truncated)?);
                }
                0xDA => {
                    let frame = frame.ok_or(Invalid("the JPEG scan has no frame header"))?;
                    frame.validate_scan(payload)?;
                    return frame.image(jfif, adobe, profile.finish());
                }
                _ => {}
            }
        }
    }
}

struct Segments<'a>(&'a [u8]);

impl<'a> Segments<'a> {
    fn new(data: &'a [u8]) -> Result<Self, RasterHeaderError> {
        data.strip_prefix(&[0xFF, 0xD8])
            .map(Self)
            .ok_or(Invalid("invalid JPEG signature"))
    }

    fn marker(&mut self) -> Result<u8, RasterHeaderError> {
        if self.0.first().copied().ok_or(Truncated)? != 0xFF {
            return Err(Invalid("a segment does not start with a marker"));
        }
        let offset = self
            .0
            .iter()
            .position(|&byte| byte != 0xFF)
            .ok_or(Truncated)?;
        let header = take(&mut self.0, offset + 1)?;
        match header[offset] {
            0x00 => Err(Invalid("a stuffed byte outside image data")),
            0xD8 => Err(Invalid("a second start-of-image marker")),
            marker => Ok(marker),
        }
    }

    fn payload(&mut self, marker: u8) -> Result<&'a [u8], RasterHeaderError> {
        if matches!(marker, 0x01 | 0xD0..=0xD9) {
            return Ok(&[]);
        }
        let length = usize::from(u16::from_be_bytes(
            *self.0.first_chunk::<2>().ok_or(Truncated)?,
        ));
        if length < 2 {
            return Err(Invalid("a segment length below 2"));
        }
        Ok(&take(&mut self.0, length)?[2..])
    }
}

fn is_frame(marker: u8) -> bool {
    matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
}

fn frame_dimensions(payload: &[u8]) -> Result<(u32, u32), RasterHeaderError> {
    if payload.len() < 9 {
        return Err(Invalid("the frame header is too short"));
    }
    let &[_, h0, h1, w0, w1, _] = payload.first_chunk::<6>().ok_or(Truncated)?;
    Ok((
        u16::from_be_bytes([w0, w1]).into(),
        u16::from_be_bytes([h0, h1]).into(),
    ))
}

struct Frame<'a> {
    size: (u32, u32),
    components: &'a [[u8; 3]],
}

impl<'a> Frame<'a> {
    fn read(payload: &'a [u8]) -> Result<Self, RasterHeaderError> {
        let size = frame_dimensions(payload)?;
        let (components, extra) = payload[6..].as_chunks::<3>();
        if payload[0] != 8 || size.0 == 0 || size.1 == 0 {
            return Err(Invalid("unsupported JPEG sample depth or dimensions"));
        }
        if !matches!(components.len(), 1 | 3 | 4)
            || components.len() != usize::from(payload[5])
            || !extra.is_empty()
        {
            return Err(Invalid("invalid JPEG frame components"));
        }
        for (index, &[id, sampling, table]) in components.iter().enumerate() {
            if !(1..=4).contains(&(sampling >> 4))
                || !(1..=4).contains(&(sampling & 15))
                || table > 3
                || components[..index]
                    .iter()
                    .any(|component| component[0] == id)
            {
                return Err(Invalid("invalid JPEG frame component"));
            }
        }
        Ok(Self { size, components })
    }

    fn validate_scan(&self, payload: &[u8]) -> Result<(), RasterHeaderError> {
        let (&count, rest) = payload.split_first().ok_or(Truncated)?;
        let count = usize::from(count);
        if count == 0 || count > self.components.len() || rest.len() != count * 2 + 3 {
            return Err(Invalid("invalid JPEG scan header"));
        }
        let (components, _) = rest[..count * 2].as_chunks::<2>();
        for (index, &[id, selectors]) in components.iter().enumerate() {
            if selectors >> 4 > 3
                || selectors & 15 > 3
                || !self.components.iter().any(|frame| frame[0] == id)
                || components[..index].iter().any(|scan| scan[0] == id)
            {
                return Err(Invalid("invalid JPEG scan component"));
            }
        }
        Ok(())
    }

    fn image(
        self,
        jfif: bool,
        adobe: Option<u8>,
        icc: Option<Vec<u8>>,
    ) -> Result<Jpeg, RasterHeaderError> {
        let color_space = match (self.components.len(), adobe) {
            (1, None | Some(0)) => ImageColorspace::Luma,
            (3, None | Some(0 | 1)) => ImageColorspace::Rgb,
            (4, None | Some(0 | 2)) => ImageColorspace::Cmyk,
            _ => return Err(Invalid("unsupported JPEG color transform")),
        };
        // DCTDecode honors an Adobe marker. Explicit RGB component IDs can also
        // signal untransformed samples in streams without either marker.
        let disable_color_transform = adobe.is_none()
            && !jfif
            && self
                .components
                .iter()
                .map(|component| component[0])
                .eq(*b"RGB");
        Ok(Jpeg {
            size: self.size,
            color_space,
            invert_cmyk: color_space == ImageColorspace::Cmyk,
            disable_color_transform,
            icc,
        })
    }
}

fn validate_quantization_tables(mut data: &[u8]) -> Result<(), RasterHeaderError> {
    while !data.is_empty() {
        let table = take(&mut data, 1)?[0];
        let precision = table >> 4;
        if precision > 1 || table & 15 > 3 {
            return Err(Invalid("invalid JPEG quantization table"));
        }
        take(&mut data, 64 * (usize::from(precision) + 1))?;
    }
    Ok(())
}

fn validate_huffman_tables(mut data: &[u8]) -> Result<(), RasterHeaderError> {
    while !data.is_empty() {
        let table = take(&mut data, 1)?[0];
        if table >> 4 > 1 || table & 15 > 3 {
            return Err(Invalid("invalid JPEG Huffman table"));
        }
        let counts = take(&mut data, 16)?;
        let mut slots = 1_i32;
        for &count in counts {
            slots = slots * 2 - i32::from(count);
            if slots < 0 {
                return Err(Invalid("oversubscribed JPEG Huffman table"));
            }
        }
        let symbols = counts
            .iter()
            .map(|&count| usize::from(count))
            .sum::<usize>();
        if symbols > 256 {
            return Err(Invalid("invalid JPEG Huffman table length"));
        }
        take(&mut data, symbols)?;
    }
    Ok(())
}

#[derive(Default)]
struct IccSegments<'a> {
    parts: Vec<Option<&'a [u8]>>,
    invalid: bool,
}

impl<'a> IccSegments<'a> {
    fn add(&mut self, data: &'a [u8]) {
        let [index, count, profile @ ..] = data else {
            self.invalid = true;
            return;
        };
        if *count == 0 || *index == 0 || index > count {
            self.invalid = true;
            return;
        }
        if self.parts.is_empty() {
            self.parts.resize(usize::from(*count), None);
        }
        if self.parts.len() != usize::from(*count) {
            self.invalid = true;
            return;
        }
        self.invalid |= self.parts[usize::from(*index - 1)]
            .replace(profile)
            .is_some();
    }

    fn finish(self) -> Option<Vec<u8>> {
        if self.invalid || self.parts.is_empty() || self.parts.iter().any(Option::is_none) {
            return None;
        }
        let mut profile =
            Vec::with_capacity(self.parts.iter().flatten().map(|part| part.len()).sum());
        for part in self.parts.into_iter().flatten() {
            profile.extend_from_slice(part);
        }
        Some(profile)
    }
}
