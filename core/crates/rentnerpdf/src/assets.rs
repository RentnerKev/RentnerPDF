//! The asset buffers of a render (D-06): what the nodes that reference them
//! by index need, read once per buffer through the engine's
//! content-addressed [`AssetCache`].
//!
//! - `raster`: PNG, JPEG, GIF and WebP images for image nodes.
//! - `svg`: SVG markup for SVG nodes, drawn as vectors.
//! - `pdf`: PDF files whose pages are letterheads behind page content.
//! - files: the bytes of attachments, embedded as they are (never cached).

mod cache;
mod pdf;
mod raster;
mod svg;

use std::collections::HashSet;
use std::sync::Arc;

pub(crate) use cache::{AssetCache, DEFAULT_MAX_BYTES};
pub(crate) use pdf::PdfAsset;
pub(crate) use raster::RasterImage;
pub(crate) use svg::{SvgFonts, SvgImage};

use crate::cancel::CancelToken;
use crate::channel::Channel;
use crate::engine::FontSet;
use crate::error::{Error, ErrorCode};
use crate::ir::{Attachment, Document, Letterhead, Node};
use crate::limits::Limits;

/// What a buffer is read as; the cache keeps the kinds apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Raster,
    Svg,
    Pdf,
    File,
}

impl Kind {
    /// Whether reading it depends on the engine's fonts: SVG text is laid
    /// out while the SVG is parsed.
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
pub(crate) struct Assets {
    slots: Vec<Option<Asset>>,
    channel: Channel,
}

impl Assets {
    /// The cells of the document's data-driven tables.
    pub(crate) fn channel(&self) -> &Channel {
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

/// Takes the columnar channel's buffers (D-06), then reads every buffer a
/// node references, once per buffer; errors carry the IR path of the first
/// node that references it.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for unknown formats and unreadable
/// files, [`ErrorCode::LimitExceeded`] beyond the limits (the render's
/// image pixels and letterhead parsing work included, counted the same with
/// and without the cache) and [`ErrorCode::InvalidDocument`] for a buffer
/// referenced as two kinds and a malformed channel.
pub(crate) fn load(
    document: &Document,
    mut buffers: Vec<Vec<u8>>,
    cache: &AssetCache,
    fonts: &FontSet,
    limits: &Limits,
    cancel: &CancelToken,
) -> Result<Assets, Error> {
    let channel = Channel::take(document.channel.as_ref(), &mut buffers)?;
    let mut loader = Loader {
        assets: Assets {
            slots: buffers.iter().map(|_| None).collect(),
            channel,
        },
        pending: buffers.into_iter().map(Some).collect(),
        cache,
        fonts,
        limits,
        cancel,
        prefix: String::new(),
        path: Vec::new(),
        pixels: 0,
        letterhead_work: 0,
        letterhead_assets: HashSet::new(),
        letterhead_pages: HashSet::new(),
    };
    for (index, page) in document.pages.iter().enumerate() {
        for (path, letterhead) in page.letterheads(index) {
            loader.letterhead(path, letterhead)?;
        }
        loader.prefix = format!("pages[{index}]");
        loader.children(&page.children)?;
        for (slot, node) in page.regions() {
            loader.prefix = slot.path(index);
            loader.node(node)?;
        }
    }
    for (index, attachment) in document.attachments.iter().enumerate() {
        loader.file(index, attachment)?;
    }
    Ok(loader.assets)
}

struct Loader<'a> {
    assets: Assets,
    /// Buffers not read yet.
    pending: Vec<Option<Vec<u8>>>,
    cache: &'a AssetCache,
    /// The render's fonts, for SVG text.
    fonts: &'a FontSet,
    limits: &'a Limits,
    cancel: &'a CancelToken,
    /// IR path of the page or header or footer being read, for example
    /// `pages[0]` or `pages[0].footer`.
    prefix: String,
    /// Child indices of the current node below `prefix`.
    path: Vec<usize>,
    /// Pixels of the render's images so far (`max_total_image_pixels`).
    pixels: u64,
    /// Parsing work of the render's letterheads so far
    /// (`max_letterhead_parse_bytes`): each file once, each page it embeds
    /// once.
    letterhead_work: u64,
    letterhead_assets: HashSet<u32>,
    letterhead_pages: HashSet<(u32, usize)>,
}

impl Loader<'_> {
    fn children(&mut self, children: &[Node]) -> Result<(), Error> {
        for (index, node) in children.iter().enumerate() {
            self.path.push(index);
            self.node(node)?;
            self.path.pop();
        }
        Ok(())
    }

