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
use std::fmt::Write as _;
use std::sync::Arc;

pub(crate) use cache::{AssetCache, DEFAULT_MAX_BYTES};
pub(crate) use pdf::PdfAsset;
#[cfg(feature = "letterhead-redraw")]
pub(crate) use pdf::flatten;
pub(crate) use raster::{RasterImage, read_embedded as read_embedded_raster};
pub(crate) use svg::SvgImage;

use crate::buffers::Buffers;
use crate::cancel::CancelToken;
use std::borrow::Cow;

use crate::channel::Channel;
use crate::engine::FontSet;
use crate::error::{Error, ErrorCode};
use crate::ir::{Attachment, Document, Letterhead, Node};
use crate::limits::Limits;
use crate::parallel::Parallel;
use crate::text::{RunCache, TextContext};
use crate::warning::{Warning, WarningCode};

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

/// What reading the assets of a render needs besides the buffers.
pub(crate) struct LoadContext<'a> {
    pub(crate) cache: &'a AssetCache,
    /// The render's fonts, for SVG text.
    pub(crate) fonts: &'a FontSet,
    pub(crate) runs: &'a RunCache,
    /// Where the copy of a cached asset returns to.
    pub(crate) buffers: &'a Buffers,
    pub(crate) limits: &'a Limits,
    pub(crate) cancel: &'a CancelToken,
    pub(crate) parallel: Parallel<'a>,
    /// `UNSUPPORTED_SVG_FEATURE` becomes an `UNSUPPORTED_IMAGE` error.
    pub(crate) strict: bool,
}

impl LoadContext<'_> {
    /// The text context SVG text is shaped with.
    fn text_context(&self) -> TextContext<'_> {
        TextContext {
            fonts: self.fonts.registry(),
            runs: self.runs,
            limits: self.limits,
            cancel: self.cancel,
            progress: &crate::progress::NO_PROGRESS,
            hyphenation: None,
        }
    }
}

/// Takes the columnar channel's buffers (D-06), then reads every buffer a
/// node references, once per buffer; errors and the warnings of SVGs carry
/// the IR path of the first node that references the buffer.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for unknown formats and unreadable
/// files or unsupported SVG features in strict mode. Raster pixels and
/// letterhead parsing work count toward the render limits on every load,
/// including cache hits. Exceeding a limit returns [`ErrorCode::LimitExceeded`].
/// A buffer referenced as two kinds or a malformed channel returns
/// [`ErrorCode::InvalidDocument`].
pub(crate) fn load<'a>(
    document: &Document,
    mut buffers: Vec<Cow<'a, [u8]>>,
    context: &LoadContext<'_>,
) -> Result<(Assets<'a>, Vec<Warning>), Error> {
    let bytes = buffers
        .iter()
        .map(|buffer| buffer.len())
        .fold(0_usize, usize::saturating_add);
    let channel = Channel::take(document.channel.as_ref(), &mut buffers)?;
    let remaining_asset_bytes = context.limits.max_asset_bytes.saturating_sub(bytes);
    let remaining_image_pixels = context.limits.max_total_image_pixels;
    // The decoder validates the channel indices and keeps them distinct from
    // every asset reference. Empty buffers can still be real assets.
    let channel_slots = document.channel.as_ref().map_or(0, |channel| {
        [channel.text, channel.ends, channel.values]
            .into_iter()
            .flatten()
            .count()
    });
    if buffers.len() == channel_slots {
        return Ok((
            Assets {
                slots: Vec::new(),
                channel,
                remaining_asset_bytes,
                remaining_image_pixels,
            },
            Vec::new(),
        ));
    }
    let mut loader = Loader {
        assets: Assets {
            slots: buffers.iter().map(|_| None).collect(),
            channel,
            remaining_asset_bytes,
            remaining_image_pixels,
        },
        pending: buffers.into_iter().map(Some).collect(),
        context,
        warnings: Vec::new(),
        prefix: String::new(),
        path: Vec::new(),
        remaining_letterhead_work: context.limits.max_letterhead_parse_bytes,
        letterhead_pages: HashSet::new(),
        redraw: document.standards.first().map(|standard| standard.as_str()),
        pngs: Vec::new(),
        png_pixels: 0,
        #[cfg(not(target_arch = "wasm32"))]
        svgs: Vec::new(),
        #[cfg(not(target_arch = "wasm32"))]
        svg_bytes: 0,
    };
    let visited = loader.pages(document);
    // An earlier queued decode may fail before the traversal's own error.
    loader.flush_pngs()?;
    #[cfg(not(target_arch = "wasm32"))]
    loader.flush_svgs()?;
    visited?;
    for (index, attachment) in document.attachments.iter().enumerate() {
        loader.file(index, attachment)?;
    }
    Ok((loader.assets, loader.warnings))
}

