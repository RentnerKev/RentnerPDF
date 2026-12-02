//! Raster images (PNG, JPEG, GIF, WebP): format sniffing, the natural size
//! and the pixel limit (D-14), checked on the file header before anything
//! is decoded.
//!
//! krilla (without its `rayon` feature) decodes an image when it is created:
//! PNGs with alpha, GIFs (first frame) and WebPs into pixel data, while it
//! keeps JPEGs and opaque, non-interlaced PNGs as they are and embeds them
//! without re-encoding. The engine's asset cache keeps the result.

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

/// Whether an image of `width` × `height` pixels stays within the limit.
///
/// # Errors
///
/// [`ErrorCode::LimitExceeded`] beyond `limits.max_image_pixels`.
pub(crate) fn check_pixels(width: u64, height: u64, limits: &Limits) -> Result<(), Error> {
    let pixels = width.saturating_mul(height);
    if pixels > limits.max_image_pixels {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the image has {width} × {height} = {pixels} pixels, the limit is {}",
                limits.max_image_pixels
            ),
        ));
    }
    Ok(())
}

/// Width and height from the header of a PNG, JPEG, GIF or WebP file,
/// without decoding anything; `None` for other or unreadable files (reading
/// them reports why).
pub(crate) fn header_size(source: &[u8]) -> Option<(u64, u64)> {
    Format::sniff(source)?;
    let header = imagesize::blob_size(source).ok()?;
    Some((
        u64::try_from(header.width).unwrap_or(u64::MAX),
        u64::try_from(header.height).unwrap_or(u64::MAX),
    ))
}

/// Reads a raster image: header and pixel limit first, then krilla.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for unknown formats and unreadable
/// files, [`ErrorCode::LimitExceeded`] beyond `limits.max_image_pixels`.
pub(crate) fn read(source: Arc<Vec<u8>>, limits: &Limits) -> Result<RasterImage, Error> {
    let format = Format::sniff(&source).ok_or_else(|| {
        Error::new(
            ErrorCode::UnsupportedImage,
            "the asset is not a PNG, JPEG, GIF or WebP image",
        )
    })?;
    let unreadable = |message: &dyn std::fmt::Display| {
        Error::new(
            ErrorCode::UnsupportedImage,
            format!("the {} image cannot be read: {message}", format.name()),
        )
    };
    let header = imagesize::blob_size(&source).map_err(|error| unreadable(&error))?;
    check_pixels(
        u64::try_from(header.width).unwrap_or(u64::MAX),
        u64::try_from(header.height).unwrap_or(u64::MAX),
        limits,
    )?;
    let encoded = source.len();
    let data = Data::from(source);
    // No `/Interpolate`: PDF/A forbids it, and viewers smooth images anyway.
    let pdf = match format {
        Format::Png => PdfImage::from_png(data, false),
        Format::Jpeg => PdfImage::from_jpeg(data, false),
        Format::Gif => PdfImage::from_gif(data, false),
        Format::Webp => PdfImage::from_webp(data, false),
    }
    .map_err(|message| unreadable(&message))?;
    let (width, height) = pdf.size();
    if width == 0 || height == 0 {
        return Err(Error::new(
            ErrorCode::UnsupportedImage,
            format!("the {} image has no pixels", format.name()),
        ));
    }
    // GIF frames can differ from the logical screen size in the header.
    check_pixels(u64::from(width), u64::from(height), limits)?;
    let decoded = match format {
        Format::Jpeg => 0,
        // Up to four 8-bit channels; opaque PNGs often pass through instead.
        Format::Png | Format::Gif | Format::Webp => {
            usize::try_from(u64::from(width) * u64::from(height) * 4).unwrap_or(usize::MAX)
        }
    };
    Ok(RasterImage {
        pdf,
        width,
        height,
        cost: encoded.saturating_add(decoded),
    })
}
