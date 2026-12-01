//! Raster images from the asset buffers of a render (D-06): format sniffing,
//! the natural size from the image header and the pixel limit (D-14).
//!
//! Nothing is decoded here. krilla decodes pixels while the PDF is written
//! and embeds JPEGs and opaque, non-interlaced PNGs without decoding them;
//! PNGs with alpha, GIFs (first frame) and WebPs are decoded and re-encoded.

use krilla::Data;
use krilla::image::Image as PdfImage;

use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node};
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

/// An image asset that layout sizes and the PDF writer draws.
pub(crate) struct ImageAsset {
    pub(crate) pdf: PdfImage,
    /// Natural width in image pixels.
    pub(crate) width: u32,
    /// Natural height in image pixels.
    pub(crate) height: u32,
}

/// The image assets of one render by asset index; `None` for buffers that
/// no image node references.
#[derive(Default)]
pub(crate) struct Images {
    assets: Vec<Option<ImageAsset>>,
}

impl Images {
    pub(crate) fn get(&self, asset: u32) -> Option<&ImageAsset> {
        self.assets.get(usize::try_from(asset).ok()?)?.as_ref()
    }
}

/// Reads the header of every asset an image node references, once per
/// asset; errors carry the IR path of the first node that references it.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for unknown formats and unreadable
/// headers, [`ErrorCode::LimitExceeded`] beyond `limits.max_image_pixels`.
pub(crate) fn load(
    document: &Document,
    assets: Vec<Vec<u8>>,
    limits: &Limits,
) -> Result<Images, Error> {
    let mut loader = Loader {
        images: Images {
            assets: assets.iter().map(|_| None).collect(),
        },
        pending: assets.into_iter().map(Some).collect(),
        limits,
        path: Vec::new(),
    };
    for (index, page) in document.pages.iter().enumerate() {
        loader.path.push(index);
        loader.children(&page.children)?;
        loader.path.pop();
    }
    Ok(loader.images)
}

struct Loader<'a> {
    images: Images,
    /// Asset bytes not read yet.
    pending: Vec<Option<Vec<u8>>>,
    limits: &'a Limits,
    /// Page index, then child indices of the current node.
    path: Vec<usize>,
}

impl Loader<'_> {
    fn children(&mut self, children: &[Node]) -> Result<(), Error> {
        for (index, node) in children.iter().enumerate() {
            self.path.push(index);
            match node {
                Node::View(view) => self.children(&view.children)?,
                Node::Image(image) => self.image(image.asset)?,
                Node::Text(_) => {}
                Node::Table(table) => {
                    for (row_index, crate::ir::TableChild::Row(row)) in
                        table.children.iter().enumerate()
                    {
                        self.path.push(row_index);
                        for (cell_index, cell) in crate::table::row_cells(row).enumerate() {
                            self.path.push(cell_index);
                            self.children(&cell.children)?;
                            self.path.pop();
                        }
                        self.path.pop();
                    }
                }
            }
            self.path.pop();
        }
        Ok(())
    }

    fn image(&mut self, asset: u32) -> Result<(), Error> {
        let index = usize::try_from(asset).unwrap_or(usize::MAX);
        let (Some(slot), Some(target)) = (
            self.pending.get_mut(index),
            self.images.assets.get_mut(index),
        ) else {
            return Err(Error::new(
                ErrorCode::Internal,
                "asset index was not validated",
            ));
        };
        // A second reference reuses the asset read for the first one.
        let Some(bytes) = slot.take() else {
            return Ok(());
        };
        match read(bytes, self.limits) {
            Ok(image) => {
                *target = Some(image);
                Ok(())
            }
            Err(error) => Err(error.at(self.ir_path())),
        }
    }

    fn ir_path(&self) -> String {
        let mut indices = self.path.iter();
        let mut path = format!("pages[{}]", indices.next().copied().unwrap_or(0));
        for index in indices {
            path.push_str(&format!(".children[{index}]"));
        }
        path
    }
}

fn read(bytes: Vec<u8>, limits: &Limits) -> Result<ImageAsset, Error> {
    let format = Format::sniff(&bytes).ok_or_else(|| {
        Error::new(
            ErrorCode::UnsupportedImage,
            "the asset is not a PNG, JPEG, GIF or WebP image",
        )
    })?;
    let data = Data::from(bytes);
    // No `/Interpolate`: PDF/A forbids it, and viewers smooth images anyway.
    let pdf = match format {
        Format::Png => PdfImage::from_png(data, false),
        Format::Jpeg => PdfImage::from_jpeg(data, false),
        Format::Gif => PdfImage::from_gif(data, false),
        Format::Webp => PdfImage::from_webp(data, false),
    }
    .map_err(|message| {
        Error::new(
            ErrorCode::UnsupportedImage,
            format!("the {} image cannot be read: {message}", format.name()),
        )
    })?;
    let (width, height) = pdf.size();
    if width == 0 || height == 0 {
        return Err(Error::new(
            ErrorCode::UnsupportedImage,
            format!("the {} image has no pixels", format.name()),
        ));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > limits.max_image_pixels {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the image has {width} × {height} = {pixels} pixels, the limit is {}",
                limits.max_image_pixels
            ),
        ));
    }
    Ok(ImageAsset { pdf, width, height })
}