/// A buffer not read yet; `None` once it is taken.
type Pending<'bytes> = Option<Cow<'bytes, [u8]>>;

/// One step of an IR path below the loader's `prefix`.
#[derive(Clone, Copy)]
enum Step {
    /// `.children[index]`
    Child(usize),
    /// `.columns[column].cells[row]`: a data table's own cell.
    ColumnCell { column: usize, row: usize },
}

struct Loader<'a, 'bytes> {
    assets: Assets<'bytes>,
    /// Buffers not read yet.
    pending: Vec<Pending<'bytes>>,
    context: &'a LoadContext<'a>,
    warnings: Vec<Warning>,
    /// IR path of the page or header or footer being read, for example
    /// `pages[0]` or `pages[0].footer`.
    prefix: String,
    /// Steps from `prefix` to the current node.
    path: Vec<Step>,
    remaining_letterhead_work: u64,
    letterhead_pages: HashSet<(u32, usize)>,
    /// The first standard of a document with one: its letterheads are
    /// drawn again instead of embedded (`flatten`), or refused without the
    /// `letterhead-redraw` feature.
    redraw: Option<&'static str>,
    pngs: Vec<PngJob>,
    png_pixels: u64,
    #[cfg(not(target_arch = "wasm32"))]
    svgs: Vec<SvgJob>,
    #[cfg(not(target_arch = "wasm32"))]
    svg_bytes: usize,
}

// Small images can cost less to decode than to schedule. Large images stay
// sequential to cap the per-render amount of concurrent decode work.
const MIN_BATCH_PNG_PIXELS: u64 = 4_096;
const MAX_BATCH_PNG_PIXELS: u64 = 2_000_000;
const MAX_BATCH_PNGS: usize = 24;
#[cfg(not(target_arch = "wasm32"))]
const MAX_BATCH_SVG_BYTES: usize = 256 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_BATCH_SVGS: usize = 8;

struct PngJob {
    slot: usize,
    path: String,
    header: raster::Header,
    source: Arc<Vec<u8>>,
    key: Option<cache::Key>,
}

#[cfg(not(target_arch = "wasm32"))]
struct SvgJob {
    slot: usize,
    path: String,
    source: Arc<Vec<u8>>,
    key: Option<cache::Key>,
}

