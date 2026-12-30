//! One page of a draw list: its fonts and resources by key, the operations,
//! then what a client can interact with.

use std::borrow::Cow;

use crate::display::{
    DisplayItem, DisplayPage, Fill, FillRule, GlyphRunRef, ImageItem, LineJoin, LinkTarget,
    PdfPageItem, Segment, TiledImage, VectorOp, VectorPath,
};
use crate::error::{Error, ErrorCode};
use crate::geometry::{Affine, BezPath, Rect, TurnedRect};
use crate::hash::FxHashMap;
use crate::notes::{ICON_SIZE, NoteArea};
use crate::output::vector_path;
use crate::pdf::image::upright;
use crate::text::{FontInstance, ShapedGlyph};

use super::encode::{Encoder, Kind, Source, content_hash};
use super::glyphs::text_box;
use super::graphic;
use super::shadow;
use super::sink::{Sink, op};

/// Glyph run flags.
const RAISED: u8 = 1;
const KNOCKOUT: u8 = 2;
const BOLD: u8 = 4;
/// The run is inside a transform and says where its text is on the page.
const PLACED: u8 = 8;

/// Glyph positions are multiples of 1/256 point.
const GLYPH_UNITS: f32 = 256.0;

pub(super) struct PageWriter<'e, 'a> {
    encoder: &'e mut Encoder<'a>,
    pub(super) ops: Sink,
    /// Form fields with their number.
    pub(super) fields: Sink,
    pub(super) field_count: usize,
    /// Texts of notes with their icons.
    comments: Sink,
    comment_count: usize,
    links: Sink,
    link_count: usize,
    elements: Sink,
    element_count: usize,
    /// The transform at the current item and those around it.
    transform: Affine,
    outer_transforms: Vec<Affine>,
    /// Text inside of SVG images, whose glyphs are part of the drawing.
    texts: Sink,
    text_count: usize,
    fonts: Table,
    resources: Table,
    glyphs: Vec<(usize, u16)>,
}

/// The page's own numbering of the document's fonts or resources.
#[derive(Default)]
struct Table {
    entries: Vec<usize>,
    ids: FxHashMap<usize, usize>,
}

impl Table {
    fn index(&mut self, entry: usize) -> usize {
        *self.ids.entry(entry).or_insert_with(|| {
            self.entries.push(entry);
            self.entries.len() - 1
        })
    }
}

/// A finished page and the content it uses.
pub(super) struct WrittenPage {
    pub(super) data: Vec<u8>,
    pub(super) glyphs: Vec<(usize, u16)>,
    pub(super) resources: Vec<usize>,
}

impl<'e, 'a> PageWriter<'e, 'a> {
    pub(super) fn new(encoder: &'e mut Encoder<'a>) -> Self {
        Self {
            encoder,
            ops: Sink::default(),
            fields: Sink::default(),
            field_count: 0,
            comments: Sink::default(),
            comment_count: 0,
            links: Sink::default(),
            link_count: 0,
            elements: Sink::default(),
            element_count: 0,
            transform: Affine::IDENTITY,
            outer_transforms: Vec::new(),
            texts: Sink::default(),
            text_count: 0,
            fonts: Table::default(),
            resources: Table::default(),
            glyphs: Vec::new(),
        }
    }

    pub(super) fn finish(self) -> WrittenPage {
        let mut out = Sink::default();
        out.count(self.fonts.entries.len());
        for &slot in &self.fonts.entries {
            out.raw(&self.encoder.fonts.key(slot).to_le_bytes());
        }
        out.count(self.resources.entries.len());
        for &resource in &self.resources.entries {
            out.raw(&self.encoder.resource_hash(resource).to_le_bytes());
        }
        out.block(self.ops.bytes());
        for (count, content) in [
            (self.link_count, self.links),
            (self.element_count, self.elements),
            (self.field_count, self.fields),
            (self.text_count, self.texts),
            (self.comment_count, self.comments),
        ] {
            out.count(count);
            out.raw(content.bytes());
        }
        WrittenPage {
            data: out.into_bytes(),
            glyphs: self.glyphs,
            resources: self.resources.entries,
        }
    }

