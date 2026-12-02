//! Paint servers: `linearGradient` and `radialGradient` with their `href`
//! inheritance, resolved for the element they paint.

use std::collections::HashMap;
use std::sync::Arc;

use roxmltree::{Node, NodeId};

use super::number::{Length, Unit, parse_fraction, parse_length};
use super::transform::{Matrix, parse_transform};
use super::tree::{Tree, href, is_svg, local_id};
use super::{Rect, Viewport, cycle};
use crate::display::{Affine, Gradient, GradientKind, Paint, Spread, Stop};
use crate::error::Error;

/// A gradient's attributes after following its `href` chain.
#[derive(Debug)]
pub(super) struct Source {
    linear: bool,
    bounding_box_units: bool,
    transform: Matrix,
    spread: Spread,
    /// `x1 y1 x2 y2` or `cx cy r fx fy fr`; `None` where unset.
    lengths: [Option<Length>; 6],
    stops: Arc<[Stop]>,
}

const LINEAR: [&str; 4] = ["x1", "y1", "x2", "y2"];
const RADIAL: [&str; 6] = ["cx", "cy", "r", "fx", "fy", "fr"];

fn is_gradient(node: Node<'_, '_>) -> bool {
    is_svg(node) && matches!(node.tag_name().name(), "linearGradient" | "radialGradient")
}

/// Resolves the gradient `node`: its own attributes first, then those of
/// the gradients it references.
///
/// # Errors
///
/// An `href` cycle is `UNSUPPORTED_IMAGE`.
fn resolve(tree: &Tree<'_, '_>, node: Node<'_, '_>) -> Result<Source, Error> {
    let linear = node.tag_name().name() == "linearGradient";
    let names: &[&str] = if linear { &LINEAR } else { &RADIAL };
    let mut chain = vec![node];
    let mut seen: Vec<NodeId> = vec![node.id()];
    let mut current = node;
    while let Some(target) = href(current)
        .and_then(local_id)
        .and_then(|id| tree.element(id))
        .filter(|target| is_gradient(*target))
    {
        if seen.contains(&target.id()) {
            return Err(cycle(target.attribute("id").unwrap_or_default()));
        }
        seen.push(target.id());
        chain.push(target);
        current = target;
    }
    let attribute = |name: &str, same_kind: bool| {
        chain
            .iter()
            .filter(|gradient| !same_kind || (gradient.tag_name().name() == "linearGradient") == linear)
            .find_map(|gradient| gradient.attribute(name))
    };
    let mut lengths = [None; 6];
    for (slot, name) in lengths.iter_mut().zip(names) {
        *slot = attribute(name, true).and_then(parse_length);
    }
    let bounding_box_units = attribute("gradientUnits", false) != Some("userSpaceOnUse");
    let transform = attribute("gradientTransform", false)
        .and_then(parse_transform)
        .unwrap_or(Matrix::IDENTITY);
    let spread = match attribute("spreadMethod", false) {
        Some("reflect") => Spread::Reflect,
        Some("repeat") => Spread::Repeat,
        _ => Spread::Pad,
    };
    let stops = chain
        .iter()
        .map(|gradient| stops(tree, *gradient))
        .find(|stops| !stops.is_empty())
        .unwrap_or_default();
    Ok(Source {
        linear,
        bounding_box_units,
        transform,
        spread,
        lengths,
        stops: Arc::from(stops),
    })
}

fn stops(tree: &Tree<'_, '_>, gradient: Node<'_, '_>) -> Vec<Stop> {
    let mut stops: Vec<Stop> = Vec::new();
    for stop in gradient
        .children()
        .filter(|child| is_svg(*child) && child.tag_name().name() == "stop")
    {
        let mut offset = stop
            .attribute("offset")
            .and_then(parse_fraction)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0) as f32;
        // Offsets never decrease.
        if let Some(last) = stops.last() {
            offset = offset.max(last.offset);
        }
        let style = tree.defined_style(stop);
        let (color, alpha) = style.resolve_color(style.stop_color);
        stops.push(Stop {
            offset,
            color,
            opacity: (alpha * style.stop_opacity as f32).clamp(0.0, 1.0),
        });
    }
    stops
}

impl Source {
    /// Stops for the element budget.
    pub(super) fn stop_count(&self) -> usize {
        self.stops.len()
    }

