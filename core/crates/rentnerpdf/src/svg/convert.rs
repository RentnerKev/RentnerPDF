//! The converter: walks the element instances of an SVG with an explicit
//! stack and emits the drawing's operations.
//!
//! Containers emit their group operations, then their children are visited
//! and an end task pops the groups again; leaves (shapes, text, images) are
//! converted at once. Every instance is charged to the element budget, and
//! the containers on the current path are marked active, so a `<use>` of an
//! active element is a reference cycle.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use roxmltree::{Node, NodeId};

use super::image::{self, Skipped};
use super::number::{Length, Unit, absolute_factor, parse_length};
use super::paint::{Gradients, is_gradient_element, is_pattern};
use super::path::{self, PathBuilder, TooManySegments};
use super::style::{PaintSpec, Style};
use super::transform::{
    AspectRatio, Matrix, ViewBox, parse_aspect_ratio, parse_transform, parse_view_box,
    view_box_transform,
};
use super::tree::{Tree, href, is_svg, local_id};
use super::{
    MAX_CLIP_DEPTH, MAX_DEPTH, Rect, SEGMENTS_PER_ELEMENT, STOPS_PER_ELEMENT, Viewport, cycle,
    too_complex, too_deep,
};
use crate::assets::RasterImage;
use crate::display::{
    Drawing, FillRule, Paint, PathItem, Segment, VectorFill, VectorImage, VectorOp,
    VectorClip, VectorPath, VectorStroke,
};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::text::{TextContext, Typesetter};

/// What an element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Group,
    Switch,
    /// A nested `<svg>`, or a `<symbol>` a `<use>` instantiates.
    Viewport,
    Use,
    Shape,
    Text,
    Image,
}

/// How an element is instantiated.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Instance {
    /// The root `<svg>`, whose viewport the drawing itself is.
    Root,
    Child,
    /// The target of a `<use>`, with the `<use>`'s size where it has one.
    UseTarget {
        width: Option<f64>,
        height: Option<f64>,
    },
}

struct Visit<'a, 'input> {
    node: Node<'a, 'input>,
    parent: Rc<Style>,
    viewport: Viewport,
    depth: u32,
    instance: Instance,
}

enum Task<'a, 'input> {
    Visit(Visit<'a, 'input>),
    /// Ends a container: pops its groups and deactivates it.
    End { pops: u32, active: NodeId },
}

/// The result of applying a `clip-path`.
pub(super) enum Clipping {
    /// No valid clip path: drawn unclipped.
    None,
    /// The clip path hides everything.
    Hidden,
    /// Clip regions to push, intersected in order.
    Clips(Vec<VectorClip>),
}

pub(super) struct Converter<'t, 'a, 'input> {
    pub(super) tree: &'t Tree<'a, 'input>,
    pub(super) typesetter: Typesetter<'t>,
    pub(super) limits: &'t Limits,
    /// Element instances still allowed.
    budget: u64,
    initial: u64,
    /// UTF-8 bytes of text still allowed.
    pub(super) text_bytes: usize,
    warnings: Vec<String>,
    /// Containers on the current instance path, by node index.
    active: Vec<bool>,
    /// Geometry of `path`, `polyline` and `polygon`, which has no units.
    paths: HashMap<NodeId, Option<Arc<VectorPath>>>,
    gradients: Gradients,
    images: HashMap<NodeId, Option<Arc<RasterImage>>>,
    /// Clip paths being converted, innermost last.
    clips: Vec<NodeId>,
}

impl<'t, 'a, 'input> Converter<'t, 'a, 'input> {
    pub(super) fn new(tree: &'t Tree<'a, 'input>, text: TextContext<'t>, budget: u64) -> Self {
        Self {
            tree,
            typesetter: Typesetter::new(text),
            limits: text.limits,
            budget,
            initial: budget,
            text_bytes: text.limits.max_text_bytes,
            warnings: Vec::new(),
            active: vec![false; tree.document.descendants().count()],
            paths: HashMap::new(),
            gradients: Gradients::default(),
            images: HashMap::new(),
            clips: Vec::new(),
        }
    }

