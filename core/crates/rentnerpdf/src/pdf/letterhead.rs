//! Letterheads in documents with a standard (PDF/A, PDF/UA-1). krilla does
//! not embed pages of other PDFs there (`ValidationError::EmbeddedPDF`), so
//! the page is drawn again with krilla's own drawing API and validated like
//! the rest of the document ([`flatten`] explains the approach and its
//! load-time survey).
//!
//! hayro-interpret reads the page and calls [`Painter`] for every drawing
//! operation in the page's device space: points, origin top left, y down,
//! the same space as krilla's surfaces. Paths, clip paths and glyph
//! outlines are drawn as paths (text becomes shapes); colors become 8-bit
//! sRGB; images are decoded to sRGB pixels; axial and radial shadings
//! become gradients, other shadings textures of [`flatten::ShadingPlan`];
//! tiling patterns, soft masks, blend modes and group opacity map to
//! krilla's patterns, masks and layers.
//!
//! Each page becomes one form XObject ([`Graphic`]), drawn wherever the
//! letterhead is used, so a letterhead on every page is written once.

use std::collections::HashMap;
use std::sync::Arc;

use hayro_interpret::color::Color;
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::gradient::{SvgGradient, SvgGradientKind};
use hayro_interpret::kurbo::{self, Affine, BezPath, PathEl, Rect, Shape};
use hayro_interpret::pattern::{Pattern, TilingPattern};
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Device, DrawMode, DrawProps, FillRule, Image, ImageData,
    ImageDrawProps, LumaData, MaskType, Paint, SoftMask, StrokeProps,
};
use krilla::blend::BlendMode as PdfBlendMode;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Size, Transform};
use krilla::graphic::Graphic;
use krilla::image::{BitsPerComponent, CustomImage, Image as PdfImage, ImageColorspace};
use krilla::mask::{Mask, MaskType as PdfMaskType};
use krilla::num::NormalizedF32;
use krilla::paint::{
    Fill as PdfFill, FillRule as PdfFillRule, LineCap, LineJoin, LinearGradient, Paint as PdfPaint,
    Pattern as PdfPattern, RadialGradient, SpreadMethod, Stop, Stroke, StrokeDash,
};
use krilla::stream::Stream;
use krilla::surface::{Location, Surface};

use crate::assets::{Assets, PdfAsset, flatten};
use crate::cancel::CancelToken;
use crate::display::PdfPageItem;
use crate::error::{Error, ErrorCode};

/// The letterhead pages drawn so far in a render, by asset and page.
#[derive(Default)]
pub(super) struct Letterheads {
    graphics: HashMap<(u32, u32), Graphic>,
}

impl Letterheads {
    /// Draws `item`, a letterhead page in a document with `standard`.
    pub(super) fn draw(
        &mut self,
        surface: &mut Surface<'_>,
        item: &PdfPageItem,
        assets: &Assets,
        standard: &str,
        location: Option<Location>,
        cancel: &CancelToken,
    ) -> Result<(), Error> {
        let pdf = assets
            .pdf(item.asset)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "letterhead missing at write time"))?;
        let Some((index, width, height)) = usize::try_from(item.page).ok().and_then(|index| {
            let (width, height) = pdf.source().pages().get(index)?.render_dimensions();
            Some((index, width, height))
        }) else {
            return Ok(());
        };
        if !(item.width > 0.0 && item.height > 0.0 && width > 0.0 && height > 0.0) {
            return Ok(());
        }
        if let Some(location) = location {
            surface.set_location(location);
        }
        let key = (item.asset, item.page);
        let graphic = match self.graphics.get(&key) {
            Some(graphic) => Ok(graphic.clone()),
            None => redraw(surface, pdf, index, width, height, standard, cancel)
                .inspect(|graphic| {
                    self.graphics.insert(key, graphic.clone());
                })
                .map_err(|error| error.at(&item.path)),
        };
        if let Ok(graphic) = &graphic {
            surface.push_transform(&Transform::from_row(
                item.width / width,
                0.0,
                0.0,
                item.height / height,
                item.x,
                item.y,
            ));
            surface.draw_graphic(graphic.clone());
            surface.pop();
        }
        surface.reset_location();
        graphic.map(|_| ())
    }
}

