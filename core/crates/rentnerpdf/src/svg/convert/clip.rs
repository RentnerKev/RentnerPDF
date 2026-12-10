//! SVG clip regions and container geometry for object-bounding-box units.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use super::{Axis, Clipping, Converter, Instance, Kind, Placement, Visit, push_transform};
use crate::display::{
    Drawing, FillRule, Paint, PathItem, Segment, VectorClip, VectorFill, VectorOp, VectorPath,
};
use crate::error::{Error, ErrorCode};
use crate::svg::path;
use crate::svg::style::Style;
use crate::svg::transform::Matrix;
use crate::svg::tree::{href, is_svg, local_id};
use crate::svg::xml::{Node, NodeId};
use crate::svg::{
    EXTERNAL_REFERENCE_WARNING, MAX_CLIP_DEPTH, MAX_DEPTH, Rect, Viewport, cycle, too_deep,
};

impl<'t, 'a, 'input> Converter<'t, 'a, 'input> {
    /// Whether the clip path `id` needs the bounding box of what it clips.
    pub(super) fn needs_bbox(&self, id: &str) -> bool {
        local_id(id)
            .and_then(|id| self.tree.element(id))
            .is_some_and(|clip| clip.attribute("clipPathUnits") == Some("objectBoundingBox"))
    }

    /// Bounds of a container's geometry in the space where its clip is applied.
    /// Clip regions themselves do not affect these bounds.
    ///
    /// Measuring draws nothing, so it charges budgets of its own of the same
    /// size: the drawn content is not counted twice, and measuring the
    /// content of nested containers again stays bounded.
    pub(super) fn subtree_bounds(
        &mut self,
        node: Node<'a, 'input>,
        kind: Kind,
        style: &Rc<Style>,
        placement: &Placement,
    ) -> Result<Option<Rect>, Error> {
        self.swap_budgets();
        let bounds = self.measure(node, kind, style, placement);
        self.swap_budgets();
        bounds
    }