    /// Records an `UNSUPPORTED_SVG_FEATURE` message once.
    pub(super) fn warn(&mut self, message: &str) {
        if !self.warnings.iter().any(|known| known == message) {
            self.warnings.push(message.to_owned());
        }
    }

    /// The warnings and the instances, segments and stops converted.
    pub(super) fn finish(self) -> (Vec<String>, u64) {
        (self.warnings, self.initial.saturating_sub(self.budget))
    }

    /// Charges `count` elements to the budget.
    pub(super) fn charge(&mut self, count: u64) -> Result<(), Error> {
        if count > self.budget {
            return Err(too_complex(self.limits));
        }
        self.budget -= count;
        Ok(())
    }

    /// Path segments the budget still allows.
    fn segment_budget(&self) -> usize {
        usize::try_from(self.budget.saturating_mul(SEGMENTS_PER_ELEMENT)).unwrap_or(usize::MAX)
    }

    fn charge_segments(&mut self, path: &VectorPath) -> Result<(), Error> {
        let segments = path.segments.len() as u64;
        self.charge(segments.div_ceil(SEGMENTS_PER_ELEMENT))
    }

    fn set_active(&mut self, node: NodeId, active: bool) {
        if let Some(slot) = self.active.get_mut(node.get_usize()) {
            *slot = active;
        }
    }

    fn is_active(&self, node: NodeId) -> bool {
        self.active.get(node.get_usize()).copied().unwrap_or(false)
    }

    /// The drawing of the root `<svg>` at its natural size.
    pub(super) fn root(
        &mut self,
        root: Node<'a, 'input>,
        width: f64,
        height: f64,
        view_box: Option<ViewBox>,
        aspect: AspectRatio,
    ) -> Result<Drawing, Error> {
        let mut ops = Vec::new();
        let mut pops = 0;
        let viewport = match view_box {
            Some(view_box) => {
                pops += push_transform(&mut ops, view_box_transform(view_box, aspect, width, height));
                Viewport {
                    width: view_box.width,
                    height: view_box.height,
                }
            }
            None => Viewport { width, height },
        };
        let mut tasks = vec![Task::Visit(Visit {
            node: root,
            parent: Rc::new(Style::default()),
            viewport,
            depth: 1,
            instance: Instance::Root,
        })];
        while let Some(task) = tasks.pop() {
            match task {
                Task::Visit(visit) => self.visit(visit, &mut ops, &mut tasks)?,
                Task::End { pops, active } => {
                    ops.extend((0..pops).map(|_| VectorOp::Pop));
                    self.set_active(active, false);
                }
            }
            self.typesetter.check_cancel()?;
        }
        ops.extend((0..pops).map(|_| VectorOp::Pop));
        Ok(Drawing { ops })
    }

    fn kind(&mut self, node: Node<'_, '_>, instance: Instance) -> Option<Kind> {
        let kind = match node.tag_name().name() {
            "svg" => Kind::Viewport,
            "symbol" if matches!(instance, Instance::UseTarget { .. }) => Kind::Viewport,
            "g" | "a" => Kind::Group,
            "switch" => Kind::Switch,
            "use" => Kind::Use,
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => Kind::Shape,
            "text" => Kind::Text,
            "image" => Kind::Image,
            "foreignObject" => {
                self.warn("<foreignObject> is not supported; its content is not drawn");
                return None;
            }
            "animate" | "animateTransform" | "animateMotion" | "animateColor" | "set" => {
                self.warn("animation is not supported; the document is drawn without it");
                return None;
            }
            // Definitions, metadata and unknown elements draw nothing.
            _ => return None,
        };
        Some(kind)
    }