/// Draws page `index` of `pdf`, `width` × `height` points, into a graphic.
fn redraw(
    surface: &mut Surface<'_>,
    pdf: &PdfAsset,
    index: usize,
    width: f32,
    height: f32,
    standard: &str,
    cancel: &CancelToken,
) -> Result<Graphic, Error> {
    let mut shared = Shared::default();
    let mut builder = surface.stream_builder();
    let mut inner = builder.surface();
    let mut painter = Painter::new(&mut inner, &mut shared, flatten::page_box(width, height), 0);
    let claim = pdf.replay.claim(index);
    painter.recording = claim.as_ref().map(|claim| claim.start());
    let reports = if let Some(plan) = pdf.replay.get(index) {
        plan.draw(&mut painter);
        flatten::Reports::default()
    } else {
        flatten::interpret(pdf.source(), index, &mut painter)
    };
    let recording = painter.recording.take();
    painter.finish();
    inner.finish();
    let stream = builder.finish();
    // The load-time survey refuses pages with fonts hayro cannot load; a
    // report here means the file reads differently now.
    if reports.font {
        return Err(flatten::Problem::Font.error(standard));
    }
    if reports.image {
        return Err(Error::new(
            ErrorCode::UnsupportedImage,
            "an image of the letterhead PDF cannot be decoded",
        ));
    }
    if let Some(claim) = claim {
        cancel.check()?;
        claim.finish(recording);
    }
    Ok(Graphic::new(stream, false))
}

/// What the painters of one page share: soft masks and pattern cells are
/// drawn once.
#[derive(Default)]
struct Shared {
    masks: HashMap<u128, Stream>,
    cells: HashMap<(u128, bool), Stream>,
}

/// What a clip or transparency group pushed onto the surface.
#[derive(Clone, Copy)]
struct Layer {
    pushes: usize,
    /// Nothing inside it is visible (an empty clip, a zero opacity).
    hides: bool,
}

/// How a paint is drawn.
enum Resolved {
    /// A krilla paint in the element's space, with an opacity.
    Paint(PdfPaint, NormalizedF32),
    /// A shading sampled into a texture, drawn clipped to the shape.
    Texture(hayro_interpret::encode::ShadingTexture),
}

/// The device that draws onto a krilla surface. Every drawing operation
/// leaves the surface's transform as it found it, so clips and layers are
/// pushed in device space.
struct Painter<'p, 's> {
    surface: &'p mut Surface<'s>,
    shared: &'p mut Shared,
    page: Rect,
    depth: u32,
    layers: Vec<Layer>,
    /// Open layers that hide their content.
    hidden: usize,
    recording: Option<flatten::Recorder>,
}

impl<'p, 's> Painter<'p, 's> {
    fn new(surface: &'p mut Surface<'s>, shared: &'p mut Shared, page: Rect, depth: u32) -> Self {
        Self {
            surface,
            shared,
            page,
            depth,
            layers: Vec::new(),
            hidden: 0,
            recording: None,
        }
    }

    fn record(&mut self, op: impl FnOnce(&mut flatten::Recorder) -> Option<()>) {
        if self
            .recording
            .as_mut()
            .is_some_and(|recorder| op(recorder).is_none())
        {
            self.recording = None;
        }
    }

    /// Pops what is still open.
    fn finish(mut self) {
        while !self.layers.is_empty() {
            self.pop_layer();
        }
    }

    fn push_layer(&mut self, layer: Layer) {
        if layer.hides {
            self.hidden += 1;
        }
        self.layers.push(layer);
    }

    fn pop_layer(&mut self) {
        if let Some(layer) = self.layers.pop() {
            for _ in 0..layer.pushes {
                self.surface.pop();
            }
            if layer.hides {
                self.hidden = self.hidden.saturating_sub(1);
            }
        }
    }

    /// Draws a nested content stream (a soft mask or a pattern cell) one
    /// level deeper; `None` beyond [`flatten::MAX_DEPTH`], which the survey
    /// refuses.
    fn nested(&mut self, draw: impl FnOnce(&mut Painter<'_, '_>)) -> Option<Stream> {
        if self.depth >= flatten::MAX_DEPTH {
            return None;
        }
        let mut builder = self.surface.stream_builder();
        let mut surface = builder.surface();
        let mut painter = Painter::new(&mut surface, self.shared, self.page, self.depth + 1);
        draw(&mut painter);
        painter.finish();
        surface.finish();
        Some(builder.finish())
    }

