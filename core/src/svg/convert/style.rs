//! The style of an element: lengths, transforms and warnings.

use super::{Converter, Kind};
use crate::display::VectorOp;
use crate::svg::number::{Length, Unit, absolute_factor, parse_length};
use crate::svg::style::{PaintSpec, Style};
use crate::svg::transform::Matrix;
use crate::svg::tree::local_id;
use crate::svg::{ANIMATION_WARNING, Axis, EXTERNAL_REFERENCE_WARNING, Viewport};
use crate::xml::Node;

impl<'t, 'a, 'input> Converter<'t, 'a, 'input> {
    pub(super) fn warn_style(&mut self, style: &Style, kind: Kind) {
        if style.filter {
            self.warn("filter effects are not supported; the elements are drawn without them");
        }
        if style.mask {
            self.warn("masks are not supported; the elements are drawn unmasked");
        }
        self.warn_unsupported_style(style);
        if matches!(kind, Kind::Shape | Kind::Text)
            && (matches!(style.fill, PaintSpec::Context)
                || matches!(style.stroke, PaintSpec::Context))
        {
            self.warn("context-fill and context-stroke are not supported; they paint nothing");
        }
    }

    pub(in crate::svg) fn warn_text_span(&mut self, style: &Style) {
        self.warn_style(style, Kind::Text);
        if let Some(target) = style.clip_path.as_deref() {
            if local_id(target).is_none() {
                self.warn(EXTERNAL_REFERENCE_WARNING);
            } else {
                self.warn("clip paths on individual text spans are not supported");
            }
        }
    }

    fn warn_unsupported_style(&mut self, style: &Style) {
        for feature in &style.unsupported {
            match *feature {
                "external references" => self.warn(EXTERNAL_REFERENCE_WARNING),
                "animation" => self.warn(ANIMATION_WARNING),
                other => self.warn(&format!("{other} is not supported and ignored")),
            }
        }
    }

    /// The element's `transform` about its `transform-origin`, with
    /// lengths in the viewport it is in (`transform-box: view-box`).
    pub(in crate::svg) fn transform(&self, style: &Style, viewport: Viewport) -> Matrix {
        if style.transform.is_none() {
            return Matrix::IDENTITY;
        }
        let point = |x, y| {
            (
                self.resolve(x, Axis::X, style, viewport),
                self.resolve(y, Axis::Y, style, viewport),
            )
        };
        let transform = style.transform.resolve(point);
        let (x, y) = point(style.transform_origin.0, style.transform_origin.1);
        if x == 0.0 && y == 0.0 {
            return transform;
        }
        Matrix::translate(x, y)
            .then(transform)
            .then(Matrix::translate(-x, -y))
    }

    /// A length attribute in user units (`0` when missing or invalid).
    pub(in crate::svg) fn length(
        &self,
        node: Node<'_, '_>,
        name: &str,
        axis: Axis,
        style: &Style,
        viewport: Viewport,
    ) -> f64 {
        self.length_or(node, name, Length::ZERO, axis, style, viewport)
    }

    pub(in crate::svg) fn length_or(
        &self,
        node: Node<'_, '_>,
        name: &str,
        default: Length,
        axis: Axis,
        style: &Style,
        viewport: Viewport,
    ) -> f64 {
        let length = node
            .attribute(name)
            .and_then(parse_length)
            .unwrap_or(default);
        self.resolve(length, axis, style, viewport)
    }

    pub(in crate::svg) fn resolve(
        &self,
        length: Length,
        axis: Axis,
        style: &Style,
        viewport: Viewport,
    ) -> f64 {
        match length.unit {
            Unit::Em => length.value * style.font_size,
            Unit::Ex => length.value * style.font_size / 2.0,
            Unit::Percent => length.value / 100.0 * viewport.extent(axis),
            unit => length.value * absolute_factor(unit).unwrap_or(1.0),
        }
    }
}

/// Pushes `transform` unless it is the identity; the number of pushes.
pub(in crate::svg) fn push_transform(ops: &mut Vec<VectorOp>, transform: Matrix) -> u32 {
    if transform.is_identity() {
        return 0;
    }
    match transform.to_affine() {
        Some(affine) => {
            ops.push(VectorOp::PushTransform(affine));
            1
        }
        None => 0,
    }
}