    fn visit(
        &mut self,
        visit: Visit<'a, 'input>,
        ops: &mut Vec<VectorOp>,
        tasks: &mut Vec<Task<'a, 'input>>,
    ) -> Result<(), Error> {
        let Visit {
            node,
            parent,
            viewport,
            depth,
            instance,
        } = visit;
        if !is_svg(node) {
            return Ok(());
        }
        let Some(kind) = self.kind(node, instance) else {
            return Ok(());
        };
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        self.charge(1)?;
        let style = Rc::new(self.tree.style(node, &parent));
        if !style.displayed || style.opacity <= 0.0 {
            return Ok(());
        }
        self.warn_style(&style, kind);
        let mut transform = node
            .attribute("transform")
            .and_then(parse_transform)
            .unwrap_or(Matrix::IDENTITY);
        // A nested viewport: its clip and its viewBox mapping.
        let mut viewport_clip = None;
        let mut content = Matrix::IDENTITY;
        let mut inner = viewport;
        match (kind, instance) {
            (Kind::Use, _) => {
                let x = self.length(node, "x", Axis::X, &style, viewport);
                let y = self.length(node, "y", Axis::Y, &style, viewport);
                transform = transform.then(Matrix::translate(x, y));
            }
            (Kind::Viewport, Instance::Root) => {}
            (Kind::Viewport, _) => {
                let (use_width, use_height) = match instance {
                    Instance::UseTarget { width, height } => (width, height),
                    Instance::Root | Instance::Child => (None, None),
                };
                let x = self.length(node, "x", Axis::X, &style, viewport);
                let y = self.length(node, "y", Axis::Y, &style, viewport);
                let width = use_width.unwrap_or_else(|| {
                    self.length_or(node, "width", Length::percent(100.0), Axis::X, &style, viewport)
                });
                let height = use_height.unwrap_or_else(|| {
                    self.length_or(node, "height", Length::percent(100.0), Axis::Y, &style, viewport)
                });
                if width <= 0.0 || height <= 0.0 {
                    return Ok(());
                }
                // `<symbol>` has no position of its own before SVG 2.
                if node.tag_name().name() == "svg" {
                    transform = transform.then(Matrix::translate(x, y));
                }
                if !style.overflow_visible {
                    viewport_clip = Some(Rect {
                        x: 0.0,
                        y: 0.0,
                        width,
                        height,
                    });
                }
                match parse_view_box(node.attribute("viewBox")) {
                    Some(view_box) => {
                        let aspect = parse_aspect_ratio(node.attribute("preserveAspectRatio"));
                        content = view_box_transform(view_box, aspect, width, height);
                        inner = Viewport {
                            width: view_box.width,
                            height: view_box.height,
                        };
                    }
                    None => inner = Viewport { width, height },
                }
            }
            _ => {}
        }
        if !transform.is_invertible() || !content.is_invertible() {
            return Ok(());
        }
        match kind {
            Kind::Shape | Kind::Text | Kind::Image => {
                self.leaf(node, kind, &style, transform, viewport, ops)
            }
            Kind::Group | Kind::Switch | Kind::Viewport | Kind::Use => {
                let start = ops.len();
                let mut pops = push_transform(ops, transform);
                if let Some(id) = style.clip_path.as_deref() {
                    let bbox = if self.needs_bbox(id) {
                        self.subtree_bounds(node)?
                    } else {
                        None
                    };
                    match self.clip_path(id, bbox, viewport)? {
                        Clipping::None => {}
                        Clipping::Hidden => {
                            ops.truncate(start);
                            return Ok(());
                        }
                        Clipping::Clips(clips) => {
                            pops += clips.len() as u32;
                            ops.extend(clips.into_iter().map(VectorOp::PushClip));
                        }
                    }
                }
                if let Some(rect) = viewport_clip {
                    ops.push(VectorOp::PushClip(VectorClip::Path(rect_path(rect), FillRule::NonZero)));
                    pops += 1;
                }
                if style.opacity < 1.0 {
                    ops.push(VectorOp::PushOpacity(style.opacity as f32));
                    pops += 1;
                }
                pops += push_transform(ops, content);
                tasks.push(Task::End {
                    pops,
                    active: node.id(),
                });
                self.set_active(node.id(), true);
                self.children(node, kind, &style, inner, depth, tasks)
            }
        }
    }