    /// The text of a note, which shows at its icon.
    pub(super) fn comment(&mut self, area: &NoteArea) {
        self.comment_count += 1;
        self.comments.f32s(&[area.x, area.y, ICON_SIZE, ICON_SIZE]);
        self.comments.block(area.note.text.as_bytes());
    }

    pub(super) fn page(&mut self, page: &DisplayPage) -> Result<(), Error> {
        for item in &page.items {
            match item {
                DisplayItem::Glyphs(run) => self.glyphs(&page.glyphs.get(run))?,
                item => self.shape(item)?,
            }
        }
        for link in &page.links {
            let target = match &link.target {
                LinkTarget::Uri(uri) => Ok(uri),
                LinkTarget::Anchor(name) => {
                    match self.encoder.anchors.get(name.as_ref()).copied() {
                        Some(position) => Err(position),
                        None => continue,
                    }
                }
            };
            self.link_count += 1;
            self.links.f32s(&[link.x, link.y, link.width, link.height]);
            match target {
                Ok(uri) => {
                    self.links.u8(0);
                    self.links.block(uri.as_bytes());
                }
                Err(position) => {
                    self.links.u8(1);
                    self.links.count(position.page);
                    self.links.f32s(&[position.x, position.y]);
                }
            }
        }
        for area in &page.elements {
            self.element_count += 1;
            let out = &mut self.elements;
            out.f32s(&[area.x, area.y, area.width, area.height]);
            out.u8(u8::from(area.element.id.is_some()) | u8::from(area.shape.is_some()) << 1);
            if let Some(id) = &area.element.id {
                out.block(id.as_bytes());
            }
            if let Some(shape) = &area.shape {
                out.f32s(&shape.0);
            }
            let dataset = &area.element.dataset.0;
            out.count(dataset.len());
            for (name, value) in dataset {
                out.block(name.as_bytes());
                out.block(value.as_bytes());
            }
        }
        Ok(())
    }

    /// Anything but the text of a page.
    pub(super) fn shape(&mut self, item: &DisplayItem) -> Result<(), Error> {
        let out = &mut self.ops;
        match item {
            DisplayItem::Rect(rect) => {
                if rect.width > 0.0 && rect.height > 0.0 {
                    out.u8(op::RECT);
                    out.f32s(&[rect.x, rect.y, rect.width, rect.height]);
                    out.fill(rect.fill);
                }
            }
            // Their text is in the page.
            DisplayItem::Glyphs(_) => {}
            DisplayItem::Path(item) => {
                if let Some(path) = vector_path(&item.path) {
                    out.u8(op::FILL);
                    out.u8(graphic::rule(item.rule));
                    out.fill(item.fill);
                    out.path(Some(&path));
                }
            }
            DisplayItem::Gradient(item) => {
                if let Some(path) = vector_path(&item.path) {
                    out.u8(op::FILL_GRADIENT);
                    out.u8(graphic::rule(FillRule::NonZero));
                    graphic::write_gradient(out, &item.gradient, 1.0);
                    out.path(Some(&path));
                }
            }
            DisplayItem::Shadow(item) => shadow::write(out, item),
            DisplayItem::Stroke(item) => {
                if let Some(path) = vector_path(&item.path) {
                    out.u8(op::STROKE);
                    // The joins and miter limit of the PDF writer's borders.
                    graphic::stroke_style(
                        out,
                        item.width,
                        item.cap,
                        LineJoin::Miter,
                        4.0,
                        item.dash.as_ref(),
                    );
                    out.fill(item.fill);
                    out.path(Some(&path));
                }
            }
            DisplayItem::Image(item) => self.image(item)?,
            DisplayItem::PdfPage(item) => self.letterhead(item)?,
            DisplayItem::Tiles(item) => self.tiles(item)?,
            DisplayItem::PushClip(path) => {
                out.u8(op::PUSH_CLIP);
                out.u8(0);
                out.path(vector_path(path).as_ref());
            }
            DisplayItem::PushOpacity(opacity) => {
                out.u8(op::PUSH_OPACITY);
                out.f32(*opacity);
            }
            DisplayItem::PopClip | DisplayItem::PopOpacity => out.u8(op::POP),
            DisplayItem::PushTransform(matrix) => {
                out.u8(op::PUSH_TRANSFORM);
                out.f32s(&matrix.0);
                self.outer_transforms.push(self.transform);
                self.transform *= (*matrix).into();
            }
            DisplayItem::PopTransform => {
                out.u8(op::POP);
                self.transform = self.outer_transforms.pop().unwrap_or_default();
            }
        }
        Ok(())
    }

