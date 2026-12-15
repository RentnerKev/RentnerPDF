//! The converter: walks the element instances of an SVG with an explicit
//! stack and emits the drawing's operations.
//!
//! Containers emit their group operations, then their children are visited
//! and an end task pops the groups again; leaves (shapes, text, images) are
//! converted at once. Every instance is charged to the element budget, and
//! the containers on the current path are marked active, so a `<use>` of an
//! active element is a reference cycle.

use std::rc::Rc;
use std::sync::Arc;

use super::image::{self, Skipped};
use super::number::{Length, Unit, absolute_factor, parse_length};
use super::paint::{Gradients, is_gradient_element, is_pattern};
use super::path::{self, PathBuilder, TooManySegments};
use super::style::{PaintSpec, Style};
use super::transform::{
    AspectRatio, Matrix, ViewBox, parse_aspect_ratio, parse_view_box, view_box_transform,
};
use super::tree::{Tree, href, is_svg, local_id};
use super::xml::{Node, NodeId};
use super::{
    ANIMATION_WARNING, Axis, ConversionContext, EXTERNAL_REFERENCE_WARNING, MAX_DEPTH,
    MAX_PATH_SEGMENTS, Rect, SEGMENTS_PER_ELEMENT, STOPS_PER_ELEMENT, Viewport, cycle, too_complex,
    too_deep, too_many_segments,
};
use crate::assets::RasterImage;
use crate::cancel::CancelToken;
use crate::display::{
    Drawing, FillRule, Paint, PathItem, Segment, VectorClip, VectorFill, VectorImage, VectorOp,
    VectorPath, VectorStroke,
};
use crate::error::Error;
use crate::hash::FxHashMap;
use crate::limits::Limits;
use crate::text::{TextContext, Typesetter};

mod clip;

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
    world: Matrix,
    depth: u32,
    instance: Instance,
}

struct Placement {
    transform: Matrix,
    content: Matrix,
    viewport: Viewport,
    viewport_clip: Option<Rect>,
}

enum Task<'a, 'input> {
    Visit(Visit<'a, 'input>),
    /// Ends a container: pops its groups and deactivates it.
    End {
        pops: u32,
        active: NodeId,
    },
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
    text_context: Option<TextContext<'t>>,
    typesetter: Option<Typesetter<'t>>,
    pub(super) cancel: &'t CancelToken,
    pub(super) limits: &'t Limits,
    /// The one element to instantiate from the root of an OpenType SVG.
    glyph: Option<Node<'a, 'input>>,
    /// Element instances still allowed.
    budget: u64,
    initial: u64,
    segments_left: usize,
    /// UTF-8 bytes of text still allowed.
    pub(super) text_bytes: usize,
    /// Elements, path segments and text bytes still allowed for measuring
    /// containers, which [`Self::swap_budgets`] exchanges with the drawing
    /// budgets above.
    measuring: (u64, usize, usize),
    warnings: Vec<String>,
    /// Containers on the current instance path, by node index.
    active: Vec<bool>,
    /// Geometry of `path`, `polyline` and `polygon`, which has no units.
    paths: FxHashMap<NodeId, Option<Arc<VectorPath>>>,
    gradients: Gradients,
    /// Remaining raster pixels before decoding embedded images.
    remaining_pixels: u64,
    /// Each image node decodes once, even when reused by `<use>` or bounds.
    images: FxHashMap<NodeId, Option<Arc<RasterImage>>>,
    /// Clip paths being converted, innermost last.
    clips: Vec<NodeId>,
}

impl<'t, 'a, 'input> Converter<'t, 'a, 'input> {
    pub(super) fn new(
        tree: &'t Tree<'a, 'input>,
        context: ConversionContext<'t>,
        budget: u64,
        remaining_pixels: u64,
        glyph: Option<Node<'a, 'input>>,
    ) -> Self {
        Self {
            tree,
            text_context: context.text,
            typesetter: None,
            cancel: context.cancel,
            limits: context.limits,
            glyph,
            budget,
            initial: budget,
            segments_left: MAX_PATH_SEGMENTS,
            text_bytes: context.limits.max_text_bytes,
            measuring: (budget, MAX_PATH_SEGMENTS, context.limits.max_text_bytes),
            warnings: Vec::new(),
            active: vec![false; tree.document.descendants().len()],
            paths: FxHashMap::default(),
            gradients: Gradients::default(),
            remaining_pixels,
            images: FxHashMap::default(),
            clips: Vec::new(),
        }
    }

