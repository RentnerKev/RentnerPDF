//! Paint the engine's display pages with the viewer's raster operations.

mod content;
mod gradient;
mod groups;
mod shadow;
mod svg;
mod tiles;

use std::borrow::Cow;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::assets::{Assets, RasterImage};
use crate::display::{
    DisplayItem, DisplayPage, Fill, GlyphRunRef, LineCap, LineJoin, LinkTarget, OutlineEntry,
    Position, VectorPath,
};
use crate::geometry::{Affine, BezPath, Cap, Join, Rect, Shape};
use crate::hash::FxHashMap;
use crate::interpreter::{BlendMode, ClipPath, FillRule};
use crate::ir::InitialView;
use crate::notes;
use crate::pdf::image::ViewerPixels;
use crate::pdf::text::{Font as PdfFont, GlyphOutlines, OutlineBuilder, has_color_glyph};
use crate::text::{FontInstance, FontRegistry, ShapedGlyph};
use crate::{
    CacheOptions, Engine, EngineOptions, ErrorCode, FontFallbackRule, FontSet, InputFormat, Limits,
    RenderInput,
};

use super::canvas::Canvas;
use super::{Error, Frame, MAX_FILE_BYTES, MAX_PIXELS, check_render, raster_size};

pub(super) const MAX_LAYOUT_INPUT_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_LAYOUT_BUFFERS: usize = 4096;
const MAX_DISPLAY_BYTES: usize = 64 * 1024 * 1024;
const MAX_DECODED_IMAGE_CACHE_BYTES: usize = 32 * 1024 * 1024;
const MAX_CACHED_GLYPHS: usize = 2048;

#[derive(Default)]
struct DecodedImageCache {
    bytes: usize,
    entries: FxHashMap<u32, Arc<ViewerPixels>>,
}

/// A paginated RentnerPDF JSON layout. Its display pages and resources are
/// reused across renders at different scales.
pub struct LayoutDocument {
    pages: Vec<DisplayPage>,
    fonts: FontSet,
    assets: Assets<'static>,
    decoded_images: Mutex<DecodedImageCache>,
    anchors: FxHashMap<String, Position>,
    outline: Vec<OutlineEntry>,
    initial_view: InitialView,
}

/// The fonts of a layout, like the options of an engine.
#[derive(Default)]
pub struct LayoutFonts {
    /// Font files; the first one's family is the default family.
    pub fonts: Vec<Vec<u8>>,
    /// Font files for families that `fonts` does not define.
    pub default_fonts: Vec<Vec<u8>>,
    pub fallback: Vec<FontFallbackRule>,
}

impl LayoutDocument {
    /// Lay out UTF-8 RentnerPDF JSON with default font files and ordered asset buffers.
    pub fn open(
        json: Vec<u8>,
        default_fonts: Vec<Vec<u8>>,
        assets: Vec<Vec<u8>>,
    ) -> Result<Self, Error> {
        let fonts = LayoutFonts {
            default_fonts,
            ..LayoutFonts::default()
        };
        Self::open_with_fonts(json, fonts, assets)
    }

