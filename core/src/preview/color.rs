//! Color glyphs as graphics in font units: `COLR` layers, OpenType SVG
//! documents and bitmaps, in the order of the PDF writer.

use crate::error::Error;
use crate::fonts::sfnt::GlyphId;
use crate::geometry::matrix::Matrix;
use crate::geometry::{Affine, Point, Rect};
use crate::pdf::text::Font;
use crate::pdf::text::color_glyph::{self, ColorLayers, Composition, Instruction, OutlinePath};
use crate::pdf::{BlendMode, Fill, FillRule, InnerPaint, SpreadMethod, Stop, rgb};

use super::graphic::Graphics;
use super::sink::{Sink, op};

/// Draws a glyph into `out`, y down from the baseline, and returns the area it
/// may cover. `None` for a font without a readable color glyph, whose outline
/// is drawn instead.
pub(super) fn draw(
    out: &mut Sink,
    font: &Font,
    glyph: GlyphId,
    color: rgb::Color,
    graphics: &mut Graphics<'_>,
) -> Result<Option<Rect>, Error> {
    if let Some(layers) = color_glyph::layers(font, color, glyph) {
        let Some(layers) = layers else {
            return Ok(Some(Rect::ZERO));
        };
        let bounds = layers.bounds.to_bez_path().control_box();
        draw_layers(out, layers);
        return Ok(Some(Rect::new(
            bounds.x0, -bounds.y1, bounds.x1, -bounds.y0,
        )));
    }
    if let Some(document) = color_glyph::document(font, glyph)
        && let Some(drawing) = graphics
            .svg
            .drawing(document, color, glyph, font.units_per_em())?
    {
        graphics.ops(out, &drawing.ops)?;
        // The document says where its em square is, not how far it draws.
        let em = f64::from(font.units_per_em());
        return Ok(Some(Rect::new(-em, -2.0 * em, 2.0 * em, em)));
    }
    if let Some((png, (width, height), transform)) = color_glyph::placed_png(font, glyph) {
        out.u8(op::PUSH_TRANSFORM);
        let transform = transform.to_affine();
        let (width, height) = (width as f32, height as f32);
        out.matrix(&transform);
        out.u8(op::PICTURE);
        out.f32s(&[0.0, 0.0, width, height]);
        out.block(png);
        out.u8(op::POP);
        let start = transform * Point::ZERO;
        let end = transform * Point::new(f64::from(width), f64::from(height));
        return Ok(Some(Rect::from_points(start, end)));
    }
    Ok(None)
}

fn draw_layers(out: &mut Sink, layers: ColorLayers) {
    out.u8(op::PUSH_TRANSFORM);
    out.matrix(&Matrix::from_scale(1.0, -1.0).to_affine());
    interpret(out, layers.instructions, &layers.bounds);
    out.u8(op::POP);
}

fn layer(out: &mut Sink, blend: BlendMode, content: impl FnOnce(&mut Sink)) {
    out.u8(op::PUSH_LAYER);
    out.u8(blend_code(blend));
    content(out);
    out.u8(op::POP);
}

fn interpret(out: &mut Sink, instructions: Vec<Instruction>, bounds: &OutlinePath) {
    for instruction in instructions {
        match instruction {
            Instruction::Layer(mode, instructions) => layer(out, mode.layer_blend(), |out| {
                interpret(out, instructions, bounds);
            }),
            Instruction::Composite {
                source,
                mode,
                backdrop,
            } => compose(out, Composition::of(source, mode, backdrop), bounds),
            Instruction::Filled(fill, mut clips) => {
                let filled = clips.pop().unwrap_or_else(|| bounds.clone());
                for clip in &clips {
                    out.u8(op::PUSH_CLIP);
                    out.u8(0);
                    out.path(Some(&clip.to_bez_path()));
                }
                paint(out, &fill, &filled);
                for _ in &clips {
                    out.u8(op::POP);
                }
            }
        }
    }
}

fn compose(out: &mut Sink, composition: Composition, bounds: &OutlinePath) {
    match composition {
        Composition::Group(parts) => layer(out, BlendMode::Normal, |out| {
            for part in parts {
                interpret(out, part, bounds);
            }
        }),
        Composition::Masked { visible, mask } => {
            let mut content = Sink::default();
            interpret(&mut content, mask, bounds);
            out.u8(op::PUSH_MASK);
            out.block(content.bytes());
            interpret(out, visible, bounds);
            out.u8(op::POP);
        }
        Composition::Blended {
            backdrop,
            blend,
            source,
        } => layer(out, BlendMode::Normal, |out| {
            interpret(out, backdrop, bounds);
            layer(out, blend, |out| interpret(out, source, bounds));
        }),
    }
}

fn paint(out: &mut Sink, fill: &Fill, path: &OutlinePath) {
    let rule = match fill.rule {
        FillRule::NonZero => 0,
        FillRule::EvenOdd => 1,
    };
    let opacity = fill.opacity.get();
    match &fill.paint.0 {
        InnerPaint::Color(color) => {
            let color = color.as_rgb();
            out.u8(op::FILL);
            out.u8(rule);
            out.color(channels(color), opacity);
        }
        InnerPaint::LinearGradient(gradient) => {
            gradient_head(
                out,
                rule,
                opacity,
                &gradient.transform,
                gradient.spread_method,
            );
            out.u8(0);
            out.f32s(&[gradient.x1, gradient.y1, gradient.x2, gradient.y2]);
            stops(out, &gradient.stops);
        }
        InnerPaint::RadialGradient(gradient) => {
            gradient_head(
                out,
                rule,
                opacity,
                &gradient.transform,
                gradient.spread_method,
            );
            out.u8(1);
            out.f32s(&[gradient.fx, gradient.fy, gradient.fr]);
            out.f32s(&[gradient.cx, gradient.cy, gradient.cr]);
            stops(out, &gradient.stops);
        }
        InnerPaint::SweepGradient(gradient) => {
            // The PDF's angles run against the direction of a canvas, so the
            // y axis of the gradient is flipped.
            let transform = gradient.transform * Affine::scale_non_uniform(1.0, -1.0);
            gradient_head(out, rule, opacity, &transform, gradient.spread_method);
            out.u8(2);
            out.f32s(&[gradient.cx, -gradient.cy]);
            out.f32s(&[gradient.start_angle, gradient.end_angle]);
            stops(out, &gradient.stops);
        }
        // No color glyph has these.
        InnerPaint::ConicGradient(_) | InnerPaint::Pattern(_) => return,
    }
    out.path(Some(&path.to_bez_path()));
}

fn gradient_head(out: &mut Sink, rule: u8, opacity: f32, transform: &Affine, spread: SpreadMethod) {
    out.u8(op::FILL_GRADIENT);
    out.u8(rule);
    out.f32(opacity);
    out.matrix(transform);
    out.u8(match spread {
        SpreadMethod::Pad => 0,
        SpreadMethod::Reflect => 1,
        SpreadMethod::Repeat => 2,
    });
}

fn stops(out: &mut Sink, stops: &[Stop]) {
    out.count(stops.len());
    for stop in stops {
        let color = channels(stop.color.as_rgb());
        out.f32(stop.offset.get());
        out.color(color, stop.opacity.get());
    }
}

fn channels(color: rgb::Color) -> [f32; 3] {
    [color.red(), color.green(), color.blue()].map(|channel| f32::from(channel) / 255.0)
}

/// The position of the mode in the list of the client's blend modes.
fn blend_code(blend: BlendMode) -> u8 {
    blend as u8
}