impl<'bytes> Loader<'_, 'bytes> {
    fn pages(&mut self, document: &Document) -> Result<(), Error> {
        for (index, page) in document.pages.iter().enumerate() {
            for (path, letterhead) in page.letterheads(index) {
                self.letterhead(path, letterhead)?;
            }
            self.prefix = format!("pages[{index}]");
            self.children(&page.children)?;
            for (slot, node) in page.regions() {
                self.prefix = slot.path(index);
                self.node(node)?;
            }
        }
        Ok(())
    }

    fn children(&mut self, children: &[Node]) -> Result<(), Error> {
        for (index, node) in children.iter().enumerate() {
            self.path.push(Step::Child(index));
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
                    self.path.push(Step::Child(row_index));
                    for (cell_index, cell) in crate::table::row_cells(row).enumerate() {
                        self.path.push(Step::Child(cell_index));
                        self.children(&cell.children)?;
                        self.path.pop();
                    }
                    self.path.pop();
                }
                // A data table's own cells hold content like element cells.
                for (column, column_node) in table.columns.iter().enumerate() {
                    for (row, crate::ir::RowChild::Cell(cell)) in
                        column_node.cells.iter().enumerate()
                    {
                        self.path.push(Step::ColumnCell { column, row });
                        self.children(&cell.children)?;
                        self.path.pop();
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads a letterhead PDF; `path` is the letterhead's IR path, where
    /// read errors point.
    #[cfg(rentnerpdf_layout_viewer)]
    fn letterhead(&mut self, _path: String, _letterhead: &Letterhead) -> Result<(), Error> {
        Err(Error::new(
            ErrorCode::UnsupportedLetterhead,
            "letterhead PDFs are unsupported in layout preview",
        ))
    }

    /// Reads a letterhead PDF; `path` is the letterhead's IR path, where
    /// read errors point.
    #[cfg(not(rentnerpdf_layout_viewer))]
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
            if self.letterhead_pages.insert((letterhead.asset, page))
                && let Some(Asset::Pdf(pdf)) = self.assets.get(letterhead.asset).cloned()
            {
                let work = pdf
                    .content_work(
                        page,
                        self.remaining_letterhead_work,
                        self.context.limits.max_letterhead_parse_bytes,
                        self.redraw.is_none(),
                    )
                    .map_err(|error| error.at(&path))?;
                self.remaining_letterhead_work -= work;
                if let Some(standard) = self.redraw {
                    self.redraw(&pdf, page, standard)
                        .map_err(|error| error.at(&path))?;
                }
            }
            return Ok(());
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

    /// Counts what redrawing a letterhead page writes against the
    /// letterhead and image budgets; refuses pages whose content the
    /// redraw would lose.
    #[cfg(feature = "letterhead-redraw")]
    fn redraw(&mut self, pdf: &PdfAsset, page: usize, standard: &str) -> Result<(), Error> {
        let limits = self.context.limits;
        let (facts, pending) = pdf.redraw_facts(
            page,
            self.remaining_letterhead_work,
            limits.max_letterhead_parse_bytes,
        )?;
        self.remaining_letterhead_work -= facts.work;
        if let Some(problem) = facts.problem {
            return Err(problem.error(standard));
        }
        if facts.largest_image > limits.max_image_pixels {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "an image of the letterhead PDF has {} pixels, the limit is {}",
                    facts.largest_image, limits.max_image_pixels
                ),
            ));
        }
        raster::check_total_pixels(
            facts.pixels,
            self.assets.remaining_image_pixels,
            limits.max_total_image_pixels,
        )?;
        self.assets.remaining_image_pixels -= facts.pixels;
        if let Some(recording) = pending {
            self.context.cancel.check()?;
            recording.publish();
        }
        Ok(())
    }

    /// Without the `letterhead-redraw` feature (the WebAssembly module), a
    /// letterhead cannot be drawn again for a standard, and the PDF output
    /// refuses every embedded PDF page under PDF/A and PDF/UA.
    #[cfg(not(feature = "letterhead-redraw"))]
    fn redraw(&mut self, _pdf: &PdfAsset, _page: usize, standard: &str) -> Result<(), Error> {
        Err(Error::new(
            ErrorCode::UnsupportedLetterhead,
            format!(
                "{standard}: the WebAssembly engine cannot draw letterheads in documents with a                  standard; render this document with the native engine, which draws the                  letterhead again so the standard covers it"
            ),
        ))
    }

    /// Counts `pixels` against the render's image pixel budget.
    fn count_pixels(&mut self, pixels: u64) -> Result<(), Error> {
        raster::check_total_pixels(
            pixels,
            self.assets.remaining_image_pixels,
            self.context.limits.max_total_image_pixels,
        )
        .map_err(|error| error.at(self.ir_path()))?;
        self.assets.remaining_image_pixels -= pixels;
        Ok(())
    }

    /// The buffer of `slot` not read yet and the asset read from it.
    fn slot(&mut self, slot: usize) -> Result<(&mut Pending<'bytes>, &mut Option<Asset>), Error> {
        let (Some(pending), Some(target)) =
            (self.pending.get_mut(slot), self.assets.slots.get_mut(slot))
        else {
            return Err(Error::new(
                ErrorCode::Internal,
                "asset index was not validated",
            ));
        };
        Ok((pending, target))
    }

    /// Takes an attachment's bytes as they are; its buffer must not be
    /// used by a node or another attachment.
    fn file(&mut self, position: usize, attachment: &Attachment) -> Result<(), Error> {
        let index = attachment.asset;
        let slot = usize::try_from(index).unwrap_or(usize::MAX);
        let (pending, target) = self.slot(slot)?;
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
        *target = Some(Asset::File(Arc::new(bytes.into_owned())));
        Ok(())
    }

    fn asset(&mut self, index: u32, kind: Kind) -> Result<(), Error> {
        if kind != Kind::Raster {
            self.flush_pngs()?;
        }
        let slot = usize::try_from(index).unwrap_or(usize::MAX);
        #[cfg(not(target_arch = "wasm32"))]
        if kind != Kind::Svg || self.svgs.iter().any(|job| job.slot == slot) {
            self.flush_svgs()?;
        }
        let (pending, target) = self.slot(slot)?;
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
        let context = self.context;
        context.cancel.check()?;
        if kind == Kind::Raster {
            return self.raster(slot, bytes);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = if kind == Kind::Svg {
            let Some(bytes) = self.queue_svg(slot, bytes)? else {
                return Ok(());
            };
            bytes
        } else {
            bytes
        };
        let text = context.text_context();
        let read = |source: Arc<Vec<u8>>| match kind {
            Kind::Raster => Err(Error::new(ErrorCode::Internal, "missing raster header")),
            Kind::Svg => svg::read(&source, text, self.assets.remaining_image_pixels)
                .map(|svg| Asset::Svg(Arc::new(svg))),
            #[cfg(not(rentnerpdf_layout_viewer))]
            Kind::Pdf => pdf::read(
                source,
                self.remaining_letterhead_work,
                context.limits.max_letterhead_parse_bytes,
            )
            .map(|pdf| Asset::Pdf(Arc::new(pdf))),
            #[cfg(rentnerpdf_layout_viewer)]
            Kind::Pdf => Err(Error::new(
                ErrorCode::UnsupportedLetterhead,
                "letterhead PDFs are unsupported in layout preview",
            )),
            Kind::File => Ok(Asset::File(source)),
        };
        let asset = context
            .cache
            .load(
                kind,
                context.fonts.generation(),
                bytes,
                context.buffers,
                read,
            )
            .map_err(|error| error.at(self.ir_path()))?;
        match &asset {
            Asset::Svg(svg) if svg.warnings.is_empty() => self.count_pixels(svg.pixels)?,
            Asset::Svg(svg) => self.charge_svg(svg, &self.ir_path())?,
            Asset::Pdf(pdf) => {
                pdf::check_work(
                    pdf.parse_work(),
                    self.remaining_letterhead_work,
                    context.limits.max_letterhead_parse_bytes,
                )
                .map_err(|error| error.at(self.ir_path()))?;
                self.remaining_letterhead_work -= pdf.parse_work();
            }
            Asset::Raster(_) | Asset::File(_) => {}
        }
        if let Some(target) = self.assets.slots.get_mut(slot) {
            *target = Some(asset);
        }
        Ok(())
    }

    fn charge_svg(&mut self, svg: &SvgImage, path: &str) -> Result<(), Error> {
        self.count_pixels(svg.pixels)?;
        for message in &svg.warnings {
            if self.context.strict {
                return Err(Error::strict(
                    WarningCode::UnsupportedSvgFeature,
                    format!("the SVG uses a feature RentnerPDF does not draw: {message}"),
                )
                .at(path));
            }
            self.warnings
                .push(Warning::new(WarningCode::UnsupportedSvgFeature, message.clone()).at(path));
        }
        Ok(())
    }

    /// Vector-only documents have no raster pixel charge shared with earlier
    /// assets. An XML name cannot hide "image" or "text" in an entity.
    #[cfg(not(target_arch = "wasm32"))]
    fn queue_svg(
        &mut self,
        slot: usize,
        bytes: Cow<'bytes, [u8]>,
    ) -> Result<Option<Cow<'bytes, [u8]>>, Error> {
        let context = self.context;
        if !(1024..=MAX_BATCH_SVG_BYTES).contains(&bytes.len())
            || !context.parallel.is_enabled()
            || bytes.windows(5).any(|window| window == b"image")
            || bytes.windows(4).any(|window| window == b"text")
        {
            self.flush_svgs()?;
            return Ok(Some(bytes));
        }
        let key = context
            .cache
            .key(Kind::Svg, context.fonts.generation(), &bytes);
        if self.svgs.len() == MAX_BATCH_SVGS
            || self.svg_bytes + bytes.len() > MAX_BATCH_SVG_BYTES
            || key.is_some_and(|key| self.svgs.iter().any(|job| job.key == Some(key)))
        {
            self.flush_svgs()?;
        }
        if key.is_some_and(|key| context.cache.contains(key, &bytes)) {
            // Earlier insertions can evict a hit. Look it up again in order.
            self.flush_svgs()?;
            return Ok(Some(bytes));
        }
        self.svg_bytes += bytes.len();
        self.svgs.push(SvgJob {
            slot,
            path: self.ir_path(),
            source: cache::source(bytes),
            key,
        });
        Ok(None)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn flush_svgs(&mut self) -> Result<(), Error> {
        if self.svgs.is_empty() {
            return Ok(());
        }
        let context = self.context;
        let text = context.text_context().owned();
        let jobs = Arc::new(std::mem::take(&mut self.svgs));
        self.svg_bytes = 0;
        let results = context.parallel.map_expensive(&jobs, move |job| {
            let text = text.context();
            text.cancel.check()?;
            svg::read(&job.source, text, 0).map_err(|error| error.at(&job.path))
        });
        for (job, result) in jobs.iter().zip(results) {
            let asset = Asset::Svg(Arc::new(result?));
            let asset = match job.key {
                Some(key) => context.cache.insert(key, Arc::clone(&job.source), asset),
                None => asset,
            };
            if let Asset::Svg(svg) = &asset {
                self.charge_svg(svg, &job.path)?;
            }
            self.assets.slots[job.slot] = Some(asset);
        }
        Ok(())
    }

    fn raster(&mut self, slot: usize, bytes: Cow<'_, [u8]>) -> Result<(), Error> {
        let context = self.context;
        let cache = context.cache;
        let key = cache.key(Kind::Raster, 0, &bytes);
        if !self.pngs.is_empty()
            && key.is_some_and(|key| {
                cache.contains(key, &bytes)
                    || self
                        .pngs
                        .iter()
                        .any(|job| job.key == Some(key) && job.source.as_slice() == bytes.as_ref())
            })
        {
            // Earlier insertions can evict a hit or create a hit for an
            // identical pending source. Access the cache in traversal order.
            self.flush_pngs()?;
            context.cancel.check()?;
        }
        if self.pngs.is_empty()
            && let Some(Asset::Raster(image)) = key.and_then(|key| cache.find(key, &bytes))
        {
            let pixels = image
                .cached_pixels(context.limits.max_image_pixels)
                .map_err(|error| error.at(self.ir_path()))?;
            self.count_pixels(pixels)?;
            self.assets.slots[slot] = Some(Asset::Raster(image));
            context.buffers.give_back(bytes);
            return Ok(());
        }
        let header = raster::header(&bytes, context.limits.max_image_pixels)
            .map_err(|error| error.at(self.ir_path()))?;
        self.count_pixels(header.pixels)?;
        let batch = context.parallel.is_enabled()
            && (MIN_BATCH_PNG_PIXELS..=MAX_BATCH_PNG_PIXELS).contains(&header.pixels)
            && header.can_batch_png(&bytes);
        if !self.pngs.is_empty()
            && (!batch
                || self.pngs.len() == MAX_BATCH_PNGS
                || self.png_pixels + header.pixels > MAX_BATCH_PNG_PIXELS)
        {
            self.flush_pngs()?;
            context.cancel.check()?;
        }
        let source = cache::source(bytes);
        if batch {
            self.png_pixels += header.pixels;
            self.pngs.push(PngJob {
                slot,
                path: self.ir_path(),
                header,
                source,
                key,
            });
            return Ok(());
        }
        let image = raster::read(Arc::clone(&source), &header, context.limits)
            .map_err(|error| error.at(self.ir_path()))?;
        self.store_raster(slot, key, source, image);
        Ok(())
    }

    fn flush_pngs(&mut self) -> Result<(), Error> {
        if self.pngs.is_empty() {
            return Ok(());
        }
        let (cancel, limits) = (self.context.cancel.clone(), *self.context.limits);
        let jobs = Arc::new(std::mem::take(&mut self.pngs));
        self.png_pixels = 0;
        let results = self
            .context
            .parallel
            .map_expensive(&jobs, move |job: &PngJob| {
                cancel.check()?;
                raster::read(Arc::clone(&job.source), &job.header, &limits)
                    .map_err(|error| error.at(&job.path))
            });
        for (job, result) in jobs.iter().zip(results) {
            self.store_raster(job.slot, job.key, Arc::clone(&job.source), result?);
        }
        Ok(())
    }

    fn store_raster(
        &mut self,
        slot: usize,
        key: Option<cache::Key>,
        source: Arc<Vec<u8>>,
        image: RasterImage,
    ) {
        let asset = Asset::Raster(Arc::new(image));
        self.assets.slots[slot] = Some(match key {
            Some(key) => self.context.cache.insert(key, source, asset),
            None => asset,
        });
    }

    fn ir_path(&self) -> String {
        let mut path = self.prefix.clone();
        for step in &self.path {
            let _ = match *step {
                Step::Child(index) => write!(path, ".children[{index}]"),
                Step::ColumnCell { column, row } => {
                    write!(path, ".columns[{column}].cells[{row}]")
                }
            };
        }
        path
    }
}