    /// Lazily initializes the text typesetter on the first `<text>` element.
    pub(super) fn typesetter(&mut self) -> Option<&mut Typesetter<'t>> {
        if self.typesetter.is_none()
            && let Some(text) = self.text_context.take()
        {
            self.typesetter = Some(Typesetter::new(text));
        }
        self.typesetter.as_mut()
    }

    /// Records an `UNSUPPORTED_SVG_FEATURE` message once.
    pub(super) fn warn(&mut self, message: &str) {
        if !self.warnings.iter().any(|known| known == message) {
            self.warnings.push(message.to_owned());
        }
    }

    /// Warnings, decoded bytes, remaining raster pixels and charged
    /// instances, those charged for measuring included.
    pub(super) fn finish(self) -> (Vec<String>, usize, u64, usize) {
        let instances = (self.initial - self.budget) as usize;
        let measured = (self.initial - self.measuring.0) as usize;
        let segments = MAX_PATH_SEGMENTS - self.segments_left;
        let text_bytes = self.limits.max_text_bytes - self.text_bytes;
        let bytes = self
            .images
            .values()
            .flatten()
            .fold(0_usize, |bytes, image| bytes.saturating_add(image.cost));
        let bytes = bytes
            .saturating_add(instances.saturating_mul(64))
            .saturating_add(segments.saturating_mul(std::mem::size_of::<Segment>()))
            .saturating_add(text_bytes.saturating_mul(20));
        (
            self.warnings,
            bytes,
            self.remaining_pixels,
            instances.saturating_add(measured),
        )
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
        let configured =
            usize::try_from(self.budget.saturating_mul(SEGMENTS_PER_ELEMENT)).unwrap_or(usize::MAX);
        configured.min(self.segments_left)
    }

    /// Exchanges the drawing budgets with the budgets for measuring.
    pub(super) fn swap_budgets(&mut self) {
        let drawing = (self.budget, self.segments_left, self.text_bytes);
        (self.budget, self.segments_left, self.text_bytes) = self.measuring;
        self.measuring = drawing;
    }

    fn charge_segments(&mut self, segments: usize) -> Result<(), Error> {
        self.segments_left = self
            .segments_left
            .checked_sub(segments)
            .ok_or_else(too_many_segments)?;
        self.charge((segments as u64).div_ceil(SEGMENTS_PER_ELEMENT))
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
        let style = self.tree.defined_style(root)?;
        let mut world = self.transform(&style, Viewport { width, height });
        if world.to_affine().is_none() {
            return Ok(Drawing { ops: Vec::new() });
        }
        let mut ops = Vec::new();
        let mut pops = push_transform(&mut ops, world);
        let viewport = match view_box {
            Some(view_box) => {
                let mapping = view_box_transform(view_box, aspect, width, height);
                world = world.then(mapping);
                if world.to_affine().is_none() {
                    return Ok(Drawing { ops: Vec::new() });
                }
                pops += push_transform(&mut ops, mapping);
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
            world,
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
            self.cancel.check()?;
        }
        ops.extend((0..pops).map(|_| VectorOp::Pop));
        Ok(Drawing { ops })
    }

    fn kind(node: Node<'_, '_>, instance: Instance) -> Option<Kind> {
        let kind = match node.tag_name().name() {
            "svg" => Kind::Viewport,
            "symbol" if matches!(instance, Instance::UseTarget { .. }) => Kind::Viewport,
            "g" | "a" => Kind::Group,
            "switch" => Kind::Switch,
            "use" => Kind::Use,
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => Kind::Shape,
            "text" => Kind::Text,
            "image" => Kind::Image,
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
            world,
            depth,
            instance,
        } = visit;
        if !is_svg(node) {
            return Ok(());
        }
        if self.is_active(node.id()) {
            return Err(cycle(node.attribute("id").unwrap_or_default()));
        }
        let Some(kind) = Self::kind(node, instance) else {
            return Ok(());
        };
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        self.charge(1)?;
        // `root()` read the root's transform from the same style.
        let style = if instance == Instance::Root {
            self.tree.defined_style(node)?
        } else {
            Rc::new(self.tree.style(node, &parent)?)
        };
        if !style.displayed || style.opacity <= 0.0 {
            return Ok(());
        }
        self.warn_style(&style, kind);
        let Some(placement) = self.placement(node, kind, instance, &style, viewport) else {
            return Ok(());
        };
        let Placement {
            transform,
            content,
            viewport: inner,
            viewport_clip,
        } = placement;
        let world = world.then(transform).then(content);
        if world.to_affine().is_none() {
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
                        self.subtree_bounds(node, kind, &style, &placement)?
                    } else {
                        None
                    };
                    let Some(clip_pops) = self.push_clips(ops, start, id, bbox, viewport)? else {
                        return Ok(());
                    };
                    pops += clip_pops;
                }
                if let Some(rect) = viewport_clip {
                    let path = rect_path(rect);
                    self.charge_segments(path.segments.len())?;
                    ops.push(VectorOp::PushClip(VectorClip::Path(
                        path,
                        FillRule::NonZero,
                    )));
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
                let child_context = Visit {
                    node,
                    parent: style,
                    viewport: inner,
                    world,
                    depth,
                    instance,
                };
                self.children(&child_context, kind, |visit| tasks.push(Task::Visit(visit)));
                Ok(())
            }
        }
    }

    fn placement(
        &mut self,
        node: Node<'a, 'input>,
        kind: Kind,
        instance: Instance,
        style: &Style,
        viewport: Viewport,
    ) -> Option<Placement> {
        let mut transform = if instance == Instance::Root {
            Matrix::IDENTITY
        } else {
            self.transform(style, viewport)
        };
        // A nested viewport: its clip and its viewBox mapping.
        let mut viewport_clip = None;
        let mut content = Matrix::IDENTITY;
        let mut inner = viewport;
        match (kind, instance) {
            (Kind::Use, _) => {
                let x = self.length(node, "x", Axis::X, style, viewport);
                let y = self.length(node, "y", Axis::Y, style, viewport);
                transform = transform.then(Matrix::translate(x, y));
            }
            (Kind::Viewport, Instance::Root) => {}
            (Kind::Viewport, _) => {
                let (use_width, use_height) = match instance {
                    Instance::UseTarget { width, height } => (width, height),
                    Instance::Root | Instance::Child => (None, None),
                };
                let x = self.length(node, "x", Axis::X, style, viewport);
                let y = self.length(node, "y", Axis::Y, style, viewport);
                let width = use_width.unwrap_or_else(|| {
                    self.length_or(
                        node,
                        "width",
                        Length::percent(100.0),
                        Axis::X,
                        style,
                        viewport,
                    )
                });
                let height = use_height.unwrap_or_else(|| {
                    self.length_or(
                        node,
                        "height",
                        Length::percent(100.0),
                        Axis::Y,
                        style,
                        viewport,
                    )
                });
                if width <= 0.0
                    || height <= 0.0
                    || !(width as f32).is_finite()
                    || !(height as f32).is_finite()
                {
                    return None;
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
        transform.to_affine()?;
        content.to_affine()?;
        Some(Placement {
            transform,
            content,
            viewport: inner,
            viewport_clip,
        })
    }

    /// Queues what a container draws.
    fn children(
        &self,
        context: &Visit<'a, 'input>,
        kind: Kind,
        mut emit: impl FnMut(Visit<'a, 'input>),
    ) {
        let Visit {
            node,
            parent: ref style,
            viewport,
            world,
            depth,
            ..
        } = *context;
        let visit = |child: Node<'a, 'input>, instance: Instance| Visit {
            node: child,
            parent: Rc::clone(style),
            viewport,
            world,
            depth: depth + 1,
            instance,
        };
        if context.instance == Instance::Root
            && let Some(glyph) = self.glyph
            && glyph != node
        {
            // OpenType substitutes a local use of this element for the
            // root's ordinary children, even when it is defined in <defs>.
            emit(visit(
                glyph,
                Instance::UseTarget {
                    width: None,
                    height: None,
                },
            ));
            return;
        }
        match kind {
            Kind::Use => {
                let Some(id) = href(node).and_then(local_id) else {
                    return;
                };
                let Some(element) = self.tree.element(id) else {
                    return;
                };
                let dimension = |name: &str, axis: Axis, this: &Self| {
                    node.attribute(name)
                        .and_then(parse_length)
                        .map(|length| this.resolve(length, axis, style, viewport))
                };
                let instance = Instance::UseTarget {
                    width: dimension("width", Axis::X, self),
                    height: dimension("height", Axis::Y, self),
                };
                emit(visit(element, instance));
            }
            Kind::Switch => {
                // The first child whose conditions pass and that draws:
                // Illustrator puts a `foreignObject` that requires an
                // extension before the artwork.
                if let Some(child) = node.children().find(|child| {
                    is_svg(*child)
                        && conditions_pass(*child)
                        && Self::kind(*child, Instance::Child).is_some()
                }) {
                    emit(visit(child, Instance::Child));
                }
            }
            _ => {
                for child in node.children().rev().filter(Node::is_element) {
                    emit(visit(child, Instance::Child));
                }
            }
        }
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

    fn warn_style(&mut self, style: &Style, kind: Kind) {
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

    pub(super) fn warn_text_span(&mut self, style: &Style) {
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
    pub(super) fn transform(&self, style: &Style, viewport: Viewport) -> Matrix {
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

    pub(super) fn resolve(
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
                if !is_gradient_element(target) {
                    return Ok(fallback());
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

    pub(super) fn stroke(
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

    /// An `<image>`: its operations and its rectangle, whatever its
    /// `visibility`, as the bounds of a container include hidden images.
    fn image(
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

/// Whether the conditional processing attributes of `node` pass, as a
/// `<switch>` evaluates them: no extension is supported, and an empty
/// `systemLanguage` matches no language. Listed languages are not matched
/// against a reader's language.
pub(super) fn conditions_pass(node: Node<'_, '_>) -> bool {
    node.attribute("requiredExtensions").is_none()
        && node
            .attribute("systemLanguage")
            .is_none_or(|languages| !languages.trim().is_empty())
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