    fn measure(
        &mut self,
        node: Node<'a, 'input>,
        kind: Kind,
        style: &Rc<Style>,
        placement: &Placement,
    ) -> Result<Option<Rect>, Error> {
        let mut bounds: Option<Rect> = None;
        let context = Visit {
            node,
            parent: Rc::clone(style),
            viewport: placement.viewport,
            world: placement.content,
            depth: 1,
            instance: Instance::Child,
        };
        let mut active = HashSet::from([node.id()]);
        let mut stack = Vec::new();
        self.children(&context, kind, |visit| stack.push(BoundsTask::Visit(visit)));
        while let Some(task) = stack.pop() {
            self.cancel.check()?;
            let Visit {
                node,
                parent,
                viewport,
                world,
                depth,
                instance,
            } = match task {
                BoundsTask::Visit(visit) => visit,
                BoundsTask::End(id) => {
                    active.remove(&id);
                    continue;
                }
            };
            if !is_svg(node) {
                continue;
            }
            if active.contains(&node.id()) || self.is_active(node.id()) {
                return Err(cycle(node.attribute("id").unwrap_or_default()));
            }
            let Some(kind) = Self::kind(node, instance) else {
                continue;
            };
            if depth > MAX_DEPTH {
                return Err(too_deep());
            }
            self.charge(1)?;
            let style = Rc::new(self.tree.style(node, &parent)?);
            if !style.displayed {
                continue;
            }
            let Some(placement) = self.placement(node, kind, instance, &style, viewport) else {
                continue;
            };
            let world = world.then(placement.transform).then(placement.content);
            if world.to_affine().is_none() {
                continue;
            }
            let rect = match kind {
                Kind::Shape => self
                    .shape(node, &style, viewport)?
                    .and_then(|path| transform_path(&path, world))
                    .and_then(|path| path::bounds(&path)),
                Kind::Text => self
                    .text_clip(node, &style, viewport)?
                    .and_then(|(_, rect)| transform_rect(rect, world)),
                Kind::Image => self
                    .image(node, &style, viewport)?
                    .and_then(|(_, rect)| transform_rect(rect, world)),
                _ => {
                    let context = Visit {
                        node,
                        parent: style,
                        viewport: placement.viewport,
                        world,
                        depth,
                        instance,
                    };
                    active.insert(node.id());
                    stack.push(BoundsTask::End(node.id()));
                    self.children(&context, kind, |visit| stack.push(BoundsTask::Visit(visit)));
                    None
                }
            };
            if let Some(rect) = rect {
                bounds = Some(bounds.map_or(rect, |bounds| bounds.union(rect)));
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
        let Some(id) = local_id(id) else {
            self.warn(EXTERNAL_REFERENCE_WARNING);
            return Ok(Clipping::None);
        };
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

    /// Pushes the clip regions of the clip path `id` onto `ops`: the number
    /// of pops they need, or `None` when the clip path hides everything and
    /// `ops` was cut back to `start`.
    pub(super) fn push_clips(
        &mut self,
        ops: &mut Vec<VectorOp>,
        start: usize,
        id: &str,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Option<u32>, Error> {
        Ok(match self.clip_path(id, bbox, viewport)? {
            Clipping::None => Some(0),
            Clipping::Hidden => {
                ops.truncate(start);
                None
            }
            Clipping::Clips(clips) => {
                let pops = clips.len() as u32;
                ops.extend(clips.into_iter().map(VectorOp::PushClip));
                Some(pops)
            }
        })
    }

    fn clip_regions(
        &mut self,
        clip: Node<'a, 'input>,
        bbox: Option<Rect>,
        viewport: Viewport,
    ) -> Result<Clipping, Error> {
        self.charge(1)?;
        let style = self.tree.defined_style(clip)?;
        let mut space = self.transform(&style, viewport);
        let clip_viewport = if clip.attribute("clipPathUnits") == Some("objectBoundingBox") {
            let Some(bbox) = bbox.filter(|bbox| bbox.width > 0.0 && bbox.height > 0.0) else {
                return Ok(Clipping::Hidden);
            };
            space = Matrix::from_box(bbox.x, bbox.y, bbox.width, bbox.height).then(space);
            Viewport {
                width: 1.0,
                height: 1.0,
            }
        } else {
            viewport
        };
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
            let (mut element, mut transform, mut child_style) =
                (child, Matrix::IDENTITY, self.tree.defined_style(child)?);
            if child.tag_name().name() == "use" {
                self.charge(1)?;
                let Some(target) = href(child)
                    .and_then(local_id)
                    .and_then(|id| self.tree.element(id))
                else {
                    continue;
                };
                if child == target || self.is_active(target.id()) {
                    return Err(cycle(target.attribute("id").unwrap_or_default()));
                }
                if !child_style.displayed {
                    continue;
                }
                let x = self.length(child, "x", Axis::X, &child_style, clip_viewport);
                let y = self.length(child, "y", Axis::Y, &child_style, clip_viewport);
                transform = self
                    .transform(&child_style, clip_viewport)
                    .then(Matrix::translate(x, y));
                let use_style = child_style;
                child_style = Rc::new(self.tree.style(target, &use_style)?);
                // The `<use>`'s clip path applies to the copy.
                if child_style.clip_path.is_none() {
                    Rc::make_mut(&mut child_style)
                        .clip_path
                        .clone_from(&use_style.clip_path);
                }
                element = target;
            }
            if !is_svg(element) || !child_style.displayed || !child_style.visible {
                continue;
            }
            transform = transform.then(self.transform(&child_style, clip_viewport));
            if !transform.is_invertible() {
                continue;
            }
            self.charge(1)?;
            let content = match element.tag_name().name() {
                "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => {
                    match self.shape(element, &child_style, clip_viewport)? {
                        Some(path) => ClipContent::Path(path),
                        None => continue,
                    }
                }
                "text" => match self.text_clip(element, &child_style, clip_viewport)? {
                    Some((ops, bounds)) => ClipContent::Text(ops, bounds),
                    None => continue,
                },
                _ => continue,
            };
            shapes.push((
                transform,
                content,
                child_style.clip_rule,
                child_style.clip_path.clone(),
            ));
        }
        match shapes.as_slice() {
            [] => return Ok(Clipping::Hidden),
            [(transform, ClipContent::Path(path), rule, None)] => {
                let Some(path) = transform_path(path, space.then(*transform)) else {
                    return Ok(Clipping::Hidden);
                };
                clips.push(VectorClip::Path(path, *rule));
                return Ok(Clipping::Clips(clips));
            }
            _ => {}
        }
        // Each child paints its own silhouette into the alpha mask. Combining
        // paths could cancel overlapping silhouettes with different windings.
        let mut mask = Vec::new();
        let space_pops = push_transform(&mut mask, space);
        for (transform, content, rule, own) in shapes {
            if space.then(transform).to_affine().is_none() {
                continue;
            }
            let start = mask.len();
            let mut pops = push_transform(&mut mask, transform);
            if let Some(own) = own.as_deref() {
                let child_bbox = match &content {
                    ClipContent::Path(path) => path::bounds(path),
                    ClipContent::Text(_, bounds) => Some(*bounds),
                };
                let Some(own_pops) =
                    self.push_clips(&mut mask, start, own, child_bbox, clip_viewport)?
                else {
                    continue;
                };
                pops += own_pops;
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
                ClipContent::Text(ops, _) => mask.extend(ops),
            }
            mask.extend((0..pops).map(|_| VectorOp::Pop));
        }
        if mask.len() == space_pops as usize {
            return Ok(Clipping::Hidden);
        }
        mask.extend((0..space_pops).map(|_| VectorOp::Pop));
        clips.push(VectorClip::Mask(Drawing { ops: mask }));
        Ok(Clipping::Clips(clips))
    }
}

enum ClipContent {
    Path(Arc<VectorPath>),
    Text(Vec<VectorOp>, Rect),
}

enum BoundsTask<'a, 'input> {
    Visit(Visit<'a, 'input>),
    End(NodeId),
}

/// `path` with every point transformed.
fn transform_path(path: &VectorPath, transform: Matrix) -> Option<VectorPath> {
    let map = |x: f32, y: f32| {
        let (x, y) = transform.apply(f64::from(x), f64::from(y));
        let (x, y) = (x as f32, y as f32);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    };
    let segments = path
        .segments
        .iter()
        .map(|segment| {
            Some(match *segment {
                Segment::MoveTo(x, y) => {
                    let (x, y) = map(x, y)?;
                    Segment::MoveTo(x, y)
                }
                Segment::LineTo(x, y) => {
                    let (x, y) = map(x, y)?;
                    Segment::LineTo(x, y)
                }
                Segment::QuadTo(x1, y1, x, y) => {
                    let ((x1, y1), (x, y)) = (map(x1, y1)?, map(x, y)?);
                    Segment::QuadTo(x1, y1, x, y)
                }
                Segment::CubicTo(x1, y1, x2, y2, x, y) => {
                    let ((x1, y1), (x2, y2), (x, y)) = (map(x1, y1)?, map(x2, y2)?, map(x, y)?);
                    Segment::CubicTo(x1, y1, x2, y2, x, y)
                }
                Segment::Close => Segment::Close,
            })
        })
        .collect::<Option<_>>()?;
    Some(VectorPath { segments })
}

fn transform_rect(rect: Rect, transform: Matrix) -> Option<Rect> {
    let (x, y) = (rect.x, rect.y);
    let (right, bottom) = (x + rect.width, y + rect.height);
    let points = [(x, y), (x, bottom), (right, y), (right, bottom)];
    let bounds = points
        .into_iter()
        .map(|(x, y)| {
            let (x, y) = transform.apply(x, y);
            Rect {
                x,
                y,
                width: 0.0,
                height: 0.0,
            }
        })
        .reduce(Rect::union)?;
    [bounds.x, bounds.y, bounds.width, bounds.height]
        .into_iter()
        .all(f64::is_finite)
        .then_some(bounds)
}
