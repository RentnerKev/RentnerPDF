//! Elements that are drawn: shapes, images and texts.

use std::sync::Arc;

use super::style::push_transform;
use super::{Converter, Kind};
use crate::display::{FillRule, PathItem, Segment, VectorClip, VectorImage, VectorOp, VectorPath};
use crate::error::Error;
use crate::svg::image::{self, Skipped};
use crate::svg::number::parse_length;
use crate::svg::path::{self, PathBuilder, TooManySegments};
use crate::svg::style::Style;
use crate::svg::transform::{Matrix, ViewBox, parse_aspect_ratio, view_box_transform};
use crate::svg::tree::href;
use crate::svg::{
    Axis, EXTERNAL_REFERENCE_WARNING, Rect, Viewport, too_complex, too_many_segments,
};
use crate::xml::Node;

impl<'t, 'a, 'input> Converter<'t, 'a, 'input> {
    /// A shape, text or image with its groups.
    pub(super) fn leaf(
        &mut self,
        node: Node<'a, 'input>,
        kind: Kind,
        style: &Style,
        transform: Matrix,
        viewport: Viewport,
        ops: &mut Vec<VectorOp>,
    ) -> Result<(), Error> {
        let mut opacity = style.opacity;
        let (content, bbox) = match kind {
            Kind::Shape => {
                let Some(path) = self.shape(node, style, viewport)? else {
                    return Ok(());
                };
                if style.markers
                    && matches!(
                        node.tag_name().name(),
                        "path" | "line" | "polyline" | "polygon"
                    )
                {
                    self.warn("markers are not supported; paths are drawn without them");
                }
                if !style.visible {
                    return Ok(());
                }
                let bounds = std::cell::OnceCell::new();
                let bbox = || *bounds.get_or_init(|| path::bounds(&path));
                let mut fill = self.fill(style, &bbox, viewport)?;
                let mut stroke = self.stroke(style, &bbox, viewport)?;
                // One paint: the opacity applies to it directly.
                match (&mut fill, &mut stroke) {
                    (Some(fill), None) => {
                        fill.opacity *= opacity as f32;
                        opacity = 1.0;
                    }
                    (None, Some(stroke)) => {
                        stroke.opacity *= opacity as f32;
                        opacity = 1.0;
                    }
                    (None, None) => return Ok(()),
                    (Some(_), Some(_)) => {}
                }
                // A clip may reference another clip with object-bounding-box units.
                let bbox = style.clip_path.as_ref().and_then(|_| bbox());
                let item = PathItem { path, fill, stroke };
                (vec![VectorOp::Path(item)], bbox)
            }
            Kind::Text => match self.text(node, style, viewport)? {
                Some((items, bbox)) => (items, Some(bbox)),
                None => return Ok(()),
            },
            // Hidden images are not decoded to draw; they only add to the
            // bounds of a clipped container.
            _ if !style.visible => return Ok(()),
            _ => match self.image(node, style, viewport)? {
                Some((items, bbox)) => (items, Some(bbox)),
                None => return Ok(()),
            },
        };
        let start = ops.len();
        let mut pops = push_transform(ops, transform);
        if let Some(id) = style.clip_path.as_deref() {
            let Some(clip_pops) = self.push_clips(ops, start, id, bbox, viewport)? else {
                return Ok(());
            };
            pops += clip_pops;
        }
        if opacity < 1.0 {
            ops.push(VectorOp::PushOpacity(opacity as f32));
            pops += 1;
        }
        ops.extend(content);
        ops.extend((0..pops).map(|_| VectorOp::Pop));
        Ok(())
    }

    /// The geometry of a shape; `None` when it draws nothing.
    pub(super) fn shape(
        &mut self,
        node: Node<'a, 'input>,
        style: &Style,
        viewport: Viewport,
    ) -> Result<Option<Arc<VectorPath>>, Error> {
        let tag = node.tag_name().name();
        let cached = matches!(tag, "path" | "polyline" | "polygon");
        if cached && let Some(path) = self.paths.get(&node.id()) {
            let path = path.clone();
            if let Some(path) = &path {
                self.charge_segments(path.segments.len())?;
            }
            return Ok(path);
        }
        let segment_budget = self.segment_budget();
        let mut builder = PathBuilder::new(segment_budget);
        let length = |name: &str, axis: Axis| self.length(node, name, axis, style, viewport);
        let built = match tag {
            "path" => path::parse_path_data(node.attribute("d").unwrap_or_default(), &mut builder),
            "polyline" | "polygon" => path::parse_points(
                node.attribute("points").unwrap_or_default(),
                tag == "polygon",
                &mut builder,
            ),
            "line" => {
                let (x1, y1) = (length("x1", Axis::X), length("y1", Axis::Y));
                let (x2, y2) = (length("x2", Axis::X), length("y2", Axis::Y));
                builder
                    .move_to(x1, y1)
                    .and_then(|()| builder.line_to(x2, y2))
            }
            "rect" => {
                let (width, height) = (length("width", Axis::X), length("height", Axis::Y));
                if width <= 0.0 || height <= 0.0 {
                    return Ok(None);
                }
                let radius = |name: &str, axis: Axis| {
                    node.attribute(name)
                        .and_then(parse_length)
                        .map(|length| self.resolve(length, axis, style, viewport))
                        .filter(|radius| *radius >= 0.0)
                };
                let (rx, ry) = match (radius("rx", Axis::X), radius("ry", Axis::Y)) {
                    (Some(rx), Some(ry)) => (rx, ry),
                    (Some(rx), None) => (rx, rx),
                    (None, Some(ry)) => (ry, ry),
                    (None, None) => (0.0, 0.0),
                };
                path::rect(
                    &mut builder,
                    (length("x", Axis::X), length("y", Axis::Y), width, height),
                    (rx.min(width / 2.0), ry.min(height / 2.0)),
                )
            }
            "circle" => {
                let r = length("r", Axis::Diagonal);
                if r <= 0.0 {
                    return Ok(None);
                }
                path::ellipse(
                    &mut builder,
                    (length("cx", Axis::X), length("cy", Axis::Y)),
                    (r, r),
                )
            }
            _ => {
                let radius = |name: &str, axis: Axis| {
                    node.attribute(name)
                        .and_then(parse_length)
                        .map(|length| self.resolve(length, axis, style, viewport))
                };
                let (rx, ry) = match (radius("rx", Axis::X), radius("ry", Axis::Y)) {
                    (Some(rx), Some(ry)) => (rx, ry),
                    (Some(rx), None) => (rx, rx),
                    (None, Some(ry)) => (ry, ry),
                    (None, None) => return Ok(None),
                };
                if rx <= 0.0 || ry <= 0.0 {
                    return Ok(None);
                }
                path::ellipse(
                    &mut builder,
                    (length("cx", Axis::X), length("cy", Axis::Y)),
                    (rx, ry),
                )
            }
        };
        built.map_err(|TooManySegments| {
            if segment_budget == self.segments_left {
                too_many_segments()
            } else {
                too_complex(self.limits)
            }
        })?;
        self.charge_segments(builder.segment_count())?;
        let path = builder.finish().map(Arc::new);
        if cached {
            self.paths.insert(node.id(), path.clone());
        }
        Ok(path)
    }