    /// Queues what a container draws.
    fn children(
        &mut self,
        node: Node<'a, 'input>,
        kind: Kind,
        style: &Rc<Style>,
        viewport: Viewport,
        depth: u32,
        tasks: &mut Vec<Task<'a, 'input>>,
    ) -> Result<(), Error> {
        let visit = |child: Node<'a, 'input>, instance: Instance| {
            Task::Visit(Visit {
                node: child,
                parent: Rc::clone(style),
                viewport,
                depth: depth + 1,
                instance,
            })
        };
        match kind {
            Kind::Use => {
                let Some(target) = href(node) else {
                    return Ok(());
                };
                let Some(id) = local_id(target) else {
                    self.warn("external references (files and URLs) are not loaded");
                    return Ok(());
                };
                let Some(element) = self.tree.element(id) else {
                    return Ok(());
                };
                if self.is_active(element.id()) {
                    return Err(cycle(id));
                }
                let dimension = |name: &str, axis: Axis, this: &Self| {
                    node.attribute(name)
                        .and_then(parse_length)
                        .map(|length| this.resolve(length, axis, style, viewport))
                };
                let instance = Instance::UseTarget {
                    width: dimension("width", Axis::X, self),
                    height: dimension("height", Axis::Y, self),
                };
                tasks.push(visit(element, instance));
            }
            Kind::Switch => {
                // The first child that draws; conditions are not evaluated.
                if let Some(child) = node.children().find(|child| {
                    is_svg(*child)
                        && !matches!(child.tag_name().name(), "title" | "desc" | "metadata")
                }) {
                    tasks.push(visit(child, Instance::Child));
                }
            }
            _ => {
                let children: Vec<Node<'a, 'input>> =
                    node.children().filter(Node::is_element).collect();
                tasks.extend(
                    children
                        .into_iter()
                        .rev()
                        .map(|child| visit(child, Instance::Child)),
                );
            }
        }
        Ok(())
    }

