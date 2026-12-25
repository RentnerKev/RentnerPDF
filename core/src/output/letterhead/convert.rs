//! Paths, strokes, gradients and blend modes in the types of the PDF writer.

use crate::geometry::{self, Affine, BezPath, PathEl};
use crate::interpreter::color::Color;
use crate::interpreter::gradient::{SvgGradient, SvgGradientKind};
use crate::interpreter::{BlendMode, FillRule, StrokeProps};
use crate::output::geom;
use crate::output::geom::PathBuilder;
use crate::output::vector::{color, normalized};
use crate::pdf::{
    BlendMode as PdfBlendMode, FillRule as PdfFillRule, LineCap, LineJoin, LinearGradient,
    NormalizedF32, Paint as PdfPaint, RadialGradient, SpreadMethod, Stop, StrokeDash, rgb,
};

/// `Some` for a transform that does not collapse the plane.
pub(super) fn invertible(transform: Affine) -> Option<Affine> {
    let determinant = transform.determinant();
    (determinant.is_finite() && determinant.abs() > 1e-12).then_some(transform)
}

/// The outline of a stroke in device space, for shadings drawn as
/// textures.
pub(super) fn stroke_outline(path: &BezPath, props: &StrokeProps, transform: Affine) -> BezPath {
    let scale = transform.determinant().abs().sqrt().max(1e-6);
    // A width of zero is the thinnest line a device can draw.
    let width = f64::from(props.line_width).max(0.25 / scale);
    let mut style = geometry::Stroke::new(width)
        .with_cap(props.line_cap)
        .with_join(props.line_join)
        .with_miter_limit(f64::from(props.miter_limit));
    if let Some(dash) = dash(props) {
        style = style.with_dashes(
            f64::from(dash.offset),
            dash.array.iter().map(|&length| f64::from(length)),
        );
    }
    transform * geometry::stroke(path.iter(), &style, 0.05 / scale)
}

pub(super) fn pdf_path(path: &BezPath) -> Option<BezPath> {
    let point = |point: geometry::Point| (point.x as f32, point.y as f32);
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

pub(super) fn pdf_transform(transform: Affine) -> Affine {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    geom::transform(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32)
}

/// 8-bit sRGB and the opacity of a color.
pub(super) fn solid(color: &Color) -> (rgb::Color, NormalizedF32) {
    let [red, green, blue, alpha] = color.to_rgba().to_rgba8();
    (
        rgb::Color::new(red, green, blue),
        normalized(f32::from(alpha) / 255.0),
    )
}

/// A gradient with `transform` from its own space into the element's.
pub(super) fn pdf_gradient(gradient: &SvgGradient, transform: Affine) -> Option<PdfPaint> {
    let stops: Vec<Stop> = gradient
        .stops
        .iter()
        .map(|stop| {
            let [red, green, blue, alpha] = stop.color;
            Stop {
                offset: normalized(stop.offset),
                color: color([red, green, blue]).into(),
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

pub(super) fn pdf_fill_rule(rule: FillRule) -> PdfFillRule {
    match rule {
        FillRule::NonZero => PdfFillRule::NonZero,
        FillRule::EvenOdd => PdfFillRule::EvenOdd,
    }
}

pub(super) fn line_cap(cap: geometry::Cap) -> LineCap {
    match cap {
        geometry::Cap::Butt => LineCap::Butt,
        geometry::Cap::Round => LineCap::Round,
        geometry::Cap::Square => LineCap::Square,
    }
}

pub(super) fn line_join(join: geometry::Join) -> LineJoin {
    match join {
        geometry::Join::Miter => LineJoin::Miter,
        geometry::Join::Round => LineJoin::Round,
        geometry::Join::Bevel => LineJoin::Bevel,
    }
}

/// The dash of a stroke; `None` for a solid line or a dash array PDF
/// does not allow (negative lengths, all zero).
pub(super) fn dash(props: &StrokeProps) -> Option<StrokeDash> {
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

pub(super) fn pdf_blend_mode(mode: BlendMode) -> PdfBlendMode {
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
