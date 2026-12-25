//! SVG drawings as self-contained operations in SVG user units. Text becomes
//! outlines, so a client can keep a graphic across revisions without the
//! fonts of the page around it.

use crate::assets::{Assets, SvgImage};
use crate::display::{
    Affine, FillRule, Gradient, GradientKind, LineCap, LineJoin, Paint, Spread, TextItem,
    VectorClip, VectorFill, VectorOp, VectorStroke,
};
use crate::error::Error;
use crate::fonts::sfnt::GlyphId;
use crate::geometry::{Affine as Transform, BezPath};
use crate::output::{SvgGlyphs, vector_path};
use crate::pdf::rgb;
use crate::pdf::text::{Font, has_color_glyph};
use crate::text::{FontRegistry, TextContext};

use super::color;
use super::glyphs::outline;
use super::sink::{Sink, op};

/// Writes drawings and color glyphs.
pub(super) struct Graphics<'a> {
    fonts: &'a FontRegistry,
    pub(super) svg: SvgGlyphs,
    /// Whether a drawing had content without an equivalent.
    pub(super) unsupported: bool,
}

impl<'a> Graphics<'a> {
    pub(super) fn new(text: TextContext<'a>, assets: &Assets<'_>) -> Self {
        Self {
            fonts: text.fonts,
            svg: SvgGlyphs::new(text.fonts, assets, text.limits, text.cancel),
            unsupported: false,
        }
    }

    /// The natural size, the visible area and the operations of an SVG image.
    pub(super) fn image(&mut self, svg: &SvgImage) -> Result<Vec<u8>, Error> {
        let mut out = Sink::default();
        out.f32s(&[svg.width, svg.height]);
        out.f32s(&[0.0, 0.0, svg.width, svg.height]);
        self.ops(&mut out, &svg.drawing.ops)?;
        Ok(out.into_bytes())
    }

    /// A color glyph as a graphic of one em by one em, whose origin is the
    /// glyph's, with the area around it. `None` for a broken glyph, which shows
    /// its outline.
    pub(super) fn glyph(
        &mut self,
        font: &Font,
        glyph: u16,
        color: [f32; 3],
    ) -> Result<Option<Vec<u8>>, Error> {
        let mut ops = Sink::default();
        let id = GlyphId::new(u32::from(glyph));
        let area = color::draw(&mut ops, font, id, device_color(color), self)?;
        Ok(area.map(|area| {
            let mut out = Sink::default();
            let size = font.units_per_em();
            out.f32s(&[size, size]);
            out.f32s(&[area.x0, area.y0, area.width(), area.height()].map(|value| value as f32));
            out.raw(ops.bytes());
            out.into_bytes()
        }))
    }

    pub(super) fn ops(&mut self, out: &mut Sink, ops: &[VectorOp]) -> Result<(), Error> {
        for op in ops {
            match op {
                VectorOp::PushTransform(Affine(matrix)) => {
                    out.u8(op::PUSH_TRANSFORM);
                    out.f32s(matrix);
                }
                VectorOp::PushClip(VectorClip::Path(path, clip_rule)) => {
                    out.u8(op::PUSH_CLIP);
                    out.u8(rule(*clip_rule));
                    out.path(vector_path(path).as_ref());
                }
                VectorOp::PushClip(VectorClip::Mask(content)) => {
                    let mut mask = Sink::default();
                    self.ops(&mut mask, &content.ops)?;
                    out.u8(op::PUSH_MASK);
                    out.block(mask.bytes());
                }
                VectorOp::PushOpacity(opacity) => {
                    out.u8(op::PUSH_OPACITY);
                    out.f32(opacity.clamp(0.0, 1.0));
                }
                VectorOp::Pop => out.u8(op::POP),
                VectorOp::Path(item) => {
                    if let Some(path) = vector_path(&item.path) {
                        paint(out, &path, item.fill.as_ref(), item.stroke.as_ref());
                    }
                }
                VectorOp::Text(item) => self.text(out, item)?,
                VectorOp::Image(item) => match item.image.pdf.web_file() {
                    Some(file) => {
                        out.u8(op::PICTURE);
                        out.f32s(&[item.x, item.y, item.width, item.height]);
                        out.block(&file);
                    }
                    None => self.unsupported = true,
                },
            }
        }
        Ok(())
    }