    pub(super) fn glyphs(&mut self, run: &GlyphRunRef<'_>) -> Result<(), Error> {
        let opacity = run.fill.opacity.clamp(0.0, 1.0);
        if opacity == 0.0 {
            return Ok(());
        }
        let slot = self.encoder.fonts.slot(run.font)?;
        let font = self.fonts.index(slot);
        let bold = run.synthesis.weight();
        // Like the PDF writer: fill and stroke blend as one shape.
        let grouped = bold && opacity < 1.0;
        let oblique = run.synthesis.style();
        let raised = run.glyphs.iter().any(|glyph| glyph.y_offset != 0.0);
        // Overlapping glyphs of one run must not darken each other.
        let knockout = !grouped && opacity < 1.0;
        let placed = self.transform != Affine::IDENTITY;
        if grouped {
            self.ops.u8(op::PUSH_OPACITY);
            self.ops.f32(opacity);
        }
        if oblique {
            const SHEAR: f32 = 0.249_328;
            self.ops.u8(op::PUSH_TRANSFORM);
            self.ops
                .f32s(&[1.0, 0.0, -SHEAR, 1.0, SHEAR * run.baseline, 0.0]);
        }
        let area = placed.then(|| {
            let start = (run.x, run.baseline);
            self.text_area(run.font, run.size, start, run.glyphs, self.transform)
        });
        let out = &mut self.ops;
        out.u8(op::GLYPHS);
        out.count(font);
        out.u8([
            (raised, RAISED),
            (knockout, KNOCKOUT),
            (bold, BOLD),
            (placed, PLACED),
        ]
        .into_iter()
        .fold(
            0,
            |flags, (set, flag)| {
                if set { flags | flag } else { flags }
            },
        ));
        out.f32s(&[run.size, run.baseline]);
        if bold {
            out.f32(run.size / 32.0);
        }
        if let Some(area) = area {
            out.f32s(&area);
        }
        out.fill(Fill {
            opacity: if grouped { 1.0 } else { opacity },
            ..run.fill
        });
        out.block(run.text.as_bytes());
        out.count(run.glyphs.len());
        let quantized = |value: f32| (value * GLYPH_UNITS).round() as i32;
        let (mut x, mut last_x) = (run.x, 0);
        let mut colored = Vec::new();
        for glyph in run.glyphs {
            let left = x + glyph.x_offset * run.size;
            x += glyph.advance * run.size;
            // A color glyph is a graphic over its blank place in the run.
            let graphic = self.encoder.color_glyph(slot, glyph.id, run.fill)?;
            if let Some(graphic) = graphic {
                let baseline = run.baseline - glyph.y_offset * run.size;
                colored.push((graphic, [left, baseline, run.size, run.size]));
            } else {
                self.glyphs.push((slot, glyph.id));
            }
            let out = &mut self.ops;
            // 0 is a blank place, every glyph comes one later.
            out.varint(if graphic.is_some() {
                0
            } else {
                u32::from(glyph.id) + 1
            });
            let position = quantized(left);
            out.signed(position.wrapping_sub(last_x));
            last_x = position;
            if raised {
                out.signed(quantized(glyph.y_offset * run.size));
            }
        }
        self.ops.signed(quantized(x).wrapping_sub(last_x));
        for (graphic, rect) in colored {
            if knockout {
                self.ops.u8(op::PUSH_OPACITY);
                self.ops.f32(opacity);
            }
            self.place(Some(graphic), rect);
            if knockout {
                self.ops.u8(op::POP);
            }
        }
        if oblique {
            self.ops.u8(op::POP);
        }
        if grouped {
            self.ops.u8(op::POP);
        }
        Ok(())
    }

