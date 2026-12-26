//! Writes vector drawings (SVGs): paths with fills, strokes and
//! shadings, clip paths (PDF clip paths, or alpha masks for what those
//! cannot express), group opacity, images and real text in the engine's
//! fonts.
//!
//! The operations are flat, so the writer iterates; only an alpha mask's
//! content is drawn by a nested call, at most `svg::MAX_CLIP_DEPTH` deep.
//! Pops without a push are ignored and missing pops are added, so a drawing
//! can never unbalance the PDF surface.

use std::collections::HashMap;

use crate::geometry::{Affine as PdfAffine, BezPath};
use crate::pdf::Graphic;
use crate::pdf::NormalizedF32;
use crate::pdf::Surface;
use crate::pdf::rgb;
use crate::pdf::{
    ConicGradient, Fill as PdfFill, FillRule as PdfFillRule, LineCap as PdfLineCap,
    LineJoin as PdfLineJoin, LinearGradient, Paint as PdfPaint, RadialGradient, SpreadMethod,
    Stop as PdfStop, Stroke as PdfStroke, StrokeDash,
};
use crate::pdf::{Mask, MaskType};

use crate::assets::SvgImage;
use crate::display::{
    Affine, Drawing, FillRule, Gradient, GradientKind, GradientPath, LineCap, LineJoin, Paint,
    PathItem, Segment, ShadowItem, Spread, TextItem, VectorClip, VectorFill, VectorOp, VectorPath,
    VectorStroke,
};
use crate::error::{Error, ErrorCode};
use crate::svg::MAX_CLIP_DEPTH;
use crate::text::{FontInstance, FontRegistry};

use super::RasterDiagnostics;
use super::geom::{self, PathBuilder, Rect, Size};

/// The PDF fonts of a render: registered faces and the variable font
/// instances made for it.
pub(super) struct Fonts<'a> {
    registry: &'a FontRegistry,
    instances: HashMap<FontInstance, crate::pdf::text::Font>,
}

impl<'a> Fonts<'a> {
    pub(super) fn new(registry: &'a FontRegistry) -> Self {
        Self {
            registry,
            instances: HashMap::new(),
        }
    }

    /// The PDF font of a face at its variable font instance.
    pub(super) fn get(&mut self, instance: &FontInstance) -> Result<crate::pdf::text::Font, Error> {
        if instance.variation.is_default() {
            return self
                .registry
                .face(instance.id)
                .map(|face| face.pdf.clone())
                .ok_or_else(|| Error::new(ErrorCode::Internal, "font missing at write time"));
        }
        if let Some(font) = self.instances.get(instance) {
            return Ok(font.clone());
        }
        let font = self.registry.pdf_font(instance).ok_or_else(|| {
            Error::new(
                ErrorCode::UnsupportedFont,
                format!(
                    "font {} has no instance at the requested axis positions",
                    instance.id.index()
                ),
            )
        })?;
        self.instances.insert(instance.clone(), font.clone());
        Ok(font)
    }
}

/// Opaque geometric content can be moved into a form without transferring
/// fonts, marked content or transparency groups to a new resource.
pub(super) fn can_reuse(svg: &SvgImage) -> bool {
    let mut paths = 0;
    for op in &svg.drawing.ops {
        match op {
            VectorOp::Path(path) => {
                if path.fill.as_ref().is_some_and(|fill| {
                    fill.opacity != 1.0 || !matches!(fill.paint, Paint::Color(_))
                }) || path.stroke.as_ref().is_some_and(|stroke| {
                    stroke.opacity != 1.0 || !matches!(stroke.paint, Paint::Color(_))
                }) {
                    return false;
                }
                paths += 1;
            }
            VectorOp::PushTransform(_)
            | VectorOp::PushClip(VectorClip::Path(_, _))
            | VectorOp::Pop => {}
            _ => return false,
        }
    }
    paths >= 8
}

/// Draws an SVG scaled from its natural size to `size` and clipped to it.
pub(super) fn draw_svg(
    surface: &mut Surface<'_>,
    svg: &SvgImage,
    size: Size,
    fonts: &mut Fonts<'_>,
    form: Option<&mut Option<Graphic>>,
    diagnostics: Option<&mut RasterDiagnostics<'_>>,
) -> Result<(), Error> {
    let (width, height) = (svg.width, svg.height);
    let Some(bounds) = Rect::from_xywh(0.0, 0.0, width, height) else {
        return Ok(());
    };
    let (scale_x, scale_y) = (size.width() / width, size.height() / height);
    if !scale_x.is_normal() || !scale_y.is_normal() {
        return Ok(());
    }
    surface.push_transform(&geom::scale(scale_x, scale_y));
    let clip = bounds.path();
    if let Some(clip) = &clip {
        surface.push_clip_path(clip, &PdfFillRule::NonZero);
    }
    let result = match form {
        Some(slot) => draw_form(surface, svg, slot),
        None => draw_ops(surface, &svg.drawing.ops, &mut Some(fonts), 0, diagnostics),
    };
    if clip.is_some() {
        surface.pop();
    }
    surface.pop();
    surface.set_stroke(None);
    result
}