    fn text(&mut self, out: &mut Sink, item: &TextItem) -> Result<(), Error> {
        let Some(font) = self.fonts.pdf_font(&item.font) else {
            self.unsupported = true;
            return Ok(());
        };
        let scale = f64::from(item.size / font.units_per_em());
        let mut path = BezPath::new();
        let mut colored = Sink::default();
        let mut x = item.x;
        for glyph in &item.glyphs {
            let left = f64::from(x + glyph.x_offset * item.size);
            let baseline = f64::from(item.baseline - glyph.y_offset * item.size);
            x += glyph.advance * item.size;
            let id = GlyphId::new(u32::from(glyph.id));
            if has_color_glyph(&font, id) {
                let mut content = Sink::default();
                let (color, opacity) = flat_paint(item.fill.as_ref());
                if color::draw(&mut content, &font, id, device_color(color), self)?.is_some() {
                    colored.u8(op::PUSH_TRANSFORM);
                    colored.matrix(&Transform::new([scale, 0.0, 0.0, scale, left, baseline]));
                    colored.u8(op::PUSH_OPACITY);
                    colored.f32(opacity);
                    colored.raw(content.bytes());
                    colored.u8(op::POP);
                    colored.u8(op::POP);
                    continue;
                }
            }
            let transform = Transform::new([scale, 0.0, 0.0, -scale, left, baseline]);
            path.extend(
                outline(&font, glyph.id)
                    .iter()
                    .map(|element| transform * element),
            );
        }
        paint(out, &path, item.fill.as_ref(), item.stroke.as_ref());
        out.raw(colored.bytes());
        Ok(())
    }
}

/// The color and opacity around a color glyph, black for a gradient.
fn flat_paint(fill: Option<&VectorFill>) -> ([f32; 3], f32) {
    match fill {
        Some(VectorFill {
            paint: Paint::Color(color),
            opacity,
            ..
        }) => (*color, opacity.clamp(0.0, 1.0)),
        Some(fill) => ([0.0; 3], fill.opacity.clamp(0.0, 1.0)),
        None => ([0.0; 3], 1.0),
    }
}

/// Rounded like the colors of the PDF output.
fn device_color(color: [f32; 3]) -> rgb::Color {
    let [r, g, b] = color.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8);
    rgb::Color::new(r, g, b)
}

fn paint(out: &mut Sink, path: &BezPath, fill: Option<&VectorFill>, stroke: Option<&VectorStroke>) {
    if let Some(fill) = fill {
        match &fill.paint {
            Paint::Color(color) => {
                out.u8(op::FILL);
                out.u8(rule(fill.rule));
                out.color(*color, fill.opacity);
            }
            Paint::Gradient(gradient) => {
                out.u8(op::FILL_GRADIENT);
                out.u8(rule(fill.rule));
                write_gradient(out, gradient, fill.opacity);
            }
        }
        out.path(Some(path));
    }
    if let Some(stroke) = stroke {
        let style = |out: &mut Sink| {
            stroke_style(
                out,
                stroke.width,
                stroke.cap,
                stroke.join,
                stroke.miter_limit,
                stroke.dash.as_ref(),
            );
        };
        match &stroke.paint {
            Paint::Color(color) => {
                out.u8(op::STROKE);
                style(out);
                out.color(*color, stroke.opacity);
            }
            Paint::Gradient(gradient) => {
                out.u8(op::STROKE_GRADIENT);
                style(out);
                write_gradient(out, gradient, stroke.opacity);
            }
        }
        out.path(Some(path));
    }
}

pub(super) fn write_gradient(out: &mut Sink, gradient: &Gradient, opacity: f32) {
    out.f32(opacity.clamp(0.0, 1.0));
    out.f32s(&gradient.transform.0);
    out.u8(match gradient.spread {
        Spread::Pad => 0,
        Spread::Reflect => 1,
        Spread::Repeat => 2,
    });
    match gradient.kind {
        GradientKind::Linear { x1, y1, x2, y2 } => {
            out.u8(0);
            out.f32s(&[x1, y1, x2, y2]);
        }
        GradientKind::Radial {
            cx,
            cy,
            r,
            fx,
            fy,
            fr,
        } => {
            out.u8(1);
            out.f32s(&[fx, fy, fr, cx, cy, r]);
        }
        GradientKind::Conic => {
            out.u8(2);
            // The center and the angles of the first and the last stop.
            out.f32s(&[0.0, 0.0, 0.0, 360.0]);
        }
    }
    out.count(gradient.stops.len());
    for stop in gradient.stops.iter() {
        out.f32(stop.offset.clamp(0.0, 1.0));
        out.color(stop.color, stop.opacity);
    }
}

pub(super) fn stroke_style(
    out: &mut Sink,
    width: f32,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
    dash: Option<&(Vec<f32>, f32)>,
) {
    out.f32(width);
    out.u8(match cap {
        LineCap::Butt => 0,
        LineCap::Round => 1,
        LineCap::Square => 2,
    });
    out.u8(match join {
        LineJoin::Miter => 0,
        LineJoin::Round => 1,
        LineJoin::Bevel => 2,
    });
    out.f32(miter_limit);
    out.dash(dash);
}

pub(super) fn rule(rule: FillRule) -> u8 {
    match rule {
        FillRule::NonZero => 0,
        FillRule::EvenOdd => 1,
    }
}