    fn node(&mut self, node: &Node) -> Result<(), Error> {
        match node {
            Node::View(view) => self.children(&view.children)?,
            Node::Image(image) => self.asset(image.asset, Kind::Raster)?,
            Node::Svg(svg) => self.asset(svg.asset, Kind::Svg)?,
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
        Ok(())
    }

    /// Reads a letterhead PDF; `path` is the letterhead's IR path, where
    /// read errors point.
    fn letterhead(&mut self, path: String, letterhead: &Letterhead) -> Result<(), Error> {
        self.prefix.clone_from(&path);
        self.path.clear();
        self.asset(letterhead.asset, Kind::Pdf)?;
        let requested = letterhead.page.unwrap_or(0);
        let count = self
            .assets
            .pdf(letterhead.asset)
            .map_or(0, |pdf| pdf.pages.len());
        if let Ok(page) = usize::try_from(requested)
            && page < count
        {
            return self.letterhead_work(&path, letterhead.asset, page);
        }
        Err(Error::new(
            ErrorCode::InvalidDocument,
            format!(
                "the letterhead PDF has {count} page{}; page {requested} (from 0) does not exist",
                if count == 1 { "" } else { "s" }
            ),
        )
        .at(format!("{path}.page")))
    }

    /// Counts a letterhead's parsing work against the render's budget: the
    /// file's once, the embedded page's once.
    fn letterhead_work(&mut self, path: &str, asset: u32, page: usize) -> Result<(), Error> {
        let Some(pdf) = self.assets.pdf(asset) else {
            return Ok(());
        };
        let mut work = 0_u64;
        if !self.letterhead_assets.contains(&asset) {
            work = work.saturating_add(pdf.parse_work);
        }
        if !self.letterhead_pages.contains(&(asset, page)) {
            let content = pdf
                .content_work(page, self.limits)
                .map_err(|error| error.at(path))?;
            work = work.saturating_add(content);
        }
        self.letterhead_assets.insert(asset);
        self.letterhead_pages.insert((asset, page));
        self.letterhead_work = self.letterhead_work.saturating_add(work);
        let limit = self.limits.max_letterhead_parse_bytes;
        if self.letterhead_work > limit {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "the letterhead PDFs of the document need {} bytes of parsing work, the limit is {limit}",
                    self.letterhead_work
                ),
            )
            .at(path));
        }
        Ok(())
    }

    /// Counts `pixels` against the render's image pixel budget.
    fn count_pixels(&mut self, pixels: u64) -> Result<(), Error> {
        self.pixels = self.pixels.saturating_add(pixels);
        let limit = self.limits.max_total_image_pixels;
        if self.pixels > limit {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "the images of the document have {} pixels together, the limit is {limit}",
                    self.pixels
                ),
            )
            .at(self.ir_path()));
        }
        Ok(())
    }

    /// Takes an attachment's bytes as they are; its buffer must not be
    /// used by a node or another attachment.
    fn file(&mut self, position: usize, attachment: &Attachment) -> Result<(), Error> {
        let index = attachment.asset;
        let slot = usize::try_from(index).unwrap_or(usize::MAX);
        let (Some(pending), Some(target)) =
            (self.pending.get_mut(slot), self.assets.slots.get_mut(slot))
        else {
            return Err(Error::new(
                ErrorCode::Internal,
                "asset index was not validated",
            ));
        };
        let Some(bytes) = pending.take() else {
            let user = target
                .as_ref()
                .map_or("an attachment", |asset| asset.kind().noun());
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "asset {index} is already used as {user}; an attachment needs a buffer of its own"
                ),
            )
            .at(format!("attachments[{position}].asset")));
        };
        *target = Some(Asset::File(Arc::new(bytes)));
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
        self.cancel.check()?;
        // The pixel budget counts the header before anything is decoded,
        // also when the cache holds the image already.
        let mut declared = 0;
        if kind == Kind::Raster
            && let Some((width, height)) = raster::header_size(&bytes)
        {
            raster::check_pixels(width, height, self.limits)
                .map_err(|error| error.at(self.ir_path()))?;
            declared = width.saturating_mul(height);
            self.count_pixels(declared)?;
        }
        let (cache, fonts, limits) = (self.cache, self.fonts, self.limits);
        let read = |source: Arc<Vec<u8>>| match kind {
            Kind::Raster => {
                raster::read(source, limits).map(|image| Asset::Raster(Arc::new(image)))
            }
            Kind::Svg => {
                svg::read(&source, fonts.svg(), limits).map(|svg| Asset::Svg(Arc::new(svg)))
            }
            Kind::Pdf => pdf::read(source, limits).map(|pdf| Asset::Pdf(Arc::new(pdf))),
            Kind::File => Ok(Asset::File(source)),
        };
        let asset = cache
            .load(kind, fonts.generation(), bytes, read)
            .map_err(|error| error.at(self.ir_path()))?;
        // GIF frames can be larger than the header says; SVGs count the
        // images inside.
        let extra = match &asset {
            Asset::Raster(image) => (u64::from(image.width) * u64::from(image.height))
                .saturating_sub(declared),
            Asset::Svg(svg) => svg.pixels,
            Asset::Pdf(_) | Asset::File(_) => 0,
        };
        if let Some(target) = self.assets.slots.get_mut(slot) {
            *target = Some(asset);
        }
        if extra > 0 {
            self.count_pixels(extra)?;
        }
        Ok(())
    }

    fn ir_path(&self) -> String {
        let mut path = self.prefix.clone();
        for index in &self.path {
            path.push_str(&format!(".children[{index}]"));
        }
        path
    }
}