fn draw_form(
    surface: &mut Surface<'_>,
    svg: &SvgImage,
    slot: &mut Option<Graphic>,
) -> Result<(), Error> {
    if let Some(graphic) = slot {
        surface.draw_graphic(graphic.clone());
        return Ok(());
    }
    let mut builder = surface.stream_builder();
    let mut inner = builder.surface();
    let drawn = draw_ops(&mut inner, &svg.drawing.ops, &mut None, 0, None);
    inner.finish();
    let stream = builder.finish();
    drawn?;
    let graphic = Graphic::new(stream, false);
    surface.draw_graphic(graphic.clone());
    *slot = Some(graphic);
    Ok(())
}

/// Paints a glyph in font design units, without clipping to the em square.
pub(super) fn draw_svg_glyph(surface: &mut Surface<'_>, drawing: &Drawing) -> Result<(), Error> {
    draw_ops(surface, &drawing.ops, &mut None, 0, None)
}

fn draw_ops(
    surface: &mut Surface<'_>,
    ops: &[VectorOp],
    fonts: &mut Option<&mut Fonts<'_>>,
    depth: u32,
    mut diagnostics: Option<&mut RasterDiagnostics<'_>>,
) -> Result<(), Error> {
    let mut open = 0_usize;
    let result = (|| {
        for op in ops {
            match op {
                VectorOp::PushTransform(affine) => {
                    surface.push_transform(&transform(*affine));
                    open += 1;
                }
                VectorOp::PushClip(VectorClip::Path(path, rule)) => {
                    match build(path) {
                        Some(path) => surface.push_clip_path(&path, &fill_rule(*rule)),
                        // A path without area clips everything away.
                        None => surface.push_opacity(NormalizedF32::ZERO),
                    }
                    open += 1;
                }
                VectorOp::PushClip(VectorClip::Mask(content)) => {
                    if depth >= MAX_CLIP_DEPTH {
                        return Err(Error::new(
                            ErrorCode::Internal,
                            "SVG clip masks nest deeper than the converter allows",
                        ));
                    }
                    let stream = {
                        let mut builder = surface.stream_builder();
                        let mut mask_surface = builder.surface();
                        let drawn = draw_ops(
                            &mut mask_surface,
                            &content.ops,
                            fonts,
                            depth + 1,
                            diagnostics.as_deref_mut(),
                        );
                        mask_surface.finish();
                        drawn?;
                        builder.finish()
                    };
                    surface.push_mask(Mask::new(stream, MaskType::Alpha));
                    open += 1;
                }
                VectorOp::PushOpacity(opacity) => {
                    surface.push_opacity(normalized(*opacity));
                    open += 1;
                }
                VectorOp::Pop => {
                    if open > 0 {
                        surface.pop();
                        open -= 1;
                    }
                }
                VectorOp::Path(item) => draw_path(surface, item),
                VectorOp::Text(item) => {
                    let fonts = fonts.as_deref_mut().ok_or_else(|| {
                        Error::new(
                            ErrorCode::Internal,
                            "an OpenType SVG drawing contains an unconverted text element",
                        )
                    })?;
                    draw_text(surface, item, fonts)?;
                }
                VectorOp::Image(item) => {
                    if let Some(size) = Size::from_wh(item.width, item.height) {
                        surface.push_transform(&geom::translate(item.x, item.y));
                        if let Some(diagnostics) = diagnostics.as_deref_mut() {
                            diagnostics.record(surface, &item.image.pdf, size);
                        }
                        surface.draw_image(item.image.pdf.clone(), size.to_pdf());
                        surface.pop();
                    }
                }
            }
        }
        Ok(())
    })();
    for _ in 0..open {
        surface.pop();
    }
    result
}

fn draw_path(surface: &mut Surface<'_>, item: &PathItem) {
    let Some(path) = build(&item.path) else {
        return;
    };
    surface.set_fill(item.fill.as_ref().map(pdf_fill));
    surface.set_stroke(item.stroke.as_ref().map(pdf_stroke));
    surface.draw_path(&path);
    surface.set_stroke(None);
}

fn draw_text(
    surface: &mut Surface<'_>,
    item: &TextItem,
    fonts: &mut Fonts<'_>,
) -> Result<(), Error> {
    let font = fonts.get(&item.font)?;
    surface.set_fill(item.fill.as_ref().map(pdf_fill));
    surface.set_stroke(item.stroke.as_ref().map(pdf_stroke));
    surface.draw_glyphs(
        geom::point(item.x, item.baseline),
        &item.glyphs,
        font,
        &item.text,
        item.size,
        false,
    );
    surface.set_stroke(None);
    Ok(())
}

