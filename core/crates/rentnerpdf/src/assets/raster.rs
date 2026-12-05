//! Raster images (PNG, JPEG, GIF, WebP): format sniffing, the natural size
//! and the pixel limit (D-14), checked on the file header before anything
//! is decoded ([`header`]).
//!
//! krilla (without its `rayon` feature) decodes an image when it is created:
//! PNGs with alpha, GIFs (first frame) and WebPs into pixel data, while it
//! keeps JPEGs and opaque, non-interlaced PNGs as they are and embeds them
//! without re-encoding. The engine's asset cache keeps the result.

mod header;

use std::sync::Arc;

use krilla::Data;
use krilla::image::Image as PdfImage;

use header::{Format, ImageSize};

use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

/// A raster image that layout sizes and the PDF writer draws.
pub(crate) struct RasterImage {
    pub(crate) pdf: PdfImage,
    /// Natural width in image pixels.
    pub(crate) width: u32,
    /// Natural height in image pixels.
    pub(crate) height: u32,
    /// Approximate memory the decoded image holds, for the cache budget.
    pub(crate) cost: usize,
    header: Header,
}

fn check_pixels(size: ImageSize, limit: u64) -> Result<u64, Error> {
    let pixels = size.pixels();
    if pixels > limit {
        let ImageSize { width, height } = size;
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

#[derive(Clone, Copy)]
pub(super) struct Header {
    format: Format,
    pub(super) pixels: u64,
    canvas: ImageSize,
    frame: Option<ImageSize>,
}

impl Header {
    /// PNGs with alpha need decoding. Only batch PNGs with bounded metadata:
    /// for example, the decoder can inflate an ICC profile independently of
    /// the pixel budget. Leave complex PNGs to the normal serial path.
    pub(super) fn can_batch_png(&self, source: &[u8]) -> bool {
        self.format == Format::Png
            && matches!(source.get(25), Some(4 | 6))
            && header::has_bounded_png_metadata(source)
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
    let canvas = format
        .size(source)
        .map_err(|error| unreadable(format, error))?;
    let mut pixels = check_pixels(canvas, limit)?;
    let frame = match format {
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
            Some(ImageSize {
                width: u32::from(frame.width),
                height: u32::from(frame.height),
            })
        }
        Format::Webp => header::webp_frame_size(source),
        Format::Png | Format::Jpeg => None,
    };
    if let Some(frame) = frame {
        pixels = pixels.max(check_pixels(frame, limit)?);
    }
    Ok(Header {
        format,
        pixels,
        canvas,
        frame,
    })
}

impl RasterImage {
    /// Rechecks the same dimensions and returns the original budget charge
    /// without walking the cached encoded image again.
    pub(super) fn cached_pixels(&self, limit: u64) -> Result<u64, Error> {
        check_pixels(self.header.canvas, limit)?;
        if let Some(frame) = self.header.frame {
            check_pixels(frame, limit)?;
        }
        check_pixels(
            ImageSize {
                width: self.width,
                height: self.height,
            },
            limit,
        )?;
        Ok(self.header.pixels)
    }
}

fn unreadable(format: Format, message: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::UnsupportedImage,
        format!("the {} image cannot be read: {message}", format.name()),
    )
}

/// Charges the header dimensions of a raster embedded in an SVG before
/// decoding. An unreadable payload can still have used decoder resources.
pub(crate) fn read_embedded(
    source: Vec<u8>,
    limits: &Limits,
    remaining_pixels: &mut u64,
) -> Result<RasterImage, Error> {
    let header = header(&source, limits.max_image_pixels)?;
    check_total_pixels(
        header.pixels,
        *remaining_pixels,
        limits.max_total_image_pixels,
    )?;
    *remaining_pixels -= header.pixels;
    read(Arc::new(source), &header, limits)
}

/// Reads a raster image whose header has already passed the pixel limits.
pub(super) fn read(
    source: Arc<Vec<u8>>,
    header: &Header,
    limits: &Limits,
) -> Result<RasterImage, Error> {
    let format = header.format;
    let encoded = source.len();
    let opaque_png = format == Format::Png
        && matches!(source.get(25), Some(0 | 2 | 3))
        && source.get(28) == Some(&0)
        && header::has_bounded_png_metadata(&source);
    let data = Data::from(source);
    // Let krilla confirm the pass-through path. The estimate includes a
    // second copy of the encoded payload and slack in its concatenated IDAT.
    let native_png = opaque_png
        .then(|| PdfImage::from_png_native(data.clone(), false).ok())
        .flatten();
    let passed_through = native_png.is_some();
    // No `/Interpolate`: PDF/A forbids it, and viewers smooth images anyway.
    let pdf = match format {
        Format::Png => native_png.map_or_else(|| PdfImage::from_png(data, false), Ok),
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
    check_pixels(ImageSize { width, height }, limits.max_image_pixels)?;
    let decoded = match format {
        Format::Jpeg => 0,
        Format::Png if passed_through => encoded.saturating_mul(2),
        // Up to four 8-bit channels for our normal pixel estimate.
        Format::Png | Format::Gif | Format::Webp => {
            usize::try_from(header.pixels.saturating_mul(4)).unwrap_or(usize::MAX)
        }
    };
    Ok(RasterImage {
        pdf,
        width,
        height,
        cost: encoded.saturating_add(decoded),
        header: *header,
    })
}