    fn image(&mut self, item: &ImageItem) -> Result<(), Error> {
        if item.width <= 0.0 || item.height <= 0.0 {
            return Ok(());
        }
        let resource = self.encoder.image(item.asset)?;
        if let Some(clip) = &item.clip {
            self.ops.u8(op::PUSH_CLIP);
            self.ops.u8(0);
            self.ops
                .path(rectangle([clip.x, clip.y, clip.width, clip.height]).as_ref());
        }
        self.place(resource, [item.x, item.y, item.width, item.height]);
        if item.clip.is_some() {
            self.ops.u8(op::POP);
        }
        if let Some(svg) = self.encoder.assets.svg(item.asset) {
            let scale = (item.width / svg.width, item.height / svg.height);
            if scale.0.is_normal() && scale.1.is_normal() {
                let transform = self.transform
                    * Affine::translate((f64::from(item.x), f64::from(item.y)))
                    * Affine::scale_non_uniform(f64::from(scale.0), f64::from(scale.1));
                self.image_text(&svg.drawing.ops, transform);
            }
        }
        Ok(())
    }

    /// The text of an SVG is not for selection when it is repeated.
    fn tiles(&mut self, item: &TiledImage) -> Result<(), Error> {
        let TiledImage { image, step, area } = item;
        let cell = item.cell();
        match self.encoder.image(image.asset)? {
            Some(resource) => {
                self.ops.u8(op::TILES);
                self.ops.count(self.resources.index(resource));
                self.ops
                    .f32s(&[image.x, image.y, image.width, image.height]);
                self.ops.f32s(&[cell.x, cell.y, cell.width, cell.height]);
                self.ops.f32s(step);
                self.ops.f32s(&[area.x, area.y, area.width, area.height]);
            }
            None => self.encoder.unsupported = true,
        }
        Ok(())
    }

    /// Where a transformed run is on the page: the top left corner, the
    /// width, the height and the angle in degrees.
    fn text_area(
        &self,
        font: &FontInstance,
        size: f32,
        (x, baseline): (f32, f32),
        glyphs: &[ShapedGlyph],
        transform: Affine,
    ) -> [f32; 5] {
        let (ascent, descent) = text_box(self.encoder.fonts.registry, font);
        let advance: f32 = glyphs.iter().map(|glyph| glyph.advance).sum();
        let edges = [
            x,
            baseline - ascent * size,
            x + advance * size,
            baseline + descent * size,
        ];
        let [left, top, right, bottom] = edges.map(f64::from);
        let TurnedRect { rect, degrees } =
            TurnedRect::new(Rect::new(left, top, right, bottom), transform);
        [rect.x0, rect.y0, rect.width(), rect.height(), degrees].map(|value| value as f32)
    }

    /// Where the text of an SVG drawing is, for selection and search.
    fn image_text(&mut self, ops: &[VectorOp], mut transform: Affine) {
        let mut stack = Vec::new();
        for op in ops {
            match op {
                VectorOp::PushTransform(affine) => {
                    stack.push(transform);
                    transform *= (*affine).into();
                }
                VectorOp::Pop => transform = stack.pop().unwrap_or(transform),
                VectorOp::Text(item) if !item.text.trim().is_empty() => {
                    let start = (item.x, item.baseline);
                    let area =
                        self.text_area(&item.font, item.size, start, &item.glyphs, transform);
                    self.text_count += 1;
                    self.texts.f32s(&area);
                    self.texts.block(item.text.as_bytes());
                }
                VectorOp::PushClip(_) | VectorOp::PushOpacity(_) => stack.push(transform),
                _ => {}
            }
        }
    }