    /// A soft mask in device space, drawn once per page.
    fn mask(&mut self, mask: &SoftMask<'_>) -> Option<Mask> {
        let kind = match mask.mask_type() {
            MaskType::Luminosity => PdfMaskType::Luminosity,
            MaskType::Alpha => PdfMaskType::Alpha,
        };
        let key = mask.cache_key();
        if let Some(stream) = self.shared.masks.get(&key) {
            return Some(Mask::new(stream.clone(), kind));
        }
        let page = self.page;
        let stream = self.nested(|painter| {
            // A luminosity mask is drawn over its backdrop color.
            if kind == PdfMaskType::Luminosity {
                let (backdrop, _) = solid(&mask.background_color());
                if backdrop != rgb::Color::black()
                    && let Some(area) = pdf_path(&page.to_path(0.1))
                {
                    painter.surface.set_fill(Some(PdfFill {
                        paint: backdrop.into(),
                        opacity: NormalizedF32::ONE,
                        rule: PdfFillRule::NonZero,
                    }));
                    painter.surface.draw_path(&area);
                    painter.surface.set_fill(None);
                }
            }
            mask.interpret(painter);
        })?;
        self.shared.masks.insert(key, stream.clone());
        Some(Mask::new(stream, kind))
    }

    /// Runs `draw` with an element's soft mask and blend mode.
    fn element(
        &mut self,
        mask: Option<&SoftMask<'_>>,
        blend_mode: BlendMode,
        draw: impl FnOnce(&mut Self),
    ) {
        if self.hidden > 0 {
            return;
        }
        let mut pushes = 0;
        if blend_mode != BlendMode::Normal {
            self.surface.push_blend_mode(pdf_blend_mode(blend_mode));
            pushes += 1;
        }
        let masked = match mask {
            Some(mask) => self.mask(mask).map(|mask| {
                self.surface.push_mask(mask);
                pushes += 1;
            }),
            None => Some(()),
        };
        if masked.is_some() {
            draw(self);
        }
        for _ in 0..pushes {
            self.surface.pop();
        }
    }

    /// How `paint` covers an element drawn with `transform` over `area`
    /// (device space); `None` draws nothing.
    fn resolve(
        &mut self,
        paint: &Paint<'_>,
        transform: Affine,
        area: Rect,
        is_stroke: bool,
    ) -> Option<Resolved> {
        let pattern = match paint {
            Paint::Color(color) => {
                let (color, opacity) = solid(color);
                return Some(Resolved::Paint(color.into(), opacity));
            }
            Paint::Pattern(pattern) => pattern,
        };
        // Patterns are placed relative to the element's space.
        let inverse = invertible(transform)?.inverse();
        match pattern.as_ref() {
            Pattern::Shading(shading) => {
                let encoded = shading.encode();
                match flatten::ShadingPlan::new(&encoded, area, self.page) {
                    flatten::ShadingPlan::Native(gradient) => Some(Resolved::Paint(
                        pdf_gradient(&gradient, inverse * gradient.transform)?,
                        NormalizedF32::ONE,
                    )),
                    flatten::ShadingPlan::Texture { bbox, scale, .. } => {
                        Some(Resolved::Texture(encoded.render_texture(bbox, scale)))
                    }
                    flatten::ShadingPlan::Empty => None,
                }
            }
            Pattern::Tiling(tiling) => {
                let plan = flatten::TilePlan::new(tiling)?;
                let stream = self.cell(tiling, &plan, is_stroke)?;
                let pattern = PdfPattern {
                    stream,
                    transform: pdf_transform(inverse * plan.to_device(tiling)),
                    width: plan.step.0 as f32,
                    height: plan.step.1 as f32,
                };
                Some(Resolved::Paint(pattern.into(), normalized(tiling.opacity)))
            }
        }
    }

    /// The content of one cell of a tiling pattern, drawn once per page.
    fn cell(
        &mut self,
        tiling: &TilingPattern<'_>,
        plan: &flatten::TilePlan,
        is_stroke: bool,
    ) -> Option<Stream> {
        let key = (tiling.cache_key(), is_stroke);
        if let Some(stream) = self.shared.cells.get(&key) {
            return Some(stream.clone());
        }
        let stream = self.nested(|painter| {
            for copy in plan.copies() {
                tiling.interpret(painter, copy, is_stroke);
            }
        })?;
        self.shared.cells.insert(key, stream.clone());
        Some(stream)
    }