    /// Lay out UTF-8 RentnerPDF JSON with the fonts of an engine and ordered
    /// asset buffers.
    pub fn open_with_fonts(
        json: Vec<u8>,
        fonts: LayoutFonts,
        assets: Vec<Vec<u8>>,
    ) -> Result<Self, Error> {
        let buffers = || {
            fonts
                .fonts
                .iter()
                .chain(&fonts.default_fonts)
                .chain(&assets)
        };
        let total_bytes =
            buffers().fold(json.len(), |sum, buffer| sum.saturating_add(buffer.len()));
        if json.len() > MAX_LAYOUT_INPUT_BYTES
            || total_bytes > MAX_FILE_BYTES
            || buffers().count() > MAX_LAYOUT_BUFFERS
        {
            return Err(Error::Limit);
        }
        let engine = Engine::new(EngineOptions {
            fonts: fonts.fonts,
            default_fonts: fonts.default_fonts,
            font_fallback: fonts.fallback,
            limits: Limits {
                max_input_bytes: MAX_LAYOUT_INPUT_BYTES,
                max_asset_bytes: MAX_FILE_BYTES,
                max_pages: 1000,
                max_nodes: 100_000,
                max_image_pixels: MAX_PIXELS as u64,
                max_total_image_pixels: 2 * MAX_PIXELS as u64,
                ..Limits::default()
            },
            cache: CacheOptions {
                max_image_bytes: 0,
                ..CacheOptions::default()
            },
            ..EngineOptions::default()
        })
        .map_err(engine_error)?;
        let fonts = engine.fonts();
        let input = RenderInput::owned(json, InputFormat::Json).with_fonts(fonts.clone());
        let assets = assets.into_iter().map(Cow::Owned).collect();
        engine
            .with_layout(
                input,
                assets,
                crate::layout::Purpose::Viewer,
                &crate::progress::NO_PROGRESS,
                |mut layout, text, _, mut assets, mut document, _| {
                    if !document.form_fields.is_empty() {
                        return Ok(Err(Error::UnsupportedContent));
                    }
                    let initial_view = document.initial_view.take().unwrap_or_default();
                    drop(document);
                    let mut pages = Vec::with_capacity(layout.page_count());
                    let mut remaining = MAX_DISPLAY_BYTES;
                    let anchors: FxHashMap<_, _> = std::mem::take(&mut layout.anchors)
                        .into_iter()
                        .map(|anchor| (anchor.name, anchor.position))
                        .collect();
                    for name in anchors.keys() {
                        remaining = remaining
                            .checked_sub(name.capacity() + size_of::<(String, Position)>())
                            .ok_or_else(display_limit)?;
                    }
                    let outline = std::mem::take(&mut layout.outline);
                    for entry in &outline {
                        remaining = remaining
                            .checked_sub(entry.title.capacity() + size_of::<OutlineEntry>())
                            .ok_or_else(display_limit)?;
                    }
                    layout.paint_with(text, |_, page| {
                        page.marks = Vec::new();
                        for link in &mut page.links {
                            link.alt = None;
                        }
                        for item in &mut page.items {
                            match item {
                                DisplayItem::Image(image) => image.path = String::new(),
                                DisplayItem::Tiles(tiles) => tiles.image.path = String::new(),
                                DisplayItem::PdfPage(pdf) => pdf.path = String::new(),
                                _ => {}
                            }
                        }
                        let icons = page.notes.iter().flat_map(notes::icon_items);
                        page.items.extend(icons);
                        page.items.shrink_to_fit();
                        page.links.shrink_to_fit();
                        let bytes = page
                            .glyphs
                            .prepare_for_preview()
                            .saturating_add(item_bytes(page))
                            .saturating_add(note_bytes(page));
                        remaining = remaining.checked_sub(bytes).ok_or_else(display_limit)?;
                        pages.push(std::mem::take(page));
                        Ok(())
                    })?;
                    assets.retain_preview_images();
                    Ok(Ok(Self {
                        pages,
                        fonts,
                        assets,
                        decoded_images: Mutex::new(DecodedImageCache::default()),
                        anchors,
                        outline,
                        initial_view,
                    }))
                },
            )
            .map_err(engine_error)?
    }

    /// How the document asks a reader to open it.
    pub fn initial_view(&self) -> &InitialView {
        &self.initial_view
    }

    /// Number of physical pages after pagination.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Dimensions of a zero-based page in PDF points.
    pub fn page_size(&self, index: usize) -> Option<(f64, f64)> {
        let page = self.pages.get(index)?;
        Some((f64::from(page.width), f64::from(page.height)))
    }