    /// The paint for an element with the bounding box `bbox` in a viewport;
    /// `None` paints nothing.
    pub(super) fn paint(&self, bbox: Option<Rect>, viewport: Viewport) -> Option<(Paint, f32)> {
        let (first, last) = (self.stops.first()?, self.stops.last()?);
        if self.stops.len() == 1 {
            return Some((Paint::Color(first.color), first.opacity));
        }
        let units = if self.bounding_box_units {
            let bbox = bbox.filter(|bbox| bbox.width > 0.0 && bbox.height > 0.0)?;
            Matrix::from_box(bbox.x, bbox.y, bbox.width, bbox.height)
        } else {
            Matrix::IDENTITY
        };
        let transform = units.then(self.transform);
        if !transform.is_invertible() {
            return Some((Paint::Color(last.color), last.opacity));
        }
        let length = |index: usize, default: Length, axis: Axis| {
            let length = self.lengths.get(index).copied().flatten().unwrap_or(default);
            self.resolve(length, axis, viewport)
        };
        let kind = if self.linear {
            GradientKind::Linear {
                x1: length(0, Length::percent(0.0), Axis::X),
                y1: length(1, Length::percent(0.0), Axis::Y),
                x2: length(2, Length::percent(100.0), Axis::X),
                y2: length(3, Length::percent(0.0), Axis::Y),
            }
        } else {
            let cx = length(0, Length::percent(50.0), Axis::X);
            let cy = length(1, Length::percent(50.0), Axis::Y);
            let r = length(2, Length::percent(50.0), Axis::Diagonal);
            if r <= 0.0 {
                return Some((Paint::Color(last.color), last.opacity));
            }
            let fx = self.lengths.get(3).copied().flatten().map_or(cx, |fx| self.resolve(fx, Axis::X, viewport));
            let fy = self.lengths.get(4).copied().flatten().map_or(cy, |fy| self.resolve(fy, Axis::Y, viewport));
            let fr = length(5, Length::percent(0.0), Axis::Diagonal).clamp(0.0, r);
            GradientKind::Radial {
                cx,
                cy,
                r,
                fx,
                fy,
                fr,
            }
        };
        let affine: Affine = transform.to_affine()?;
        Some((
            Paint::Gradient(Arc::new(Gradient {
                kind,
                transform: affine,
                spread: self.spread,
                stops: Arc::clone(&self.stops),
            })),
            1.0,
        ))
    }

    /// A gradient length: a fraction of the bounding box in
    /// `objectBoundingBox` units, else user units.
    fn resolve(&self, length: Length, axis: Axis, viewport: Viewport) -> f32 {
        let value = if self.bounding_box_units {
            match length.unit {
                Unit::Percent => length.value / 100.0,
                _ => length.value,
            }
        } else {
            match length.unit {
                Unit::Percent => {
                    let base = match axis {
                        Axis::X => viewport.width,
                        Axis::Y => viewport.height,
                        Axis::Diagonal => viewport.diagonal(),
                    };
                    length.value / 100.0 * base
                }
                // Font-relative units in gradients are rare; one em is the
                // default font size.
                Unit::Em => length.value * super::style::DEFAULT_FONT_SIZE,
                Unit::Ex => length.value * super::style::DEFAULT_FONT_SIZE / 2.0,
                unit => length.value * super::number::absolute_factor(unit).unwrap_or(1.0),
            }
        };
        value as f32
    }
}

#[derive(Debug, Clone, Copy)]
enum Axis {
    X,
    Y,
    Diagonal,
}

/// Resolved gradients by element, shared by every element they paint.
#[derive(Default)]
pub(super) struct Gradients {
    sources: HashMap<NodeId, Arc<Source>>,
}

impl Gradients {
    /// The gradient source of `node`, resolved once.
    ///
    /// # Errors
    ///
    /// An `href` cycle is `UNSUPPORTED_IMAGE`.
    pub(super) fn get(&mut self, tree: &Tree<'_, '_>, node: Node<'_, '_>) -> Result<Arc<Source>, Error> {
        if let Some(source) = self.sources.get(&node.id()) {
            return Ok(Arc::clone(source));
        }
        let source = Arc::new(resolve(tree, node)?);
        self.sources.insert(node.id(), Arc::clone(&source));
        Ok(source)
    }
}

/// Whether `node` is a gradient element.
pub(super) fn is_gradient_element(node: Node<'_, '_>) -> bool {
    is_gradient(node)
}

/// Whether `node` is a `<pattern>`.
pub(super) fn is_pattern(node: Node<'_, '_>) -> bool {
    is_svg(node) && node.tag_name().name() == "pattern"
}