    fn shape(&mut self, path: &BezPath, transform: Affine, paint: &Paint<'_>, mode: &DrawMode) {
        match mode {
            DrawMode::Fill(rule) => self.fill(path, transform, paint, *rule),
            DrawMode::Stroke(stroke) => self.stroke(path, transform, paint, stroke),
            DrawMode::FillAndStroke(rule, stroke) => {
                self.fill(path, transform, paint, *rule);
                self.stroke(path, transform, paint, stroke);
            }
            DrawMode::Invisible => {}
        }
    }

    fn fill(&mut self, path: &BezPath, transform: Affine, paint: &Paint<'_>, rule: FillRule) {
        let Some(shape) = pdf_path(path) else {
            return;
        };
        let area = flatten::device_bbox(path, transform, None);
        match self.resolve(paint, transform, area, false) {
            Some(Resolved::Paint(paint, opacity)) => {
                self.surface.push_transform(&pdf_transform(transform));
                self.surface.set_fill(Some(PdfFill {
                    paint,
                    opacity,
                    rule: pdf_fill_rule(rule),
                }));
                self.surface.draw_path(&shape);
                self.surface.set_fill(None);
                self.surface.pop();
            }
            Some(Resolved::Texture(texture)) => {
                self.texture(&(transform * path.clone()), rule, texture);
            }
            None => {}
        }
    }

    fn stroke(
        &mut self,
        path: &BezPath,
        transform: Affine,
        paint: &Paint<'_>,
        props: &StrokeProps,
    ) {
        let Some(shape) = pdf_path(path) else {
            return;
        };
        let area = flatten::device_bbox(path, transform, Some(props.line_width));
        match self.resolve(paint, transform, area, true) {
            Some(Resolved::Paint(paint, opacity)) => {
                self.surface.push_transform(&pdf_transform(transform));
                self.surface.set_fill(None);
                self.surface.set_stroke(Some(Stroke {
                    paint,
                    width: props.line_width,
                    miter_limit: props.miter_limit,
                    line_cap: line_cap(props.line_cap),
                    line_join: line_join(props.line_join),
                    opacity,
                    dash: dash(props),
                }));
                self.surface.draw_path(&shape);
                self.surface.set_stroke(None);
                self.surface.pop();
            }
            Some(Resolved::Texture(texture)) => {
                let outline = stroke_outline(path, props, transform);
                self.texture(&outline, FillRule::NonZero, texture);
            }
            None => {}
        }
    }

    /// Draws a shading texture clipped to `outline` (device space).
    fn texture(
        &mut self,
        outline: &BezPath,
        rule: FillRule,
        texture: hayro_interpret::encode::ShadingTexture,
    ) {
        let Some(clip) = pdf_path(outline) else {
            return;
        };
        let transform = texture.transform;
        let Some(pixels) = Pixels::rgba(
            &texture.data,
            texture.width,
            texture.height,
            texture.has_transparency,
        ) else {
            return;
        };
        self.surface.push_clip_path(&clip, &pdf_fill_rule(rule));
        self.place(pixels, transform);
        self.surface.pop();
    }

    /// Draws `pixels` with `transform` from image space (one unit per
    /// pixel, origin top left).
    fn place(&mut self, pixels: Pixels, transform: Affine) {
        let Some(size) = Size::from_wh(pixels.width as f32, pixels.height as f32) else {
            return;
        };
        self.place_sized(pixels, transform, size);
    }

    fn place_sized(&mut self, pixels: Pixels, transform: Affine, size: Size) {
        // PDF/A forbids interpolated images.
        let Ok(image) = PdfImage::from_custom(pixels, false) else {
            return;
        };
        self.surface.push_transform(&pdf_transform(transform));
        self.surface.draw_image(image, size);
        self.surface.pop();
    }

    fn image(&mut self, image: Image<'_, '_>, transform: Affine) {
        match image {
            Image::Raster(raster) => {
                let mut decoded = None;
                raster.with_rgba(|data, alpha| decoded = Some((data, alpha)), None);
                let Some((data, alpha)) = decoded else {
                    return;
                };
                let (x, y) = data.scale_factors();
                let transform = transform * Affine::scale_non_uniform(f64::from(x), f64::from(y));
                if let Some(pixels) = Pixels::decoded(data, alpha) {
                    self.place(pixels, transform);
                }
            }
            Image::Stencil(stencil) => {
                let mut decoded = None;
                stencil.with_stencil(|luma, paint| decoded = Some((luma, paint.clone())), None);
                let Some((luma, paint)) = decoded else {
                    return;
                };
                let (x, y) = luma.scale_factors;
                let transform = transform * Affine::scale_non_uniform(f64::from(x), f64::from(y));
                self.stencil(luma, &paint, transform);
            }
        }
    }