    /// Rasterize a zero-based display page at `scale` pixels per point.
    pub fn render_page(
        &self,
        index: usize,
        scale: f64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Frame, Error> {
        check_render(scale, cancel)?;
        let page = self.pages.get(index).ok_or(Error::PageNotFound)?;
        let size = (f64::from(page.width), f64::from(page.height));
        let (width, height, pixels) = raster_size(size, scale).map_err(|error| match error {
            Error::InvalidPdf => Error::InvalidLayout,
            error => error,
        })?;
        let mut painter = Painter {
            canvas: Canvas::new(width, height, pixels, [255; 4], false, cancel)?,
            fonts: self.fonts.registry(),
            assets: &self.assets,
            decoded_images: &self.decoded_images,
            font_slots: FxHashMap::default(),
            glyph_cache: FxHashMap::default(),
        };
        painter.page(page, Affine::scale(scale))?;
        Ok(Frame {
            width: width as u32,
            height: height as u32,
            rgba: painter.canvas.finish()?,
        })
    }
}

fn display_limit() -> crate::Error {
    crate::Error::new(
        ErrorCode::LimitExceeded,
        "layout preview display limit exceeded",
    )
}

fn engine_error(error: crate::Error) -> Error {
    match error.code() {
        ErrorCode::LimitExceeded => Error::Limit,
        ErrorCode::Aborted => Error::Cancelled,
        ErrorCode::UnsupportedLetterhead => Error::UnsupportedContent,
        ErrorCode::FontNotFound => Error::FontNotFound,
        ErrorCode::UnsupportedFont => Error::UnsupportedFont,
        _ => Error::InvalidLayout,
    }
}

/// The texts, which a page of the viewer has copies of.
fn note_bytes(page: &DisplayPage) -> usize {
    let texts = page.notes.iter().map(|area| area.note.text.len());
    texts.fold(0, usize::saturating_add)
}

fn item_bytes(page: &DisplayPage) -> usize {
    use crate::display::{
        FilledPath, GradientPath, ImageItem, LinkArea, PdfPageItem, Segment, ShadowItem, Stop,
        StrokedPath, TiledImage,
    };

    let path_bytes = |path: &VectorPath| {
        path.segments
            .capacity()
            .saturating_mul(size_of::<Segment>())
    };
    let items = page.items.iter().map(|item| match item {
        DisplayItem::Path(item) => size_of::<FilledPath>().saturating_add(path_bytes(&item.path)),
        // Shared gradients count for every box, too.
        DisplayItem::Gradient(item) => size_of::<GradientPath>()
            .saturating_add(path_bytes(&item.path))
            .saturating_add(item.gradient.stops.len().saturating_mul(size_of::<Stop>())),
        DisplayItem::Shadow(item) => size_of::<ShadowItem>().saturating_add(path_bytes(&item.area)),
        DisplayItem::Stroke(item) => size_of::<StrokedPath>()
            .saturating_add(path_bytes(&item.path))
            .saturating_add(item.dash.as_ref().map_or(0, |(dashes, _)| {
                dashes.capacity().saturating_mul(size_of::<f32>())
            })),
        DisplayItem::PushClip(path) => path_bytes(path),
        DisplayItem::Image(item) => size_of::<ImageItem>().saturating_add(item.path.capacity()),
        DisplayItem::Tiles(item) => {
            size_of::<TiledImage>().saturating_add(item.image.path.capacity())
        }
        DisplayItem::PdfPage(item) => size_of::<PdfPageItem>().saturating_add(item.path.capacity()),
        _ => 0,
    });
    let remaining = items.fold(
        page.items
            .capacity()
            .saturating_mul(size_of::<DisplayItem>()),
        usize::saturating_add,
    );
    page.links.iter().fold(
        remaining.saturating_add(page.links.capacity().saturating_mul(size_of::<LinkArea>())),
        |bytes, link| {
            bytes.saturating_add(match &link.target {
                LinkTarget::Uri(value) | LinkTarget::Anchor(value) => value.len(),
            })
        },
    )
}

struct CachedFont {
    slot: u32,
    font: PdfFont,
    has_color_tables: bool,
}

struct Painter<'a> {
    canvas: Canvas<'a>,
    fonts: &'a FontRegistry,
    assets: &'a Assets<'static>,
    decoded_images: &'a Mutex<DecodedImageCache>,
    font_slots: FxHashMap<FontInstance, CachedFont>,
    glyph_cache: FxHashMap<(u32, u32), Option<BezPath>>,
}

