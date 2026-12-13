//! Paint the engine's display pages with the viewer's raster operations.

mod content;
mod svg;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

use crate::assets::{Assets, RasterImage};
use crate::display::{
    DisplayItem, DisplayPage, Fill, GlyphRunRef, LineCap, LineJoin, LinkTarget, OutlineEntry,
    Position, VectorPath,
};
use crate::geometry::{Affine, BezPath, Cap, Join, Rect, Shape};
use crate::interpreter::{BlendMode, ClipPath, FillRule, StrokeProps};
use crate::pdf::text::{GlyphOutlines, OutlineBuilder, has_color_glyph};
use crate::text::{FontInstance, FontRegistry, ShapedGlyph};
use crate::{
    CacheOptions, Engine, EngineOptions, ErrorCode, FontSet, InputFormat, Limits, RenderInput,
};

use super::canvas::Canvas;
use super::{Error, Frame, MAX_FILE_BYTES, MAX_PIXELS, check_render, raster_size};

pub(super) const MAX_LAYOUT_INPUT_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_LAYOUT_BUFFERS: usize = 4096;
const MAX_DISPLAY_BYTES: usize = 64 * 1024 * 1024;

/// A paginated RentnerPDF JSON layout. Its display pages and resources are
/// reused across renders at different scales.
pub struct LayoutDocument {
    pages: Vec<DisplayPage>,
    fonts: FontSet,
    assets: Assets<'static>,
    anchors: HashMap<String, Position>,
    outline: Vec<OutlineEntry>,
}

impl LayoutDocument {
    /// Lay out UTF-8 RentnerPDF JSON with default font files and ordered asset buffers.
    pub fn open(
        json: Vec<u8>,
        default_fonts: Vec<Vec<u8>>,
        assets: Vec<Vec<u8>>,
    ) -> Result<Self, Error> {
        let total_bytes = default_fonts
            .iter()
            .chain(&assets)
            .fold(json.len(), |sum, buffer| sum.saturating_add(buffer.len()));
        if json.len() > MAX_LAYOUT_INPUT_BYTES
            || total_bytes > MAX_FILE_BYTES
            || default_fonts.len().saturating_add(assets.len()) > MAX_LAYOUT_BUFFERS
        {
            return Err(Error::Limit);
        }
        let engine = Engine::new(EngineOptions {
            default_fonts,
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
                |mut layout, text, _, mut assets, document, _| {
                    if !document.form_fields.is_empty() {
                        return Ok(Err(Error::UnsupportedContent));
                    }
                    drop(document);
                    let mut pages = Vec::with_capacity(layout.page_count());
                    let mut remaining = MAX_DISPLAY_BYTES;
                    let anchors: HashMap<_, _> = std::mem::take(&mut layout.anchors)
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
                        let bytes = page
                            .glyphs
                            .prepare_for_preview()
                            .saturating_add(item_bytes(page));
                        remaining = remaining.checked_sub(bytes).ok_or_else(display_limit)?;
                        page.marks = Vec::new();
                        for link in &mut page.links {
                            link.alt = None;
                        }
                        pages.push(std::mem::take(page));
                        Ok(())
                    })?;
                    assets.retain_preview_images();
                    Ok(Ok(Self {
                        pages,
                        fonts,
                        assets,
                        anchors,
                        outline,
                    }))
                },
            )
            .map_err(engine_error)?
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
            canvas: Canvas::new(width, height, pixels, cancel),
            fonts: self.fonts.registry(),
            assets: &self.assets,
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
        _ => Error::InvalidLayout,
    }
}