    /// A constant-color sample covers the original image bounds. Binary coverage
    /// uses only the black/white endpoints of a luminosity mask. Intermediate
    /// alpha values retain the image soft mask to avoid any gray-profile mapping.
    fn stencil_ink(
        &mut self,
        color: [u8; 3],
        luma: LumaData,
        transform: Affine,
    ) -> Option<(Pixels, Option<Mask>)> {
        // A separate PDF mask has fixed resource overhead. Small binary
        // images stay on the original image with its attached soft mask.
        const MIN_MASK_PIXELS: usize = 512 * 1024;
        let pixels = Pixels::len(luma.width, luma.height, 1)?;
        let masked = luma.data.contains(&0);
        if self.depth >= flatten::MAX_DEPTH
            || luma.data.len() != pixels
            || (masked && pixels < MIN_MASK_PIXELS)
            || !luma.data.iter().all(|value| matches!(value, 0 | 255))
        {
            return Some((Pixels::stencil(color, luma)?, None));
        }
        let mask = if masked {
            let gray = Pixels::gray(luma)?;
            let stream = self.nested(|painter| painter.place(gray, transform))?;
            Some(Mask::new(stream, PdfMaskType::Luminosity))
        } else {
            // An opaque stencil is legal even in PDF/A-1.
            None
        };
        let ink = Pixels::new(color.to_vec(), None, 1, 1, ImageColorspace::Rgb)?;
        Some((ink, mask))
    }

    /// A stencil mask: `paint` where the mask is set.
    fn stencil(&mut self, luma: LumaData, paint: &Paint<'_>, transform: Affine) {
        let area = Rect::new(0.0, 0.0, f64::from(luma.width), f64::from(luma.height));
        match paint {
            Paint::Color(color) => {
                let [red, green, blue, alpha] = color.to_rgba().to_rgba8();
                let Some(size) = Size::from_wh(luma.width as f32, luma.height as f32) else {
                    return;
                };
                let Some((ink, mask)) = self.stencil_ink([red, green, blue], luma, transform)
                else {
                    return;
                };
                if alpha < u8::MAX {
                    self.surface
                        .push_opacity(normalized(f32::from(alpha) / 255.0));
                }
                let masked = mask.is_some();
                if let Some(mask) = mask {
                    self.surface.push_mask(mask);
                }
                self.place_sized(ink, transform, size);
                if masked {
                    self.surface.pop();
                }
                if alpha < u8::MAX {
                    self.surface.pop();
                }
            }
            Paint::Pattern(_) => {
                let Some(pixels) = Pixels::gray(luma) else {
                    return;
                };
                let Some(stream) = self.nested(|painter| painter.place(pixels, transform)) else {
                    return;
                };
                self.surface
                    .push_mask(Mask::new(stream, PdfMaskType::Luminosity));
                self.fill(&area.to_path(0.1), transform, paint, FillRule::NonZero);
                self.surface.pop();
            }
        }
    }
}