impl Painter<'_> {
    fn page(&mut self, page: &DisplayPage, mut transform: Affine) -> Result<(), Error> {
        let mut group_areas = self.group_areas(page, transform)?.into_iter();
        let mut outer_transforms = Vec::new();
        for item in &page.items {
            self.canvas.charge(1)?;
            match item {
                DisplayItem::Rect(item) => {
                    let rect = rectangle(item.x, item.y, item.width, item.height);
                    self.canvas
                        .fill_rect(rect, transform, rgba(item.fill), BlendMode::Normal)?;
                }
                DisplayItem::Glyphs(run) => self.glyph_run(page.glyphs.get(run), transform)?,
                DisplayItem::Path(item) => {
                    if let Some(path) = crate::output::vector_path(&item.path) {
                        self.canvas.fill(
                            &path,
                            transform,
                            fill_rule(item.rule),
                            rgba(item.fill),
                            BlendMode::Normal,
                        )?;
                    }
                }
                DisplayItem::Gradient(item) => self.gradient(item, transform)?,
                DisplayItem::Shadow(item) => self.shadow(item, transform)?,
                DisplayItem::Stroke(item) => {
                    if let Some(path) = crate::output::vector_path(&item.path) {
                        let (dashes, dash_offset) = match &item.dash {
                            Some((array, offset)) => (array.as_slice(), *offset),
                            None => (&[][..], 0.0),
                        };
                        self.canvas.stroke_raw(
                            &path,
                            transform,
                            item.width,
                            line_cap(item.cap),
                            Join::Miter,
                            4.0,
                            dash_offset,
                            dashes,
                            rgba(item.fill),
                            BlendMode::Normal,
                        )?;
                    }
                }
                DisplayItem::Image(item) => self.image(item, transform)?,
                DisplayItem::Tiles(item) => self.tiles(item, transform)?,
                DisplayItem::PdfPage(_) => return Err(Error::UnsupportedContent),
                DisplayItem::PushClip(path) => self.clip(path, FillRule::NonZero, transform)?,
                DisplayItem::PopClip => self.canvas.remove_clip()?,
                DisplayItem::PushOpacity(opacity) => {
                    let area = group_areas.next().ok_or(Error::InvalidLayout)?;
                    self.canvas.open_opacity_group_in(*opacity, area)?;
                }
                DisplayItem::PopOpacity => self.canvas.close_group()?,
                DisplayItem::PushTransform(matrix) => {
                    outer_transforms.push(transform);
                    transform *= (*matrix).into();
                }
                DisplayItem::PopTransform => {
                    transform = outer_transforms.pop().ok_or(Error::InvalidLayout)?;
                }
            }
        }
        Ok(())
    }

    fn image(&mut self, item: &crate::display::ImageItem, transform: Affine) -> Result<(), Error> {
        if item.width <= 0.0 || item.height <= 0.0 {
            return Ok(());
        }
        if let Some(clip) = &item.clip {
            let clip_rect = rectangle(clip.x, clip.y, clip.width, clip.height);
            if let Some(rect) = axis_aligned_transformed_rect(clip_rect, transform) {
                self.canvas.clip_rect(rect)?;
            } else {
                self.canvas.clip(&ClipPath {
                    path: transform * clip_rect.to_path(0.0),
                    fill: FillRule::NonZero,
                })?;
            }
        }
        let transform = transform * Affine::translate((f64::from(item.x), f64::from(item.y)));
        if let Some(image) = self.assets.raster(item.asset) {
            self.cached_bitmap(item.asset, image, item.width, item.height, transform)?;
        } else if let Some(image) = self.assets.svg(item.asset) {
            self.svg(image, item.width, item.height, transform)?;
        } else {
            return Err(Error::InvalidLayout);
        }
        if item.clip.is_some() {
            self.canvas.remove_clip()?;
        }
        Ok(())
    }

    fn cached_bitmap(
        &mut self,
        asset: u32,
        image: &RasterImage,
        width: f32,
        height: f32,
        transform: Affine,
    ) -> Result<(), Error> {
        let cached = self
            .decoded_images
            .lock()
            .ok()
            .and_then(|cache| cache.entries.get(&asset).cloned());
        let pixels = match cached {
            Some(pixels) => pixels,
            None => {
                let decoded = Arc::new(image.pdf.viewer_pixels()?);
                let size = decoded.byte_len();
                if size <= MAX_DECODED_IMAGE_CACHE_BYTES
                    && let Ok(mut cache) = self.decoded_images.lock()
                    && cache.bytes.saturating_add(size) <= MAX_DECODED_IMAGE_CACHE_BYTES
                {
                    cache.bytes = cache.bytes.saturating_add(size);
                    cache.entries.insert(asset, Arc::clone(&decoded));
                }
                decoded
            }
        };
        let (img_w, img_h) = image.pdf.size();
        self.canvas.draw_viewer_pixels(
            &pixels,
            img_w,
            img_h,
            rectangle(0.0, 0.0, width, height),
            transform,
        )
    }

    fn bitmap(
        &mut self,
        image: &RasterImage,
        width: f32,
        height: f32,
        transform: Affine,
    ) -> Result<(), Error> {
        self.canvas
            .draw_bitmap(&image.pdf, rectangle(0.0, 0.0, width, height), transform)
    }

    fn clip(&mut self, path: &VectorPath, fill: FillRule, transform: Affine) -> Result<(), Error> {
        self.canvas.clip(&ClipPath {
            path: transform * crate::output::vector_path(path).unwrap_or_default(),
            fill,
        })
    }

    fn glyph_run(&mut self, run: GlyphRunRef<'_>, transform: Affine) -> Result<(), Error> {
        let transform = groups::run_transform(&run, transform);
        let mut fill = rgba(run.fill);
        if fill[3] == 0 {
            return Ok(());
        }
        let path = self.glyphs(run.font, run.glyphs, (run.x, run.baseline), run.size)?;
        let bold = run.synthesis.weight();
        let grouped = bold && fill[3] < 255;
        if grouped {
            self.canvas.open_opacity_group(run.fill.opacity)?;
            fill[3] = 255;
        }
        self.canvas
            .fill(&path, transform, FillRule::NonZero, fill, BlendMode::Normal)?;
        if bold {
            self.canvas.stroke_raw(
                &path,
                transform,
                groups::bold_width(&run),
                Cap::Butt,
                Join::Round,
                10.0,
                0.0,
                &[],
                fill,
                BlendMode::Normal,
            )?;
        }
        if grouped {
            self.canvas.close_group()?;
        }
        Ok(())
    }

    fn glyphs(
        &mut self,
        instance: &FontInstance,
        glyphs: &[ShapedGlyph],
        (mut x, baseline): (f32, f32),
        size: f32,
    ) -> Result<BezPath, Error> {
        let (slot, font, has_color_tables) = if let Some(cached) = self.font_slots.get(instance) {
            (cached.slot, cached.font.clone(), cached.has_color_tables)
        } else {
            let font = self.fonts.pdf_font(instance).ok_or(Error::InvalidLayout)?;
            let slot = self.font_slots.len() as u32;
            let has_color_tables = font.has_color_tables();
            self.font_slots.insert(
                instance.clone(),
                CachedFont {
                    slot,
                    font: font.clone(),
                    has_color_tables,
                },
            );
            (slot, font, has_color_tables)
        };
        let scale = f64::from(size / font.units_per_em());
        let mut outlines: Option<GlyphOutlines<'_>> = None;
        let mut path = BezPath::new();
        for glyph in glyphs {
            self.canvas.charge(1)?;
            let gid = u32::from(glyph.id);
            let key = (slot, gid);
            let outline_ref = if let Some(cached) = self.glyph_cache.get(&key) {
                cached.as_ref()
            } else {
                let id = crate::fonts::sfnt::GlyphId::new(gid);
                if has_color_tables && has_color_glyph(&font, id) {
                    return Err(Error::UnsupportedContent);
                }
                let table = match &outlines {
                    Some(table) => table,
                    None => {
                        outlines =
                            Some(GlyphOutlines::new(&font).ok_or(Error::UnsupportedContent)?);
                        outlines.as_ref().ok_or(Error::UnsupportedContent)?
                    }
                };
                let decoded = if let Some(outline) = table.get(id) {
                    let mut pen = OutlineBuilder::new();
                    outline.draw(&mut pen).map_err(|_| Error::InvalidLayout)?;
                    pen.finish().map(|built| built.to_bez_path())
                } else {
                    None
                };
                if self.glyph_cache.len() < MAX_CACHED_GLYPHS {
                    self.glyph_cache.entry(key).or_insert(decoded).as_ref()
                } else {
                    if let Some(outline) = decoded {
                        append_scaled_glyph(
                            &mut self.canvas,
                            &mut path,
                            &outline,
                            scale,
                            x + glyph.x_offset * size,
                            baseline - glyph.y_offset * size,
                        )?;
                    }
                    x += glyph.advance * size;
                    continue;
                }
            };
            if let Some(outline) = outline_ref {
                append_scaled_glyph(
                    &mut self.canvas,
                    &mut path,
                    outline,
                    scale,
                    x + glyph.x_offset * size,
                    baseline - glyph.y_offset * size,
                )?;
            }
            x += glyph.advance * size;
        }
        Ok(path)
    }
}

