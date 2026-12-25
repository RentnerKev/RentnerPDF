//! The asset buffers of a render (D-06): what the nodes that reference them
//! by index need, read once per buffer through the engine's
//! content-addressed [`AssetCache`].
//!
//! - `raster`: PNG, JPEG, GIF and WebP images for image nodes.
//! - `svg`: SVG markup for SVG nodes, drawn as vectors.
//! - `pdf`: PDF files whose pages are letterheads behind page content.
//! - files: the bytes of attachments, embedded as they are (never cached).

mod cache;
mod load;
mod pdf;
mod raster;
mod svg;

use std::sync::Arc;

pub(crate) use cache::{AssetCache, DEFAULT_MAX_BYTES};
pub(crate) use load::{LoadContext, load};
pub(crate) use pdf::PdfAsset;
#[cfg(feature = "letterhead-redraw")]
pub(crate) use pdf::flatten;
pub(crate) use raster::{RasterImage, read_embedded as read_embedded_raster};
pub(crate) use svg::SvgImage;

use crate::channel::Channel;

/// What a buffer is read as; the cache keeps the kinds apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    Raster,
    Svg,
    Pdf,
    File,
}

impl Kind {
    /// Whether reading it depends on the engine's fonts: SVG text is
    /// shaped while the SVG is converted.
    pub(crate) fn uses_fonts(self) -> bool {
        self == Self::Svg
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Raster => "an image",
            Self::Svg => "an SVG",
            Self::Pdf => "a letterhead PDF",
            Self::File => "an attachment",
        }
    }
}

/// A read asset; clones share it.
#[derive(Clone)]
pub(crate) enum Asset {
    Raster(Arc<RasterImage>),
    Svg(Arc<SvgImage>),
    Pdf(Arc<PdfAsset>),
    File(Arc<Vec<u8>>),
}

impl Asset {
    fn kind(&self) -> Kind {
        match self {
            Self::Raster(_) => Kind::Raster,
            Self::Svg(_) => Kind::Svg,
            Self::Pdf(_) => Kind::Pdf,
            Self::File(_) => Kind::File,
        }
    }

    /// Approximate memory the asset holds, including its source bytes.
    fn cost(&self) -> usize {
        match self {
            Self::Raster(image) => image.cost,
            Self::Svg(svg) => svg.cost,
            Self::Pdf(pdf) => pdf.cost,
            Self::File(bytes) => bytes.len(),
        }
    }
}

/// The assets of one render by buffer index; `None` for buffers that no
/// node references. The columnar channel's buffers are taken out first.
#[derive(Default)]
pub(crate) struct Assets<'a> {
    slots: Vec<Option<Asset>>,
    channel: Channel<'a>,
    pub(crate) remaining_asset_bytes: usize,
    pub(crate) remaining_image_pixels: u64,
}

impl<'a> Assets<'a> {
    #[cfg(feature = "viewer")]
    pub(crate) fn retain_preview_images(&mut self) {
        self.channel = Channel::default();
        for slot in &mut self.slots {
            if matches!(slot, Some(Asset::File(_) | Asset::Pdf(_))) {
                *slot = None;
            }
        }
    }

    /// The cells of the document's data-driven tables.
    pub(crate) fn channel(&self) -> &Channel<'a> {
        &self.channel
    }

    fn get(&self, index: u32) -> Option<&Asset> {
        self.slots.get(usize::try_from(index).ok()?)?.as_ref()
    }

    pub(crate) fn raster(&self, index: u32) -> Option<&RasterImage> {
        match self.get(index)? {
            Asset::Raster(image) => Some(image),
            Asset::Svg(_) | Asset::Pdf(_) | Asset::File(_) => None,
        }
    }

    pub(crate) fn svg(&self, index: u32) -> Option<&SvgImage> {
        match self.get(index)? {
            Asset::Svg(svg) => Some(svg),
            Asset::Raster(_) | Asset::Pdf(_) | Asset::File(_) => None,
        }
    }

    pub(crate) fn svgs(&self) -> impl Iterator<Item = (u32, &SvgImage)> {
        self.slots.iter().enumerate().filter_map(|(index, asset)| {
            let Asset::Svg(svg) = asset.as_ref()? else {
                return None;
            };
            Some((u32::try_from(index).ok()?, svg.as_ref()))
        })
    }

    pub(crate) fn pdf(&self, index: u32) -> Option<&PdfAsset> {
        match self.get(index)? {
            Asset::Pdf(pdf) => Some(pdf),
            Asset::Raster(_) | Asset::Svg(_) | Asset::File(_) => None,
        }
    }

    /// The bytes of an attachment.
    pub(crate) fn file(&self, index: u32) -> Option<&Arc<Vec<u8>>> {
        match self.get(index)? {
            Asset::File(bytes) => Some(bytes),
            Asset::Raster(_) | Asset::Svg(_) | Asset::Pdf(_) => None,
        }
    }
}