impl<'a> Device<'a> for Painter<'_, '_> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, draw_mode: &DrawMode) {
        if self.hidden == 0 && !matches!(draw_mode, DrawMode::Invisible) {
            self.record(|recorder| recorder.path(path, &props, draw_mode));
        }
        self.element(props.soft_mask.as_ref(), props.blend_mode, |painter| {
            painter.shape(path, props.transform, &props.paint, draw_mode);
        });
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        self.record(|recorder| recorder.clip(clip_path));
        if self.hidden > 0 {
            self.push_layer(Layer {
                pushes: 0,
                hides: false,
            });
            return;
        }
        match pdf_path(&clip_path.path) {
            Some(path) => {
                self.surface
                    .push_clip_path(&path, &pdf_fill_rule(clip_path.fill));
                self.push_layer(Layer {
                    pushes: 1,
                    hides: false,
                });
            }
            // A clip without area hides everything.
            None => self.push_layer(Layer {
                pushes: 0,
                hides: true,
            }),
        }
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend_mode: BlendMode,
    ) {
        if mask.is_some() {
            self.recording = None;
        } else {
            self.record(|recorder| recorder.group(opacity, blend_mode));
        }
        let mut layer = Layer {
            pushes: 0,
            hides: false,
        };
        if self.hidden > 0 {
            self.push_layer(layer);
            return;
        }
        if opacity <= 0.0 {
            layer.hides = true;
            self.push_layer(layer);
            return;
        }
        if blend_mode != BlendMode::Normal {
            self.surface.push_blend_mode(pdf_blend_mode(blend_mode));
            layer.pushes += 1;
        }
        let mut isolated = false;
        if let Some(mask) = &mask {
            match self.mask(mask) {
                Some(mask) => {
                    self.surface.push_mask(mask);
                    layer.pushes += 1;
                    isolated = true;
                }
                None => layer.hides = true,
            }
        }
        if opacity < 1.0 {
            self.surface.push_opacity(normalized(opacity));
            layer.pushes += 1;
        } else if blend_mode != BlendMode::Normal && !isolated {
            // The group is blended as a whole.
            self.surface.push_isolated();
            layer.pushes += 1;
        }
        self.push_layer(layer);
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        draw_mode: &DrawMode,
    ) {
        if self.hidden > 0 || matches!(draw_mode, DrawMode::Invisible) {
            return;
        }
        let mut outlines = BezPath::new();
        for glyph in glyph_run.glyphs() {
            match &**glyph {
                Glyph::Outline(outline) => {
                    outlines.extend(glyph.transform() * outline.outline());
                }
                Glyph::Type3(type3) => {
                    self.recording = None;
                    if self.depth < flatten::MAX_DEPTH {
                        self.depth += 1;
                        type3.interpret(self, props.transform, glyph.transform(), &props.paint);
                        self.depth -= 1;
                    }
                }
            }
        }
        if !outlines.elements().is_empty() {
            self.draw_path(&outlines, props, draw_mode);
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.recording = None;
        self.element(props.soft_mask.as_ref(), props.blend_mode, |painter| {
            painter.image(image, props.transform);
        });
    }

    fn pop_clip(&mut self) {
        self.record(flatten::Recorder::pop_clip);
        self.pop_layer();
    }

    fn pop_transparency_group(&mut self) {
        self.record(flatten::Recorder::pop_group);
        self.pop_layer();
    }
}

/// Decoded pixels as a krilla image: 8-bit RGB or gray, optionally with an
/// alpha channel of the same size.
#[derive(Clone, Hash)]
struct Pixels {
    color: Arc<Vec<u8>>,
    alpha: Option<Arc<Vec<u8>>>,
    width: u32,
    height: u32,
    space: ImageColorspace,
}

impl Pixels {
    /// `width` × `height` × `channels` bytes, if that fits in memory.
    fn len(width: u32, height: u32, channels: u64) -> Option<usize> {
        usize::try_from(
            u64::from(width)
                .checked_mul(u64::from(height))?
                .checked_mul(channels)?,
        )
        .ok()
    }

    fn new(
        color: Vec<u8>,
        alpha: Option<Vec<u8>>,
        width: u32,
        height: u32,
        space: ImageColorspace,
    ) -> Option<Self> {
        let channels = match space {
            ImageColorspace::Rgb => 3,
            ImageColorspace::Luma => 1,
            ImageColorspace::Cmyk => 4,
        };
        let pixels = Self::len(width, height, 1)?;
        if pixels == 0 || color.len() != Self::len(width, height, channels)? {
            return None;
        }
        // An opaque alpha channel would only add a soft mask.
        let alpha = alpha.filter(|alpha| alpha.iter().any(|&value| value < u8::MAX));
        if alpha.as_ref().is_some_and(|alpha| alpha.len() != pixels) {
            return None;
        }
        Some(Self {
            color: Arc::new(color),
            alpha: alpha.map(Arc::new),
            width,
            height,
            space,
        })
    }

    /// A decoded image with its alpha channel, resampled to the image's
    /// size (nearest neighbour) when it differs.
    fn decoded(data: ImageData, alpha: Option<LumaData>) -> Option<Self> {
        let (color, width, height, space) = match data {
            ImageData::Rgb(rgb) => (rgb.data, rgb.width, rgb.height, ImageColorspace::Rgb),
            ImageData::Luma(luma) => (luma.data, luma.width, luma.height, ImageColorspace::Luma),
        };
        let alpha = alpha.and_then(|alpha| resample(alpha, width, height));
        Self::new(color, alpha, width, height, space)
    }

    /// A stencil mask in one color.
    fn stencil(color: [u8; 3], luma: LumaData) -> Option<Self> {
        let pixels = Self::len(luma.width, luma.height, 1)?;
        let mut channels = Vec::with_capacity(pixels.checked_mul(3)?);
        for _ in 0..pixels {
            channels.extend_from_slice(&color);
        }
        Self::new(
            channels,
            Some(luma.data),
            luma.width,
            luma.height,
            ImageColorspace::Rgb,
        )
    }