    /// An `<image>`: its operations and its rectangle, whatever its
    /// `visibility`, as the bounds of a container include hidden images.
    pub(super) fn image(
        &mut self,
        node: Node<'a, 'input>,
        style: &Style,
        viewport: Viewport,
    ) -> Result<Option<(Vec<VectorOp>, Rect)>, Error> {
        let image = match self.images.get(&node.id()) {
            Some(image) => image.clone(),
            None => {
                let image = match href(node)
                    .map(|href| image::read(href, self.limits, &mut self.remaining_pixels))
                {
                    None => None,
                    Some(result) => match result? {
                        Ok(image) => Some(image),
                        Err(Skipped::External) => {
                            self.warn(EXTERNAL_REFERENCE_WARNING);
                            None
                        }
                        Err(Skipped::NestedSvg) => {
                            self.warn("SVG documents in <image> are not drawn");
                            None
                        }
                        Err(Skipped::Unreadable) => {
                            self.warn("an <image> cannot be read; only data URLs of PNG, JPEG, GIF and WebP images are drawn");
                            None
                        }
                    },
                };
                self.images.insert(node.id(), image.clone());
                image
            }
        };
        let Some(image) = image else {
            return Ok(None);
        };
        let (natural_width, natural_height) = (f64::from(image.width), f64::from(image.height));
        let x = self.length(node, "x", Axis::X, style, viewport);
        let y = self.length(node, "y", Axis::Y, style, viewport);
        let size = |name: &str, axis: Axis, natural: f64| {
            node.attribute(name)
                .filter(|value| value.trim() != "auto")
                .and_then(parse_length)
                .map_or(natural, |length| {
                    self.resolve(length, axis, style, viewport)
                })
        };
        let mut width = size("width", Axis::X, natural_width);
        let mut height = size("height", Axis::Y, natural_height);
        // One `auto` size follows the other by the image's aspect ratio.
        let has = |name: &str| {
            node.attribute(name)
                .is_some_and(|value| value.trim() != "auto")
        };
        match (has("width"), has("height")) {
            (true, false) => height = width * natural_height / natural_width,
            (false, true) => width = height * natural_width / natural_height,
            _ => {}
        }
        if !(width > 0.0 && height > 0.0) {
            return Ok(None);
        }
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        let aspect = parse_aspect_ratio(node.attribute("preserveAspectRatio"));
        let view_box = ViewBox {
            x: 0.0,
            y: 0.0,
            width: natural_width,
            height: natural_height,
        };
        let mapping =
            Matrix::translate(x, y).then(view_box_transform(view_box, aspect, width, height));
        let Some(affine) = mapping.to_affine() else {
            return Ok(None);
        };
        let mut ops = Vec::new();
        if aspect.slice {
            ops.push(VectorOp::PushClip(VectorClip::Path(
                rect_path(rect),
                FillRule::NonZero,
            )));
        }
        ops.push(VectorOp::PushTransform(affine));
        ops.push(VectorOp::Image(VectorImage {
            image,
            x: 0.0,
            y: 0.0,
            width: natural_width as f32,
            height: natural_height as f32,
        }));
        ops.push(VectorOp::Pop);
        if aspect.slice {
            ops.push(VectorOp::Pop);
        }
        Ok(Some((ops, rect)))
    }
}

pub(super) fn rect_path(rect: Rect) -> VectorPath {
    let (x, y) = (rect.x as f32, rect.y as f32);
    let (right, bottom) = ((rect.x + rect.width) as f32, (rect.y + rect.height) as f32);
    VectorPath {
        segments: vec![
            Segment::MoveTo(x, y),
            Segment::LineTo(right, y),
            Segment::LineTo(right, bottom),
            Segment::LineTo(x, bottom),
            Segment::Close,
        ],
    }
}
