//! Raster images (PNG, JPEG, GIF, WebP): format sniffing, the natural size
//! and the pixel limit (D-14), checked on the file header before anything
//! is decoded.
//!
//! krilla (without its `rayon` feature) decodes an image when it is created:
//! PNGs with alpha, GIFs (first frame) and WebPs into pixel data, while it
//! keeps JPEGs and opaque, non-interlaced PNGs as they are and embeds them
//! without re-encoding. The engine's asset cache keeps the result.

use std::io::Cursor;
use std::sync::Arc;

use krilla::Data;
use krilla::image::Image as PdfImage;

use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

/// Raster formats the engine reads, recognized by their signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl Format {
    fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
            Some(Self::Webp)
        } else {
            None
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Gif => "GIF",
            Self::Webp => "WebP",
        }
    }
}

/// A raster image that layout sizes and the PDF writer draws.
pub(crate) struct RasterImage {
    pub(crate) pdf: PdfImage,
    /// Natural width in image pixels.
    pub(crate) width: u32,
    /// Natural height in image pixels.
    pub(crate) height: u32,
    /// Approximate memory the decoded image holds, for the cache budget.
    pub(crate) cost: usize,
}

fn check_pixels(width: u64, height: u64, limit: u64) -> Result<u64, Error> {
    let pixels = width * height;
    if pixels > limit {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("the image has {width} × {height} = {pixels} pixels, the limit is {limit}"),
        ));
    }
    Ok(pixels)
}

pub(super) fn check_total_pixels(pixels: u64, remaining: u64, limit: u64) -> Result<(), Error> {
    if pixels > remaining {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the images of the document exceed the limit of {limit} pixels (maxTotalImagePixels)"
            ),
        ));
    }
    Ok(())
}

pub(super) struct Header {
    format: Format,
    pub(super) pixels: u64,
}

impl Header {
    pub(super) fn mime(&self) -> &'static str {
        match self.format {
            Format::Png => "image/png",
            Format::Jpeg => "image/jpeg",
            Format::Gif => "image/gif",
            Format::Webp => "image/webp",
        }
    }
}

/// Checks the declared dimensions without decoding any pixel data.
pub(super) fn header(source: &[u8], limit: u64) -> Result<Header, Error> {
    let format = Format::sniff(source).ok_or_else(|| {
        Error::new(
            ErrorCode::UnsupportedImage,
            "the asset is not a PNG, JPEG, GIF or WebP image",
        )
    })?;
    if format == Format::Png && source.get(8..16) != Some(b"\0\0\0\x0dIHDR") {
        return Err(unreadable(format, "missing IHDR chunk"));
    }
    let size = imagesize::blob_size(source).map_err(|error| unreadable(format, error))?;
    let width = u32::try_from(size.width).map_err(|error| unreadable(format, error))?;
    let height = u32::try_from(size.height).map_err(|error| unreadable(format, error))?;
    let mut pixels = check_pixels(u64::from(width), u64::from(height), limit)?;
    match format {
        Format::Gif => {
            // krilla decodes the first frame, which can differ from the GIF canvas.
            let mut options = gif::DecodeOptions::new();
            options.set_color_output(gif::ColorOutput::RGBA);
            options.skip_frame_decoding(true);
            let mut reader = options
                .read_info(source)
                .map_err(|error| unreadable(format, error))?;
            let frame = reader
                .next_frame_info()
                .map_err(|error| unreadable(format, error))?
                .ok_or_else(|| unreadable(format, "no image frame"))?;
            pixels = pixels.max(check_pixels(
                u64::from(frame.width),
                u64::from(frame.height),
                limit,
            )?);
        }
        Format::Webp => {
            let decoder = image_webp::WebPDecoder::new(Cursor::new(source))
                .map_err(|error| unreadable(format, error))?;
            let (width, height) = decoder.dimensions();
            pixels = pixels.max(check_pixels(u64::from(width), u64::from(height), limit)?);
            // An extended WebP declares a canvas separately from its payload.
            // The lossy decoder can read the encoded frame before comparing
            // dimensions, so inspect its header as well.
            if source.get(12..16) == Some(b"VP8X")
                && let Some(chunks) = source.get(12..)
            {
                pixels = pixels.max(webp_frame_pixels(chunks, limit)?);
            }
        }
        Format::Png | Format::Jpeg => {}
    }
    Ok(Header { format, pixels })
}

fn webp_frame_pixels(chunks: &[u8], limit: u64) -> Result<u64, Error> {
    let mut pixels = 0;
    let mut first_frame = true;
    for (tag, data) in webp_chunks(chunks) {
        if tag == *b"VP8 " {
            pixels = pixels.max(vp8_pixels(data, limit)?);
        } else if tag == *b"ANMF" && first_frame {
            first_frame = false;
            if let Some(frame) = data.get(16..) {
                for (_, data) in webp_chunks(frame).filter(|(tag, _)| tag == b"VP8 ") {
                    pixels = pixels.max(vp8_pixels(data, limit)?);
                }
            }
        }
    }
    Ok(pixels)
}

fn webp_chunks(mut remaining: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (header, tail) = remaining.split_first_chunk::<8>()?;
        let (tag, length) = header.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(length.try_into().ok()?)).ok()?;
        let (data, tail) = tail.split_at_checked(length)?;
        remaining = tail.get((length % 2)..).unwrap_or_default();
        Some((*tag, data))
    })
}

fn vp8_pixels(data: &[u8], limit: u64) -> Result<u64, Error> {
    let Some([w0, w1, h0, h1]) = data.get(6..10) else {
        // The decoder reports a truncated bitstream if it reaches this chunk.
        return Ok(0);
    };
    let width = u16::from_le_bytes([*w0, *w1]) & 0x3fff;
    let height = u16::from_le_bytes([*h0, *h1]) & 0x3fff;
    check_pixels(u64::from(width), u64::from(height), limit)
}

fn unreadable(format: Format, message: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::UnsupportedImage,
        format!("the {} image cannot be read: {message}", format.name()),
    )
}

/// Reads a raster image whose header has already passed the pixel limits.
pub(super) fn read(
    source: Arc<Vec<u8>>,
    header: &Header,
    limits: &Limits,
) -> Result<RasterImage, Error> {
    let format = header.format;
    let encoded = source.len();
    let data = Data::from(source);
    // No `/Interpolate`: PDF/A forbids it, and viewers smooth images anyway.
    let pdf = match format {
        Format::Png => PdfImage::from_png(data, false),
        Format::Jpeg => PdfImage::from_jpeg(data, false),
        Format::Gif => PdfImage::from_gif(data, false),
        Format::Webp => PdfImage::from_webp(data, false),
    }
    .map_err(|message| unreadable(format, message))?;
    let (width, height) = pdf.size();
    if width == 0 || height == 0 {
        return Err(Error::new(
            ErrorCode::UnsupportedImage,
            format!("the {} image has no pixels", format.name()),
        ));
    }
    check_pixels(u64::from(width), u64::from(height), limits.max_image_pixels)?;
    let decoded = match format {
        Format::Jpeg => 0,
        // Up to four 8-bit channels; opaque PNGs often pass through instead.
        Format::Png | Format::Gif | Format::Webp => {
            usize::try_from(header.pixels.saturating_mul(4)).unwrap_or(usize::MAX)
        }
    };
    Ok(RasterImage {
        pdf,
        width,
        height,
        cost: encoded.saturating_add(decoded),
    })
}