fn append_scaled_glyph(
    canvas: &mut Canvas<'_>,
    path: &mut BezPath,
    outline: &BezPath,
    scale: f64,
    tx: f32,
    ty: f32,
) -> Result<(), Error> {
    canvas.charge(outline.elements().len())?;
    if path
        .elements()
        .len()
        .saturating_add(outline.elements().len())
        > super::raster::MAX_EDGES
    {
        return Err(Error::Limit);
    }
    let transform = Affine::new([scale, 0.0, 0.0, -scale, f64::from(tx), f64::from(ty)]);
    path.extend(outline.iter().map(|el| transform * el));
    Ok(())
}

pub(super) fn axis_aligned_transformed_rect(rect: Rect, transform: Affine) -> Option<Rect> {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    if b != 0.0 || c != 0.0 {
        return None;
    }
    let x0 = a * rect.x0 + e;
    let x1 = a * rect.x1 + e;
    let y0 = d * rect.y0 + f;
    let y1 = d * rect.y1 + f;
    Some(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
}

fn rectangle(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(
        f64::from(x),
        f64::from(y),
        f64::from(x + width),
        f64::from(y + height),
    )
}

fn rgba(fill: Fill) -> [u8; 4] {
    [fill.r, fill.g, fill.b, fill.opacity]
        .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn fill_rule(rule: crate::display::FillRule) -> FillRule {
    match rule {
        crate::display::FillRule::NonZero => FillRule::NonZero,
        crate::display::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

fn line_cap(cap: LineCap) -> Cap {
    match cap {
        LineCap::Butt => Cap::Butt,
        LineCap::Round => Cap::Round,
        LineCap::Square => Cap::Square,
    }
}

fn line_join(join: LineJoin) -> Join {
    match join {
        LineJoin::Miter => Join::Miter,
        LineJoin::Round => Join::Round,
        LineJoin::Bevel => Join::Bevel,
    }
}
