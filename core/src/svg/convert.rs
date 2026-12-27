//! The converter: walks the element instances of an SVG with an explicit
//! stack and emits the drawing's operations.
//!
//! Containers emit their group operations, then their children are visited
//! and an end task pops the groups again; leaves (shapes, text, images) are
//! converted at once. Every instance is charged to the element budget, and
//! the containers on the current path are marked active, so a `<use>` of an
//! active element is a reference cycle.

mod clip;
mod leaf;
mod paint;
mod style;

use std::rc::Rc;
use std::sync::Arc;

use leaf::rect_path;
pub(super) use style::push_transform;

use super::number::{Length, parse_length};
use super::paint::Gradients;
use super::style::Style;
use super::transform::{
    AspectRatio, Matrix, ViewBox, parse_aspect_ratio, parse_view_box, view_box_transform,
};
use super::tree::{Tree, href, is_svg, local_id};
use super::{
    Axis, ConversionContext, MAX_DEPTH, MAX_PATH_SEGMENTS, Rect, SEGMENTS_PER_ELEMENT, Viewport,
    cycle, too_complex, too_deep, too_many_segments,
};
use crate::assets::RasterImage;
use crate::cancel::CancelToken;
use crate::display::{Drawing, FillRule, Segment, VectorClip, VectorOp, VectorPath};
use crate::error::Error;
use crate::hash::FxHashMap;
use crate::limits::Limits;
use crate::text::{TextContext, Typesetter};
use crate::xml::{Node, NodeId};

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
    pub(super) unregistered_families: Vec<String>,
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
            unregistered_families: Vec::new(),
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

    /// Records a font family that a text asks for and no font has once.
    pub(super) fn unregistered_family(&mut self, family: &str) {
        if !self
            .unregistered_families
            .iter()
            .any(|known| known == family)
        {
            self.unregistered_families.push(family.to_owned());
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