    /// A stencil mask as gray values.
    fn gray(luma: LumaData) -> Option<Self> {
        Self::new(
            luma.data,
            None,
            luma.width,
            luma.height,
            ImageColorspace::Luma,
        )
    }

    /// Straight RGBA pixels.
    fn rgba(data: &[u8], width: u32, height: u32, transparent: bool) -> Option<Self> {
        let pixels = Self::len(width, height, 1)?;
        let mut color = Vec::with_capacity(pixels.checked_mul(3)?);
        let mut alpha = Vec::with_capacity(if transparent { pixels } else { 0 });
        for &[red, green, blue, opacity] in data.as_chunks::<4>().0 {
            color.extend_from_slice(&[red, green, blue]);
            if transparent {
                alpha.push(opacity);
            }
        }
        Self::new(
            color,
            transparent.then_some(alpha),
            width,
            height,
            ImageColorspace::Rgb,
        )
    }
}

impl CustomImage for Pixels {
    fn color_channel(&self) -> &[u8] {
        &self.color
    }

    fn alpha_channel(&self) -> Option<&[u8]> {
        self.alpha.as_deref().map(Vec::as_slice)
    }

    fn bits_per_component(&self) -> BitsPerComponent {
        BitsPerComponent::Eight
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }

    fn color_space(&self) -> ImageColorspace {
        self.space
    }
}

/// `alpha` at `width` × `height`, nearest neighbour.
fn resample(alpha: LumaData, width: u32, height: u32) -> Option<Vec<u8>> {
    if alpha.width == width && alpha.height == height {
        return Some(alpha.data);
    }
    if alpha.width == 0 || alpha.height == 0 {
        return None;
    }
    let source = usize::try_from(alpha.width).ok()?;
    let mut resampled = Vec::with_capacity(Pixels::len(width, height, 1)?);
    for y in 0..height {
        let row = u64::from(y) * u64::from(alpha.height) / u64::from(height);
        let row = usize::try_from(row).ok()?.checked_mul(source)?;
        for x in 0..width {
            let column = u64::from(x) * u64::from(alpha.width) / u64::from(width);
            let column = usize::try_from(column).ok()?;
            resampled.push(alpha.data.get(row + column).copied().unwrap_or(u8::MAX));
        }
    }
    Some(resampled)
}

/// `Some` for a transform that does not collapse the plane.
fn invertible(transform: Affine) -> Option<Affine> {
    let determinant = transform.determinant();
    (determinant.is_finite() && determinant.abs() > 1e-12).then_some(transform)
}

/// The outline of a stroke in device space, for shadings drawn as
/// textures.
fn stroke_outline(path: &BezPath, props: &StrokeProps, transform: Affine) -> BezPath {
    let scale = transform.determinant().abs().sqrt().max(1e-6);
    // A width of zero is the thinnest line a device can draw.
    let width = f64::from(props.line_width).max(0.25 / scale);
    let mut style = kurbo::Stroke::new(width)
        .with_caps(props.line_cap)
        .with_join(props.line_join)
        .with_miter_limit(f64::from(props.miter_limit));
    if let Some(dash) = dash(props) {
        style = style.with_dashes(
            f64::from(dash.offset),
            dash.array.iter().map(|&length| f64::from(length)),
        );
    }
    transform
        * kurbo::stroke(
            path.iter(),
            &style,
            &kurbo::StrokeOpts::default(),
            0.05 / scale,
        )
}

fn pdf_path(path: &BezPath) -> Option<Path> {
    let point = |point: kurbo::Point| (point.x as f32, point.y as f32);
    let mut builder = PathBuilder::new();
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(to) => {
                let (x, y) = point(to);
                builder.move_to(x, y);
            }
            PathEl::LineTo(to) => {
                let (x, y) = point(to);
                builder.line_to(x, y);
            }
            PathEl::QuadTo(control, to) => {
                let ((x1, y1), (x, y)) = (point(control), point(to));
                builder.quad_to(x1, y1, x, y);
            }
            PathEl::CurveTo(first, second, to) => {
                let ((x1, y1), (x2, y2), (x, y)) = (point(first), point(second), point(to));
                builder.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathEl::ClosePath => builder.close(),
        }
    }
    builder.finish()
}