pub(crate) fn build(path: &VectorPath) -> Option<BezPath> {
    let mut builder = PathBuilder::new();
    for segment in &path.segments {
        match *segment {
            Segment::MoveTo(x, y) => builder.move_to(x, y),
            Segment::LineTo(x, y) => builder.line_to(x, y),
            Segment::QuadTo(x1, y1, x, y) => builder.quad_to(x1, y1, x, y),
            Segment::CubicTo(x1, y1, x2, y2, x, y) => builder.cubic_to(x1, y1, x2, y2, x, y),
            Segment::Close => builder.close(),
        }
    }
    builder.finish()
}

fn transform(affine: Affine) -> PdfAffine {
    let [a, b, c, d, e, f] = affine.0;
    geom::transform(a, b, c, d, e, f)
}

pub(super) fn normalized(value: f32) -> NormalizedF32 {
    NormalizedF32::new(value.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

/// 8-bit DeviceRGB, like the rest of the document's colors.
pub(super) fn color(rgb: [f32; 3]) -> rgb::Color {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    rgb::Color::new(channel(rgb[0]), channel(rgb[1]), channel(rgb[2]))
}

pub(super) fn fill_rule(rule: FillRule) -> PdfFillRule {
    match rule {
        FillRule::NonZero => PdfFillRule::NonZero,
        FillRule::EvenOdd => PdfFillRule::EvenOdd,
    }
}

fn paint(paint: &Paint) -> PdfPaint {
    match paint {
        Paint::Color(rgb) => color(*rgb).into(),
        Paint::Gradient(gradient) => gradient_paint(gradient),
    }
}

/// The gradient behind a box.
pub(super) fn draw_gradient(surface: &mut Surface<'_>, item: &GradientPath) {
    if let Some(path) = build(&item.path) {
        surface.set_fill(Some(PdfFill {
            paint: gradient_paint(&item.gradient),
            opacity: NormalizedF32::ONE,
            rule: PdfFillRule::NonZero,
        }));
        surface.draw_path(&path);
    }
}

/// A soft shadow. Its coordinates start at the shape that casts it, so that
/// equal shadows share their mask.
pub(super) fn draw_shadow(surface: &mut Surface<'_>, item: &ShadowItem) {
    if let Some(path) = build(&item.area) {
        let mut fill = super::pdf_fill(item.fill);
        fill.rule = PdfFillRule::EvenOdd;
        surface.push_transform(&geom::translate(item.x, item.y));
        surface.draw_blurred(&path, &fill, item.shape, item.inset);
        surface.pop();
    }
}

fn gradient_paint(gradient: &Gradient) -> PdfPaint {
    let spread_method = match gradient.spread {
        Spread::Pad => SpreadMethod::Pad,
        Spread::Reflect => SpreadMethod::Reflect,
        Spread::Repeat => SpreadMethod::Repeat,
    };
    let stops: Vec<PdfStop> = gradient
        .stops
        .iter()
        .map(|stop| PdfStop {
            offset: normalized(stop.offset),
            color: color(stop.color).into(),
            opacity: normalized(stop.opacity),
        })
        .collect();
    let transform = transform(gradient.transform);
    match gradient.kind {
        GradientKind::Linear { x1, y1, x2, y2 } => LinearGradient {
            x1,
            y1,
            x2,
            y2,
            transform,
            spread_method,
            stops,
            anti_alias: false,
        }
        .into(),
        GradientKind::Radial {
            cx,
            cy,
            r,
            fx,
            fy,
            fr,
        } => RadialGradient {
            fx,
            fy,
            fr,
            cx,
            cy,
            cr: r,
            transform,
            spread_method,
            stops,
            anti_alias: false,
        }
        .into(),
        GradientKind::Conic => ConicGradient { transform, stops }.into(),
    }
}

fn pdf_fill(fill: &VectorFill) -> PdfFill {
    PdfFill {
        paint: paint(&fill.paint),
        opacity: normalized(fill.opacity),
        rule: fill_rule(fill.rule),
    }
}

fn pdf_stroke(stroke: &VectorStroke) -> PdfStroke {
    PdfStroke {
        paint: paint(&stroke.paint),
        width: stroke.width,
        miter_limit: stroke.miter_limit,
        line_cap: line_cap(stroke.cap),
        line_join: match stroke.join {
            LineJoin::Miter => PdfLineJoin::Miter,
            LineJoin::Round => PdfLineJoin::Round,
            LineJoin::Bevel => PdfLineJoin::Bevel,
        },
        opacity: normalized(stroke.opacity),
        dash: stroke.dash.as_ref().map(|(array, offset)| StrokeDash {
            array: array.clone(),
            offset: *offset,
        }),
    }
}

pub(super) fn line_cap(cap: LineCap) -> PdfLineCap {
    match cap {
        LineCap::Butt => PdfLineCap::Butt,
        LineCap::Round => PdfLineCap::Round,
        LineCap::Square => PdfLineCap::Square,
    }
}