    fn letterhead(&mut self, item: &PdfPageItem) -> Result<(), Error> {
        let resource = self.encoder.letterhead(item.asset, item.page)?;
        self.place(resource, [item.x, item.y, item.width, item.height]);
        Ok(())
    }

    fn place(&mut self, resource: Option<usize>, rect: [f32; 4]) {
        match resource {
            Some(resource) => {
                self.ops.u8(op::RESOURCE);
                self.ops.count(self.resources.index(resource));
                self.ops.f32s(&rect);
            }
            None => self.encoder.unsupported = true,
        }
    }
}

impl<'a> Encoder<'a> {
    fn image(&mut self, asset: u32) -> Result<Option<usize>, Error> {
        self.resource(Source::Image(asset), |encoder| {
            if let Some(raster) = encoder.assets.raster(asset) {
                let source = encoder.sources.get(asset as usize);
                return Ok(source.map(|source| {
                    let file = upright(source);
                    (raster.pdf.source_hash(), Kind::Image, file)
                }));
            }
            let svg = encoder
                .assets
                .svg(asset)
                .ok_or_else(|| Error::new(ErrorCode::Internal, "image missing in a preview"))?;
            let graphic = encoder.graphics.image(svg)?;
            let hash = content_hash(&[&graphic]);
            Ok(Some((hash, Kind::Graphic, Cow::Owned(graphic))))
        })
    }

    fn color_glyph(&mut self, slot: usize, glyph: u16, fill: Fill) -> Result<Option<usize>, Error> {
        let Some(font) = self.fonts.color_font(slot, glyph) else {
            return Ok(None);
        };
        let color = [fill.r, fill.g, fill.b];
        let source = Source::Glyph {
            slot,
            glyph,
            color: color.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8),
        };
        self.resource(source, |encoder| {
            let graphic = encoder.graphics.glyph(&font, glyph, color)?;
            Ok(graphic.map(|graphic| {
                let hash = content_hash(&[&graphic]);
                (hash, Kind::Graphic, Cow::Owned(graphic))
            }))
        })
    }

    #[cfg(feature = "viewer")]
    fn letterhead(&mut self, asset: u32, page: u32) -> Result<Option<usize>, Error> {
        self.resource(Source::Letterhead { asset, page }, |encoder| {
            let Some(source) = encoder.sources.get(asset as usize) else {
                return Ok(None);
            };
            let scale = encoder.request.raster_scale;
            let hash = content_hash(&[source, &page.to_le_bytes(), &scale.to_le_bytes()]);
            let file = if encoder.request.known_resources.contains(&hash) {
                Some(Vec::new())
            } else {
                super::raster::letterhead(source, page as usize, scale)
            };
            Ok(file.map(|file| (hash, Kind::Raster, Cow::Owned(file))))
        })
    }

    /// Without the rasterizer the client draws the page.
    #[cfg(not(feature = "viewer"))]
    fn letterhead(&mut self, asset: u32, page: u32) -> Result<Option<usize>, Error> {
        self.resource(Source::Letterhead { asset, page }, |encoder| {
            let Some(source) = encoder.sources.get(asset as usize) else {
                return Ok(None);
            };
            let hash = content_hash(&[source, &page.to_le_bytes()]);
            let mut data = Sink::default();
            data.varint(page);
            data.raw(source);
            Ok(Some((hash, Kind::Document, Cow::Owned(data.into_bytes()))))
        })
    }
}

pub(super) fn rectangle([x, y, width, height]: [f32; 4]) -> Option<BezPath> {
    vector_path(&VectorPath {
        segments: vec![
            Segment::MoveTo(x, y),
            Segment::LineTo(x + width, y),
            Segment::LineTo(x + width, y + height),
            Segment::LineTo(x, y + height),
            Segment::Close,
        ],
    })
}