fn pdf_transform(transform: Affine) -> Transform {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    Transform::from_row(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32)
}

fn normalized(value: f32) -> NormalizedF32 {
    NormalizedF32::new(value.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

/// 8-bit sRGB and the opacity of a color.
fn solid(color: &Color) -> (rgb::Color, NormalizedF32) {
    let [red, green, blue, alpha] = color.to_rgba().to_rgba8();
    (
        rgb::Color::new(red, green, blue),
        normalized(f32::from(alpha) / 255.0),
    )
}

/// A gradient with `transform` from its own space into the element's.
fn pdf_gradient(gradient: &SvgGradient, transform: Affine) -> Option<PdfPaint> {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let stops: Vec<Stop> = gradient
        .stops
        .iter()
        .map(|stop| {
            let [red, green, blue, alpha] = stop.color;
            Stop {
                offset: normalized(stop.offset),
                color: rgb::Color::new(channel(red), channel(green), channel(blue)).into(),
                opacity: normalized(alpha),
            }
        })
        .collect();
    if stops.is_empty() {
        return None;
    }
    let transform = pdf_transform(transform);
    Some(match gradient.kind {
        SvgGradientKind::Linear { start, end } => LinearGradient {
            x1: start.x as f32,
            y1: start.y as f32,
            x2: end.x as f32,
            y2: end.y as f32,
            transform,
            spread_method: SpreadMethod::Pad,
            stops,
            anti_alias: false,
        }
        .into(),
        SvgGradientKind::Radial {
            start_center,
            start_radius,
            end_center,
            end_radius,
        } => RadialGradient {
            fx: start_center.x as f32,
            fy: start_center.y as f32,
            fr: start_radius,
            cx: end_center.x as f32,
            cy: end_center.y as f32,
            cr: end_radius,
            transform,
            spread_method: SpreadMethod::Pad,
            stops,
            anti_alias: false,
        }
        .into(),
    })
}

fn pdf_fill_rule(rule: FillRule) -> PdfFillRule {
    match rule {
        FillRule::NonZero => PdfFillRule::NonZero,
        FillRule::EvenOdd => PdfFillRule::EvenOdd,
    }
}

fn line_cap(cap: kurbo::Cap) -> LineCap {
    match cap {
        kurbo::Cap::Butt => LineCap::Butt,
        kurbo::Cap::Round => LineCap::Round,
        kurbo::Cap::Square => LineCap::Square,
    }
}

fn line_join(join: kurbo::Join) -> LineJoin {
    match join {
        kurbo::Join::Miter => LineJoin::Miter,
        kurbo::Join::Round => LineJoin::Round,
        kurbo::Join::Bevel => LineJoin::Bevel,
    }
}

/// The dash of a stroke; `None` for a solid line or a dash array PDF
/// does not allow (negative lengths, all zero).
fn dash(props: &StrokeProps) -> Option<StrokeDash> {
    let array = &props.dash_array;
    let valid = !array.is_empty()
        && array
            .iter()
            .all(|length| length.is_finite() && *length >= 0.0)
        && array.iter().sum::<f32>() > 0.0
        && props.dash_offset.is_finite();
    valid.then(|| StrokeDash {
        array: array.to_vec(),
        offset: props.dash_offset,
    })
}

fn pdf_blend_mode(mode: BlendMode) -> PdfBlendMode {
    match mode {
        BlendMode::Normal => PdfBlendMode::Normal,
        BlendMode::Multiply => PdfBlendMode::Multiply,
        BlendMode::Screen => PdfBlendMode::Screen,
        BlendMode::Overlay => PdfBlendMode::Overlay,
        BlendMode::Darken => PdfBlendMode::Darken,
        BlendMode::Lighten => PdfBlendMode::Lighten,
        BlendMode::ColorDodge => PdfBlendMode::ColorDodge,
        BlendMode::ColorBurn => PdfBlendMode::ColorBurn,
        BlendMode::HardLight => PdfBlendMode::HardLight,
        BlendMode::SoftLight => PdfBlendMode::SoftLight,
        BlendMode::Difference => PdfBlendMode::Difference,
        BlendMode::Exclusion => PdfBlendMode::Exclusion,
        BlendMode::Hue => PdfBlendMode::Hue,
        BlendMode::Saturation => PdfBlendMode::Saturation,
        BlendMode::Color => PdfBlendMode::Color,
        BlendMode::Luminosity => PdfBlendMode::Luminosity,
    }
}
