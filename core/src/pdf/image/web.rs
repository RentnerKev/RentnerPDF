//! Images as files a browser decodes: the live preview sends them instead of
//! PDF streams.

use std::borrow::Cow;

use super::{Image, ImageColorspace, Repr, png};
use crate::deflate::{encode_zlib, inflate_zlib};

impl Image {
    /// The hash of the image's source file.
    pub(crate) fn source_hash(&self) -> u128 {
        self.0.sip
    }

    /// The image as a JPEG or PNG file; `None` for pixels that could not be
    /// decoded and for CMYK samples.
    pub(crate) fn web_file(&self) -> Option<Cow<'_, [u8]>> {
        let metadata = &self.0.metadata;
        match self.0.inner.as_ref().ok()? {
            Repr::Jpeg(jpeg) => Some(upright(jpeg.data.as_ref())),
            Repr::Png(png) => Some(Cow::Owned(png_file(
                metadata.size,
                png.bit_depth,
                png.color_type,
                png.palette.as_deref(),
                png.data.as_ref(),
            ))),
            Repr::Sampled(samples) => {
                let color = match (metadata.color_space, samples.alpha_channel.is_some()) {
                    (ImageColorspace::Luma, false) => png::Color::Luma,
                    (ImageColorspace::Luma, true) => png::Color::LumaAlpha,
                    (ImageColorspace::Rgb, false) => png::Color::Rgb,
                    (ImageColorspace::Rgb, true) => png::Color::Rgba,
                    (ImageColorspace::Cmyk, _) => return None,
                };
                let depth = samples.bits_per_component.as_u8();
                let sample = usize::from(depth / 8);
                let channels = usize::from(metadata.color_space.num_components()) * sample;
                let colors = inflate(samples.color_channel.as_ref())?;
                let alpha = match &samples.alpha_channel {
                    Some(alpha) => Some(inflate(alpha.as_ref())?),
                    None => None,
                };
                let width = metadata.size.0 as usize;
                let mut rows =
                    Vec::with_capacity(colors.len() + alpha.as_ref().map_or(0, Vec::len));
                let mut alpha = alpha.iter().flat_map(|alpha| alpha.chunks_exact(sample));
                for row in colors.chunks_exact((width * channels).max(1)) {
                    rows.push(0);
                    for pixel in row.chunks_exact(channels) {
                        rows.extend_from_slice(pixel);
                        rows.extend_from_slice(alpha.next().unwrap_or_default());
                    }
                }
                let data = encode_zlib(&rows);
                Some(Cow::Owned(png_file(
                    metadata.size,
                    depth,
                    color,
                    None,
                    &data,
                )))
            }
        }
    }
}

fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    inflate_zlib(data, |chunk| {
        output.extend_from_slice(chunk);
        Ok::<(), ()>(())
    })
    .ok()?;
    Some(output)
}

/// A JPEG file without its Exif segments: a browser would rotate the image by
/// the orientation in there, which the PDF ignores.
pub(crate) fn upright(data: &[u8]) -> Cow<'_, [u8]> {
    const EXIF: &[u8] = b"Exif\0";
    let mut kept = Vec::new();
    let mut start = 0;
    let mut position = 2;
    while let Some(&[0xFF, marker, high, low]) = data.get(position..position + 4) {
        let end = position + 2 + usize::from(u16::from_be_bytes([high, low]));
        if marker == 0xDA || end > data.len() {
            break;
        }
        let is_exif = marker == 0xE1
            && data
                .get(position + 4..end)
                .is_some_and(|payload| payload.starts_with(EXIF));
        if is_exif {
            kept.extend_from_slice(data.get(start..position).unwrap_or_default());
            start = end;
        }
        position = end;
    }
    if start == 0 {
        return Cow::Borrowed(data);
    }
    kept.extend_from_slice(data.get(start..).unwrap_or_default());
    Cow::Owned(kept)
}

/// A PNG file around compressed, filtered rows.
pub(crate) fn png_file(
    (width, height): (u32, u32),
    depth: u8,
    color: png::Color,
    palette: Option<&[u8]>,
    rows: &[u8],
) -> Vec<u8> {
    let color = match color {
        png::Color::Luma => 0,
        png::Color::Rgb => 2,
        png::Color::Indexed => 3,
        png::Color::LumaAlpha => 4,
        png::Color::Rgba => 6,
    };
    let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
    // The standard compression and filters, not interlaced.
    header.extend_from_slice(&[depth, color, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, *b"IHDR", &header);
    if let Some(palette) = palette {
        chunk(&mut out, *b"PLTE", palette);
    }
    chunk(&mut out, *b"IDAT", rows);
    chunk(&mut out, *b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let checksum = crc32(out.get(start..).unwrap_or_default());
    out.extend_from_slice(&checksum.to_be_bytes());
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0_u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
};

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (crc >> 8) ^ CRC_TABLE[usize::from(crc as u8 ^ byte)]
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "test code asserts invariants")]

    use super::{encode_zlib, png, png_file, upright};
    use crate::pdf::image::Image;

    #[test]
    fn decoded_samples_become_a_png_with_the_same_pixels() {
        let rows = [0, 10, 20, 30, 128, 40, 50, 60, 255];
        let source = png_file((2, 1), 8, png::Color::Rgba, None, &encode_zlib(&rows));
        let image = Image::from_png(source.into()).expect("valid PNG");
        let file = image.web_file().expect("a web file");
        let png = png::Png::read(&file).expect("valid PNG");
        assert_eq!(png.header.size, (2, 1));
        assert_eq!(png.decode().expect("pixels"), &rows[1..]);
    }

    #[test]
    fn an_embedded_png_keeps_its_rows_and_palette() {
        let rows = encode_zlib(&[0, 0, 1]);
        let palette = [255, 0, 0, 0, 0, 255];
        let source = png_file((2, 1), 8, png::Color::Indexed, Some(&palette), &rows);
        let image = Image::from_png(source.clone().into()).expect("valid PNG");
        assert_eq!(image.web_file().as_deref(), Some(source.as_slice()));
    }

    #[test]
    fn a_jpeg_loses_only_its_exif_segments() {
        let jfif = [0xFF, 0xE0, 0, 4, 1, 2];
        let exif = [0xFF, 0xE1, 0, 8, b'E', b'x', b'i', b'f', 0, 0];
        let scan = [0xFF, 0xDA, 0, 2, 0xFF, 0xE1, 9];
        let rotated = [&[0xFF, 0xD8][..], &jfif, &exif, &scan].concat();
        let plain = [&[0xFF, 0xD8][..], &jfif, &scan].concat();
        assert_eq!(upright(&rotated).as_ref(), plain);
        assert!(matches!(upright(&plain), std::borrow::Cow::Borrowed(_)));
        assert_eq!(upright(&[0xFF, 0xD8]).as_ref(), [0xFF, 0xD8]);
        assert_eq!(upright(&[]).as_ref(), [0_u8; 0]);
    }
}