    /// A shape, text or image with its groups.
    fn leaf(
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
                if style.markers && matches!(node.tag_name().name(), "path" | "line" | "polyline" | "polygon") {
                    self.warn("markers are not supported; paths are drawn without them");
                }
                let bbox = path::bounds(&path).map(|(x, y, width, height)| Rect {
                    x,
                    y,
                    width,
                    height,
                });
                if !style.visible {
                    return Ok(());
                }
                let mut fill = self.fill(style, bbox, viewport)?;
                let mut stroke = self.stroke(style, bbox, viewport)?;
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
                let item = PathItem { path, fill, stroke };
                (vec![VectorOp::Path(item)], bbox)
            }
            Kind::Text => match self.text(node, style, viewport)? {
                Some((items, bbox)) => (items, Some(bbox)),
                None => return Ok(()),
            },
            _ => match self.image(node, style, viewport)? {
                Some((items, bbox)) => (items, Some(bbox)),
                None => return Ok(()),
            },
        };
        let start = ops.len();
        let mut pops = push_transform(ops, transform);
        if let Some(id) = style.clip_path.as_deref() {
            match self.clip_path(id, bbox, viewport)? {
                Clipping::None => {}
                Clipping::Hidden => {
                    ops.truncate(start);
                    return Ok(());
                }
                Clipping::Clips(clips) => {
                    pops += clips.len() as u32;
                    ops.extend(clips.into_iter().map(VectorOp::PushClip));
                }
            }
        }
        if opacity < 1.0 {
            ops.push(VectorOp::PushOpacity(opacity as f32));
            pops += 1;
        }
        ops.extend(content);
        ops.extend((0..pops).map(|_| VectorOp::Pop));
        Ok(())
    }

    fn warn_style(&mut self, style: &Style, kind: Kind) {
        if style.filter {
            self.warn("filter effects are not supported; the elements are drawn without them");
        }
        if style.mask {
            self.warn("masks are not supported; the elements are drawn unmasked");
        }
        for feature in &style.unsupported {
            let message = format!("{feature} is not supported and ignored");
            self.warn(&message);
        }
        if matches!(kind, Kind::Shape | Kind::Text)
            && (matches!(style.fill, PaintSpec::Context)
                || matches!(style.stroke, PaintSpec::Context))
        {
            self.warn("context-fill and context-stroke are not supported; they paint nothing");
        }
    }

    /// A length attribute in user units (`0` when missing or invalid).
    pub(super) fn length(
        &self,
        node: Node<'_, '_>,
        name: &str,
        axis: Axis,
        style: &Style,
        viewport: Viewport,
    ) -> f64 {
        self.length_or(node, name, Length::ZERO, axis, style, viewport)
    }

    pub(super) fn length_or(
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

    pub(super) fn resolve(&self, length: Length, axis: Axis, style: &Style, viewport: Viewport) -> f64 {
        match length.unit {
            Unit::Em => length.value * style.font_size,
            Unit::Ex => length.value * style.font_size / 2.0,
            Unit::Percent => {
                let base = match axis {
                    Axis::X => viewport.width,
                    Axis::Y => viewport.height,
                    Axis::Diagonal => viewport.diagonal(),
                };
                length.value / 100.0 * base
            }
            unit => length.value * absolute_factor(unit).unwrap_or(1.0),
        }
    }

    /// The geometry of a shape; `None` when it draws nothing.
    fn shape(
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
                self.charge_segments(path)?;
            }
            return Ok(path);
        }
        let mut builder = PathBuilder::new(self.segment_budget());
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
                path::ellipse(&mut builder, (length("cx", Axis::X), length("cy", Axis::Y)), (r, r))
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
                path::ellipse(&mut builder, (length("cx", Axis::X), length("cy", Axis::Y)), (rx, ry))
            }
        };
        built.map_err(|TooManySegments| too_complex(self.limits))?;
        let path = builder.finish().map(Arc::new);
        if let Some(path) = &path {
            self.charge_segments(path)?;
        }
        if cached {
            self.paths.insert(node.id(), path.clone());
        }
        Ok(path)
    }

    /// A paint for an element with the bounding box `bbox`: the paint and
    /// the alpha of its color.
    pub(super) fn paint(
        &mut self,
        spec: &PaintSpec,
        style: &Style,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<(Paint, f32)>, Error> {
        match spec {
            PaintSpec::None | PaintSpec::Context => Ok(None),
            PaintSpec::Color(color) => {
                let (rgb, alpha) = style.resolve_color(*color);
                Ok(Some((Paint::Color(rgb), alpha)))
            }
            PaintSpec::Url(id, fallback) => {
                let fallback = |this: &mut Self| match fallback {
                    Some(paint) => this.paint(paint, style, bbox, viewport),
                    None => Ok(None),
                };
                let Some(target) = self.tree.element(id) else {
                    return fallback(self);
                };
                if is_pattern(target) {
                    self.warn("patterns are not supported; their elements are painted with the fallback color or not at all");
                    return fallback(self);
                }
                if !is_gradient_element(target) {
                    return fallback(self);
                }
                let source = self.gradients.get(self.tree, target)?;
                let stops = source.stop_count() as u64;
                self.charge(stops.div_ceil(STOPS_PER_ELEMENT))?;
                Ok(source.paint(bbox, viewport))
            }
        }
    }

    pub(super) fn fill(
        &mut self,
        style: &Style,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<VectorFill>, Error> {
        let Some((paint, alpha)) = self.paint(&style.fill.clone(), style, bbox, viewport)? else {
            return Ok(None);
        };
        let opacity = alpha * style.fill_opacity as f32;
        Ok((opacity > 0.0).then_some(VectorFill {
            paint,
            opacity,
            rule: style.fill_rule,
        }))
    }

    pub(super) fn stroke(
        &mut self,
        style: &Style,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<VectorStroke>, Error> {
        let width = self.resolve(style.stroke_width, Axis::Diagonal, style, viewport);
        if !(width > 0.0 && width.is_finite()) {
            return Ok(None);
        }
        let Some((paint, alpha)) = self.paint(&style.stroke.clone(), style, bbox, viewport)? else {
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
            (valid && offset.is_finite()).then_some((array, offset))
        });
        Ok(Some(VectorStroke {
            paint,
            opacity,
            width: width as f32,
            cap: style.line_cap,
            join: style.line_join,
            miter_limit: style.miter_limit as f32,
            dash,
        }))
    }

    /// An `<image>`: its operations and its rectangle.
    fn image(
        &mut self,
        node: Node<'a, 'input>,
        style: &Style,
        viewport: Viewport,
    ) -> Result<Option<(Vec<VectorOp>, Rect)>, Error> {
        if !style.visible {
            return Ok(None);
        }
        let image = match self.images.get(&node.id()) {
            Some(image) => image.clone(),
            None => {
                let image = match href(node).map(|href| image::read(href, self.limits)) {
                    None => None,
                    Some(result) => match result? {
                        Ok(image) => Some(image),
                        Err(Skipped::External) => {
                            self.warn("external references (files and URLs) are not loaded");
                            None
                        }
                        Err(Skipped::NestedSvg) => {
                            self.warn("SVG documents in <image> are not drawn");
                            None
                        }
                        Err(Skipped::Unreadable) => {
                            self.warn("an <image> cannot be read; only base64 data URLs of PNG, JPEG, GIF and WebP images are drawn");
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
                .map_or(natural, |length| self.resolve(length, axis, style, viewport))
        };
        let mut width = size("width", Axis::X, natural_width);
        let mut height = size("height", Axis::Y, natural_height);
        // One `auto` size follows the other by the image's aspect ratio.
        let has = |name: &str| node.attribute(name).is_some_and(|value| value.trim() != "auto");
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
        let mapping = Matrix::translate(x, y).then(view_box_transform(view_box, aspect, width, height));
        let Some(affine) = mapping.to_affine() else {
            return Ok(None);
        };
        let mut ops = Vec::new();
        if aspect.slice {
            ops.push(VectorOp::PushClip(VectorClip::Path(rect_path(rect), FillRule::NonZero)));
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

    /// Whether the clip path `id` needs the bounding box of what it clips.
    fn needs_bbox(&self, id: &str) -> bool {
        self.tree.element(id).is_some_and(|clip| {
            clip.attribute("clipPathUnits") == Some("objectBoundingBox")
        })
    }

    /// The bounding box of a container's shapes and images in its own user
    /// space (for `objectBoundingBox` clip paths), without its text and
    /// `<use>` copies; every element visited is charged.
    fn subtree_bounds(&mut self, node: Node<'a, 'input>) -> Result<Option<Rect>, Error> {
        let mut bounds: Option<Rect> = None;
        let mut stack: Vec<(Node<'a, 'input>, Matrix)> = node
            .children()
            .filter(|child| is_svg(*child))
            .map(|child| (child, Matrix::IDENTITY))
            .collect();
        let style = Style::default();
        let viewport = Viewport {
            width: 100.0,
            height: 100.0,
        };
        while let Some((element, outer)) = stack.pop() {
            self.charge(1)?;
            let transform = outer.then(
                element
                    .attribute("transform")
                    .and_then(parse_transform)
                    .unwrap_or(Matrix::IDENTITY),
            );
            match element.tag_name().name() {
                "g" | "a" => stack.extend(
                    element
                        .children()
                        .filter(|child| is_svg(*child))
                        .map(|child| (child, transform)),
                ),
                "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => {
                    if let Some(path) = self.shape(element, &style, viewport)? {
                        let transformed = transform_path(&path, transform);
                        if let Some((x, y, width, height)) = path::bounds(&transformed) {
                            let rect = Rect {
                                x,
                                y,
                                width,
                                height,
                            };
                            bounds = Some(bounds.map_or(rect, |bounds| bounds.union(rect)));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(bounds)
    }

    /// The clip regions of the clip path `id` for an element with the
    /// bounding box `bbox`.
    ///
    /// # Errors
    ///
    /// A cycle of clip paths is `UNSUPPORTED_IMAGE`, nesting deeper than
    /// [`MAX_CLIP_DEPTH`] `LIMIT_EXCEEDED`.
    pub(super) fn clip_path(
        &mut self,
        id: &str,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Clipping, Error> {
        let Some(clip) = self
            .tree
            .element(id)
            .filter(|clip| is_svg(*clip) && clip.tag_name().name() == "clipPath")
        else {
            return Ok(Clipping::None);
        };
        if self.clips.contains(&clip.id()) {
            return Err(cycle(id));
        }
        if self.clips.len() >= MAX_CLIP_DEPTH as usize {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!("the SVG nests clip paths deeper than {MAX_CLIP_DEPTH} levels"),
            ));
        }
        self.clips.push(clip.id());
        let result = self.clip_regions(clip, bbox, viewport);
        self.clips.pop();
        result
    }

    fn clip_regions(
        &mut self,
        clip: Node<'a, 'input>,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Clipping, Error> {
        self.charge(1)?;
        let style = self.tree.defined_style(clip);
        let mut space = clip
            .attribute("transform")
            .and_then(parse_transform)
            .unwrap_or(Matrix::IDENTITY);
        if clip.attribute("clipPathUnits") == Some("objectBoundingBox") {
            let Some(bbox) = bbox.filter(|bbox| bbox.width > 0.0 && bbox.height > 0.0) else {
                return Ok(Clipping::Hidden);
            };
            space = space.then(Matrix::from_box(bbox.x, bbox.y, bbox.width, bbox.height));
        }
        if !space.is_invertible() {
            return Ok(Clipping::Hidden);
        }
        let mut clips = Vec::new();
        // The clip path's own `clip-path` intersects it.
        if let Some(outer) = style.clip_path.as_deref() {
            match self.clip_path(outer, bbox, viewport)? {
                Clipping::None => {}
                Clipping::Hidden => return Ok(Clipping::Hidden),
                Clipping::Clips(outer) => clips.extend(outer),
            }
        }
        // Each child: its transform, geometry or text, rule and own clip.
        let mut shapes: Vec<(Matrix, ClipContent, FillRule, Option<Arc<str>>)> = Vec::new();
        for child in clip.children().filter(|child| is_svg(*child)) {
            let (mut element, mut transform, mut child_style) = (child, Matrix::IDENTITY, self.tree.defined_style(child));
            if child.tag_name().name() == "use" {
                self.charge(1)?;
                let Some(target) = href(child).and_then(local_id).and_then(|id| self.tree.element(id)) else {
                    continue;
                };
                let x = self.length(child, "x", Axis::X, &child_style, viewport);
                let y = self.length(child, "y", Axis::Y, &child_style, viewport);
                transform = child
                    .attribute("transform")
                    .and_then(parse_transform)
                    .unwrap_or(Matrix::IDENTITY)
                    .then(Matrix::translate(x, y));
                let use_style = child_style;
                child_style = Rc::new(self.tree.style(target, &use_style));
                // The `<use>`'s clip path applies to the copy.
                if child_style.clip_path.is_none() {
                    Rc::make_mut(&mut child_style).clip_path.clone_from(&use_style.clip_path);
                }
                element = target;
            }
            if !is_svg(element) || !child_style.displayed || !child_style.visible {
                continue;
            }
            transform = transform.then(
                element
                    .attribute("transform")
                    .and_then(parse_transform)
                    .unwrap_or(Matrix::IDENTITY),
            );
            if !transform.is_invertible() {
                continue;
            }
            self.charge(1)?;
            let content = match element.tag_name().name() {
                "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => {
                    match self.shape(element, &child_style, viewport)? {
                        Some(path) => ClipContent::Path(path),
                        None => continue,
                    }
                }
                "text" => match self.text(element, &child_style, viewport)? {
                    Some((ops, _)) => ClipContent::Text(ops),
                    None => continue,
                },
                _ => continue,
            };
            shapes.push((transform, content, child_style.clip_rule, child_style.clip_path.clone()));
        }
        let simple = shapes
            .iter()
            .all(|(_, content, _, own)| matches!(content, ClipContent::Path(_)) && own.is_none())
            && (shapes.len() == 1
                || shapes
                    .iter()
                    .all(|(_, _, rule, _)| *rule == FillRule::NonZero));
        if simple {
            let mut combined = VectorPath::default();
            let mut rule = FillRule::NonZero;
            for (transform, content, child_rule, _) in &shapes {
                if let ClipContent::Path(path) = content {
                    combined
                        .segments
                        .extend(transform_path(path, space.then(*transform)).segments);
                    rule = *child_rule;
                }
            }
            if combined.segments.is_empty() {
                return Ok(Clipping::Hidden);
            }
            clips.push(VectorClip::Path(combined, rule));
            return Ok(Clipping::Clips(clips));
        }
        // An alpha mask of the children in black.
        let mut mask = Vec::new();
        let space_pops = push_transform(&mut mask, space);
        for (transform, content, rule, own) in shapes {
            let start = mask.len();
            let mut pops = push_transform(&mut mask, transform);
            if let Some(own) = own.as_deref() {
                let child_bbox = match &content {
                    ClipContent::Path(path) => path::bounds(path).map(|(x, y, width, height)| Rect {
                        x,
                        y,
                        width,
                        height,
                    }),
                    ClipContent::Text(_) => None,
                };
                match self.clip_path(own, child_bbox, viewport)? {
                    Clipping::None => {}
                    Clipping::Hidden => {
                        mask.truncate(start);
                        continue;
                    }
                    Clipping::Clips(own) => {
                        pops += own.len() as u32;
                        mask.extend(own.into_iter().map(VectorOp::PushClip));
                    }
                }
            }
            match content {
                ClipContent::Path(path) => mask.push(VectorOp::Path(PathItem {
                    path,
                    fill: Some(VectorFill {
                        paint: Paint::Color([0.0; 3]),
                        opacity: 1.0,
                        rule,
                    }),
                    stroke: None,
                })),
                ClipContent::Text(ops) => mask.extend(ops.into_iter().map(|op| match op {
                    VectorOp::Text(mut text) => {
                        text.fill = Some(VectorFill {
                            paint: Paint::Color([0.0; 3]),
                            opacity: 1.0,
                            rule: FillRule::NonZero,
                        });
                        text.stroke = None;
                        VectorOp::Text(text)
                    }
                    other => other,
                })),
            }
            mask.extend((0..pops).map(|_| VectorOp::Pop));
        }
        mask.extend((0..space_pops).map(|_| VectorOp::Pop));
        clips.push(VectorClip::Mask(Drawing { ops: mask }));
        Ok(Clipping::Clips(clips))
    }
}

enum ClipContent {
    Path(Arc<VectorPath>),
    Text(Vec<VectorOp>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Axis {
    X,
    Y,
    Diagonal,
}

/// Pushes `transform` unless it is the identity; the number of pushes.
pub(super) fn push_transform(ops: &mut Vec<VectorOp>, transform: Matrix) -> u32 {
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

fn rect_path(rect: Rect) -> VectorPath {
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

/// `path` with every point transformed.
fn transform_path(path: &VectorPath, transform: Matrix) -> VectorPath {
    let map = |x: f32, y: f32| {
        let (x, y) = transform.apply(f64::from(x), f64::from(y));
        (x as f32, y as f32)
    };
    let segments = path
        .segments
        .iter()
        .map(|segment| match *segment {
            Segment::MoveTo(x, y) => {
                let (x, y) = map(x, y);
                Segment::MoveTo(x, y)
            }
            Segment::LineTo(x, y) => {
                let (x, y) = map(x, y);
                Segment::LineTo(x, y)
            }
            Segment::QuadTo(x1, y1, x, y) => {
                let ((x1, y1), (x, y)) = (map(x1, y1), map(x, y));
                Segment::QuadTo(x1, y1, x, y)
            }
            Segment::CubicTo(x1, y1, x2, y2, x, y) => {
                let ((x1, y1), (x2, y2), (x, y)) = (map(x1, y1), map(x2, y2), map(x, y));
                Segment::CubicTo(x1, y1, x2, y2, x, y)
            }
            Segment::Close => Segment::Close,
        })
        .collect();
    VectorPath { segments }
}
