//! Fills and strokes.

use super::Converter;
use crate::display::{Paint, VectorFill, VectorStroke};
use crate::error::Error;
use crate::svg::paint::{is_gradient, is_pattern};
use crate::svg::style::{PaintSpec, Style};
use crate::svg::tree::local_id;
use crate::svg::{Axis, EXTERNAL_REFERENCE_WARNING, Rect, STOPS_PER_ELEMENT, Viewport};

impl<'t, 'a, 'input> Converter<'t, 'a, 'input> {
    /// A paint for an element with the bounding box `bbox`: the paint and
    /// the alpha of its color. Shapes and text use the same paint resolver.
    #[inline(never)]
    fn paint(
        &mut self,
        spec: &PaintSpec,
        style: &Style,
        bbox: &dyn Fn() -> Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<(Paint, f32)>, Error> {
        match spec {
            PaintSpec::None | PaintSpec::Context => Ok(None),
            PaintSpec::Color(color) => {
                let (rgb, alpha) = style.resolve_color(*color);
                Ok(Some((Paint::Color(rgb), alpha)))
            }
            PaintSpec::Url(target, fallback) => {
                let fallback = || {
                    fallback.map(|color| {
                        let (rgb, alpha) = style.resolve_color(color);
                        (Paint::Color(rgb), alpha)
                    })
                };
                let Some(id) = local_id(target) else {
                    self.warn(EXTERNAL_REFERENCE_WARNING);
                    return Ok(fallback());
                };
                let Some(target) = self.tree.element(id) else {
                    return Ok(fallback());
                };
                if is_pattern(target) {
                    self.warn("patterns are not supported; their elements are painted with the fallback color or not at all");
                    return Ok(fallback());
                }
                if !is_gradient(target) {
                    return Ok(fallback());
                }
                let source = self.gradients.get(self.tree, target)?;
                let stops = source.stop_count() as u64;
                self.charge(stops.div_ceil(STOPS_PER_ELEMENT))?;
                Ok(source.paint(bbox, viewport))
            }
        }
    }

    pub(in crate::svg) fn fill(
        &mut self,
        style: &Style,
        bbox: &dyn Fn() -> Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<VectorFill>, Error> {
        let Some((paint, alpha)) = self.paint(&style.fill, style, bbox, viewport)? else {
            return Ok(None);
        };
        let opacity = alpha * style.fill_opacity as f32;
        Ok((opacity > 0.0).then_some(VectorFill {
            paint,
            opacity,
            rule: style.fill_rule,
        }))
    }

    pub(in crate::svg) fn stroke(
        &mut self,
        style: &Style,
        bbox: &dyn Fn() -> Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<VectorStroke>, Error> {
        let width = self.resolve(style.stroke_width, Axis::Diagonal, style, viewport) as f32;
        if !(width > 0.0 && width.is_finite()) {
            return Ok(None);
        }
        let Some((paint, alpha)) = self.paint(&style.stroke, style, bbox, viewport)? else {
            return Ok(None);
        };
        let opacity = alpha * style.stroke_opacity as f32;
        if opacity <= 0.0 {
            return Ok(None);
        }
        let dash = style.dash_array.as_ref().and_then(|lengths| {
            let mut array: Vec<f32> = lengths
                .iter()
                .map(|length| self.resolve(*length, Axis::Diagonal, style, viewport) as f32)
                .collect();
            if array.len() % 2 == 1 {
                array.extend_from_within(..);
            }
            let total: f32 = array.iter().sum();
            let valid = total > 0.0 && total.is_finite() && array.iter().all(|value| *value >= 0.0);
            let offset = self.resolve(style.dash_offset, Axis::Diagonal, style, viewport) as f32;
            (valid && offset.is_finite()).then(|| {
                let phase = offset.rem_euclid(total);
                (array, if phase < total { phase } else { 0.0 })
            })
        });
        if let Some((array, _)) = &dash {
            self.charge_segments(array.len())?;
        }
        Ok(Some(VectorStroke {
            paint,
            opacity,
            width,
            cap: style.line_cap,
            join: style.line_join,
            miter_limit: style.miter_limit.min(f64::from(f32::MAX)) as f32,
            dash,
        }))
    }
}