fn item_bytes(page: &DisplayPage) -> usize {
    use crate::display::{FilledPath, ImageItem, LinkArea, PdfPageItem, Segment, StrokedPath};

    let path_bytes = |path: &VectorPath| {
        path.segments
            .capacity()
            .saturating_mul(size_of::<Segment>())
    };
    let items = page.items.iter().map(|item| match item {
        DisplayItem::Path(item) => size_of::<FilledPath>().saturating_add(path_bytes(&item.path)),
        DisplayItem::Stroke(item) => size_of::<StrokedPath>()
            .saturating_add(path_bytes(&item.path))
            .saturating_add(
                item.dash
                    .as_ref()
                    .map_or(0, |(dashes, _)| dashes.capacity() * size_of::<f32>()),
            ),
        DisplayItem::PushClip(path) => path_bytes(path),
        DisplayItem::Image(item) => size_of::<ImageItem>().saturating_add(item.path.capacity()),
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

struct Painter<'a> {
    canvas: Canvas<'a>,
    fonts: &'a FontRegistry,
    assets: &'a Assets<'static>,
}

impl Painter<'_> {
    fn page(&mut self, page: &DisplayPage, transform: Affine) -> Result<(), Error> {
        for item in &page.items {
            self.canvas.charge(1)?;
            match item {
                DisplayItem::Rect(item) => {
                    let rect = rectangle(item.x, item.y, item.width, item.height);
                    self.canvas.fill(
                        &rect.to_path(0.0),
                        transform,
                        FillRule::NonZero,
                        rgba(item.fill),
                        BlendMode::Normal,
                    )?;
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
                DisplayItem::Stroke(item) => {
                    if let Some(path) = crate::output::vector_path(&item.path) {
                        let (dash_array, dash_offset) = item.dash.clone().unwrap_or_default();
                        let style = StrokeProps {
                            line_width: item.width,
                            line_cap: line_cap(item.cap),
                            miter_limit: 4.0,
                            dash_array,
                            dash_offset,
                            ..StrokeProps::default()
                        };
                        self.canvas.stroke(
                            &path,
                            transform,
                            &style,
                            rgba(item.fill),
                            BlendMode::Normal,
                        )?;
                    }
                }
                DisplayItem::Image(item) => self.image(item, transform)?,
                DisplayItem::PdfPage(_) => return Err(Error::UnsupportedContent),
                DisplayItem::PushClip(path) => self.clip(path, FillRule::NonZero, transform)?,
                DisplayItem::PopClip => self.canvas.remove_clip()?,
            }
        }
        Ok(())
    }

    fn image(&mut self, item: &crate::display::ImageItem, transform: Affine) -> Result<(), Error> {
        if item.width <= 0.0 || item.height <= 0.0 {
            return Ok(());
        }
        if let Some(clip) = &item.clip {
            self.canvas.clip(&ClipPath {
                path: transform * rectangle(clip.x, clip.y, clip.width, clip.height).to_path(0.0),
                fill: FillRule::NonZero,
            })?;
        }
        let transform = transform * Affine::translate((f64::from(item.x), f64::from(item.y)));
        if let Some(image) = self.assets.raster(item.asset) {
            self.bitmap(image, item.width, item.height, transform)?;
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

    fn glyph_run(&mut self, run: GlyphRunRef<'_>, mut transform: Affine) -> Result<(), Error> {
        if run.synthesis.style() {
            // Same baseline-preserving synthetic oblique as PDF output.
            const SHEAR: f64 = 0.249_328;
            transform *= Affine::new([1.0, 0.0, -SHEAR, 1.0, SHEAR * f64::from(run.baseline), 0.0]);
        }
        let path = self.glyphs(run.font, run.glyphs, (run.x, run.baseline), run.size)?;
        let mut fill = rgba(run.fill);
        let bold = run.synthesis.weight();
        let grouped = bold && fill[3] < 255;
        if grouped {
            self.canvas
                .open_group(run.fill.opacity, false, BlendMode::Normal, false)?;
            fill[3] = 255;
        }
        self.canvas
            .fill(&path, transform, FillRule::NonZero, fill, BlendMode::Normal)?;
        if bold {
            self.canvas.stroke(
                &path,
                transform,
                &StrokeProps {
                    line_width: run.size / 32.0,
                    line_join: Join::Round,
                    ..StrokeProps::default()
                },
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
        let font = self.fonts.pdf_font(instance).ok_or(Error::InvalidLayout)?;
        let outlines = GlyphOutlines::new(&font).ok_or(Error::UnsupportedContent)?;
        let scale = f64::from(size / font.units_per_em());
        let mut path = BezPath::new();
        for glyph in glyphs {
            self.canvas.charge(1)?;
            let id = crate::fonts::sfnt::GlyphId::new(u32::from(glyph.id));
            if has_color_glyph(&font, id) {
                return Err(Error::UnsupportedContent);
            }
            if let Some(outline) = outlines.get(id) {
                let mut pen = OutlineBuilder::new();
                outline.draw(&mut pen).map_err(|_| Error::InvalidLayout)?;
                if let Some(outline) = pen.finish() {
                    let outline = outline.to_bez_path();
                    self.canvas.charge(outline.elements().len())?;
                    if path
                        .elements()
                        .len()
                        .saturating_add(outline.elements().len())
                        > super::raster::MAX_EDGES
                    {
                        return Err(Error::Limit);
                    }
                    let transform = Affine::new([
                        scale,
                        0.0,
                        0.0,
                        -scale,
                        f64::from(x + glyph.x_offset * size),
                        f64::from(baseline - glyph.y_offset * size),
                    ]);
                    path.extend(transform * outline);
                }
            }
            x += glyph.advance * size;
        }
        Ok(path)
    }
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
