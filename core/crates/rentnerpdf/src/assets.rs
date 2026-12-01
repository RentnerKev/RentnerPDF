//! The asset buffers of a render (D-06): what the nodes that reference them
//! by index need, read once per buffer through the engine's
//! content-addressed [`AssetCache`].
//!
//! - `raster`: PNG, JPEG, GIF and WebP images for image nodes.
//! - `svg`: SVG markup for SVG nodes, drawn as vectors.

mod cache;
mod raster;
mod svg;

use std::sync::Arc;

pub(crate) use cache::{AssetCache, DEFAULT_MAX_BYTES};
pub(crate) use raster::RasterImage;
pub(crate) use svg::{SvgFonts, SvgImage};

use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node};
use crate::limits::Limits;
use crate::text::FontRegistry;

/// What a buffer is read as; the cache keeps the kinds apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Raster,
    Svg,
}

impl Kind {
    fn noun(self) -> &'static str {
        match self {
            Self::Raster => "an image",
            Self::Svg => "an SVG",
        }
    }
}

/// A read asset; clones share it.
#[derive(Clone)]
pub(crate) enum Asset {
    Raster(Arc<RasterImage>),
    Svg(Arc<SvgImage>),
}

impl Asset {
    fn kind(&self) -> Kind {
        match self {
            Self::Raster(_) => Kind::Raster,
            Self::Svg(_) => Kind::Svg,
        }
    }

    /// Approximate memory the asset holds, including its source bytes.
    fn cost(&self) -> usize {
        match self {
            Self::Raster(image) => image.cost,
            Self::Svg(svg) => svg.cost,
        }
    }
}

/// The assets of one render by buffer index; `None` for buffers that no
/// node references.
#[derive(Default)]
pub(crate) struct Assets {
    slots: Vec<Option<Asset>>,
}

impl Assets {
    fn get(&self, index: u32) -> Option<&Asset> {
        self.slots.get(usize::try_from(index).ok()?)?.as_ref()
    }

    pub(crate) fn raster(&self, index: u32) -> Option<&RasterImage> {
        match self.get(index)? {
            Asset::Raster(image) => Some(image),
            Asset::Svg(_) => None,
        }
    }

    pub(crate) fn svg(&self, index: u32) -> Option<&SvgImage> {
        match self.get(index)? {
            Asset::Svg(svg) => Some(svg),
            Asset::Raster(_) => None,
        }
    }
}

/// Reads every buffer a node references, once per buffer; errors carry the
/// IR path of the first node that references it.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for unknown formats and unreadable
/// files, [`ErrorCode::LimitExceeded`] beyond the limits and
/// [`ErrorCode::InvalidDocument`] for a buffer referenced as two kinds.
pub(crate) fn load(
    document: &Document,
    buffers: Vec<Vec<u8>>,
    cache: &AssetCache,
    fonts: &FontRegistry,
    limits: &Limits,
) -> Result<Assets, Error> {
    let mut loader = Loader {
        assets: Assets {
            slots: buffers.iter().map(|_| None).collect(),
        },
        pending: buffers.into_iter().map(Some).collect(),
        cache,
        fonts,
        limits,
        path: Vec::new(),
    };
    for (index, page) in document.pages.iter().enumerate() {
        loader.path.push(index);
        loader.children(&page.children)?;
        loader.path.pop();
    }
    Ok(loader.assets)
}

struct Loader<'a> {
    assets: Assets,
    /// Buffers not read yet.
    pending: Vec<Option<Vec<u8>>>,
    cache: &'a AssetCache,
    fonts: &'a FontRegistry,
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
                Node::Image(image) => self.asset(image.asset, Kind::Raster)?,
                Node::Svg(svg) => self.asset(svg.asset, Kind::Svg)?,
                Node::Text(_) => {}
            }
            self.path.pop();
        }
        Ok(())
    }

    fn asset(&mut self, index: u32, kind: Kind) -> Result<(), Error> {
        let slot = usize::try_from(index).unwrap_or(usize::MAX);
        let (Some(pending), Some(target)) =
            (self.pending.get_mut(slot), self.assets.slots.get_mut(slot))
        else {
            return Err(Error::new(
                ErrorCode::Internal,
                "asset index was not validated",
            ));
        };
        // A second reference reuses the asset read for the first one.
        let Some(bytes) = pending.take() else {
            return match target {
                Some(asset) if asset.kind() != kind => Err(Error::new(
                    ErrorCode::InvalidDocument,
                    format!(
                        "asset {index} is already used as {}; it cannot also be {}",
                        asset.kind().noun(),
                        kind.noun()
                    ),
                )
                .at(format!("{}.asset", self.ir_path()))),
                _ => Ok(()),
            };
        };
        let (cache, fonts, limits) = (self.cache, self.fonts, self.limits);
        let read = |source: Arc<Vec<u8>>| match kind {
            Kind::Raster => {
                raster::read(source, limits).map(|image| Asset::Raster(Arc::new(image)))
            }
            Kind::Svg => svg::read(&source, cache.svg_fonts(fonts), limits)
                .map(|svg| Asset::Svg(Arc::new(svg))),
        };
        match self.cache.load(kind, bytes, read) {
            Ok(asset) => {
                *target = Some(asset);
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
