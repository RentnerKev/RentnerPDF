//! What belongs to painted content but is not visible: marked content,
//! artifacts, figures, links and anchors.

use std::sync::Arc;

use super::scopes::ScopeKind;
use super::shapes::Bounds;
use super::{PagePaint, Painter};
use crate::display::Affine as Matrix;
use crate::display::{
    ArtifactKind, DisplayItem, ElementArea, FigureBounds, LineCap, LinkArea, Mark, MarkSpan,
    Segment, StrokedPath, VectorPath,
};
use crate::error::Error;
use crate::forms::{FieldArea, FieldBox, TEXT_INSET, is_block};
use crate::geometry::Affine;
use crate::ir::{Field, FormRect};
use crate::layout::geometry::Layout;
use crate::layout::structure::{key, link_alt};
use crate::layout::transform::bounding_box;
use crate::layout::tree::BoxId;
use crate::navigation::ElementData;
use crate::text::TextDirection;

impl Painter<'_, '_> {
    /// Starts a run of items with `mark` in tagged documents; an empty run
    /// before it is dropped.
    pub(super) fn mark(&mut self, mark: Mark) {
        if self.tagged {
            self.push_span(self.items.len(), mark);
        }
    }

    /// Starts a run with `mark` at item `start`, the end of the items so far.
    pub(super) fn push_span(&mut self, start: usize, mark: Mark) {
        if self.marks.last().is_some_and(|last| last.start >= start) {
            self.marks.pop();
        }
        if self.marks.last().is_none_or(|last| last.mark != mark) {
            self.marks.push(MarkSpan { start, mark });
        }
    }

    /// The mark of box `id`'s text or image.
    pub(super) fn content_mark(&self, id: BoxId) -> Mark {
        match (self.artifact, self.tags) {
            (Some(kind), _) => Mark::Artifact(kind),
            (None, Some(tags)) if tags.is_artifact(id) => Mark::Artifact(ArtifactKind::Layout),
            _ => Mark::Content(key(id)),
        }
    }

    pub(super) fn figure(&self, id: BoxId) -> Option<usize> {
        if self.artifact.is_some() {
            return None;
        }
        self.tags.and_then(|tags| tags.figure(id))
    }

    pub(super) fn figure_rect(&mut self, figure: usize, edges: [f32; 4]) {
        let transform = self.transform();
        let Some(figures) = &mut self.figures else {
            return;
        };
        let edges = match transform {
            Some(transform) => {
                let [left, top, right, bottom] = edges;
                let [x, y, width, height] =
                    bounding_box(transform, [left, top, right - left, bottom - top]);
                [x, y, x + width, y + height]
            }
            None => edges,
        };
        let [left, top, right, bottom] = edges;
        if !edges.iter().all(|edge| edge.is_finite()) || right <= left || bottom <= top {
            return;
        }
        let entry = figures.entry(figure).or_insert(Some(FigureBounds {
            page: self.page,
            edges,
        }));
        if let Some(bounds) = entry {
            if bounds.page != self.page {
                *entry = None;
            } else {
                bounds.edges = [
                    bounds.edges[0].min(left),
                    bounds.edges[1].min(top),
                    bounds.edges[2].max(right),
                    bounds.edges[3].max(bottom),
                ];
            }
        }
    }

    /// Paints with `paint` as an artifact of `kind`.
    pub(super) fn as_artifact(&mut self, kind: ArtifactKind, paint: impl FnOnce(&mut Self)) {
        let previous = self.artifact.replace(kind);
        paint(self);
        self.artifact = previous;
    }

    /// Appends items painted elsewhere, such as a page's cached static header
    /// or footer, with their marks.
    pub(super) fn extend_ref(&mut self, paint: &PagePaint) -> Result<(), Error> {
        let offset = self.items.len();
        let count = paint.items.len();
        self.glyphs
            .append_ref(&paint.glyphs, &paint.items, &mut self.items)?;
        for (index, span) in paint.marks.iter().enumerate() {
            let end = paint.marks.get(index + 1).map_or(count, |next| next.start);
            if span.start >= end {
                continue;
            }
            self.push_span(offset + span.start, span.mark);
        }
        self.links.extend_from_slice(&paint.links);
        self.forms.extend_from_slice(&paint.forms);
        self.notes.extend_from_slice(&paint.notes);
        self.elements.extend_from_slice(&paint.elements);
        self.frames.extend_from_slice(&paint.frames);
        Ok(())
    }

    /// Records the clickable area of this link or element fragment.
    pub(super) fn navigate(&mut self, id: BoxId, x: f32, y: f32, height: f32) {
        let node = self.tree.node(id);
        let Some(nav) = node.nav().filter(|_| node.visible) else {
            return;
        };
        let area = Bounds {
            x,
            y,
            width: node.layout.size.width,
            height,
        };
        self.element(nav.element.as_ref(), area);
        if let Some(target) = &nav.link
            && let Some(bounds) = self.visible_link_area(area)
        {
            let alt = match self.tags {
                Some(tags) => tags.link_alt(id).map(str::to_owned),
                None if self.tagged => Some(link_alt(self.tree, id, target, None)),
                None => None,
            };
            self.links.push(LinkArea {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                target: target.clone(),
                key: key(id),
                alt,
            });
        }
    }

    /// Records where form field `id` with the box `bounds` is and what it
    /// shows, and draws the arrow of a list that opens.
    pub(super) fn form_field(&mut self, id: BoxId, field: &Arc<FieldBox>, bounds: Bounds) {
        let Layout {
            border, padding, ..
        } = &self.tree.node(id).layout;
        let edges = [border.top, border.right, border.bottom, border.left];
        let padding_edges = [padding.top, padding.right, padding.bottom, padding.left];
        let Some(padding_box) = bounds.inset(edges) else {
            return;
        };
        // A field without room for its padding can still be used.
        let (content, padding_edges) = padding_box
            .inset(padding_edges)
            .map_or((padding_box, [0.0; 4]), |content| (content, padding_edges));
        let area = match &field.field {
            Field::Button(_) => bounds,
            Field::Checkbox(_) | Field::Radio(_) => padding_box,
            kind => {
                // Readers keep this space from the text themselves.
                let [top, mut right, bottom, mut left] =
                    padding_edges.map(|edge| edge.min(TEXT_INSET));
                if matches!(kind, Field::Select(_)) {
                    let is_rtl = field.text.direction == TextDirection::Rtl;
                    let (x, space) = if is_rtl {
                        left = padding_edges[3];
                        (padding_box.x, left)
                    } else {
                        right = padding_edges[1];
                        (content.x + content.width, right)
                    };
                    self.arrow(field, x + space / 2.0, space, padding_box);
                }
                let (y, height) = if is_block(kind) {
                    (content.y - top, content.height + top + bottom)
                } else {
                    (padding_box.y, padding_box.height)
                };
                Bounds {
                    x: content.x - left,
                    y,
                    width: content.width + left + right,
                    height,
                }
            }
        };
        let Some(area) = self.visible_link_area(area) else {
            return;
        };
        let content = self
            .transform()
            .map_or(content, |matrix| content.transform(matrix));
        self.forms.push(FieldArea {
            rect: form_rect(area),
            content: form_rect(content),
            field: Arc::clone(field),
            key: key(id),
        });
    }

    /// An arrow that points down, around `x` in the padding of a field.
    fn arrow(&mut self, field: &FieldBox, x: f32, space: f32, bounds: Bounds) {
        let side = (field.text.font_size * 0.3).min(space * 0.3);
        if side <= 0.0 {
            return;
        }
        self.mark(Mark::Artifact(
            self.artifact.unwrap_or(ArtifactKind::Layout),
        ));
        let y = bounds.y + bounds.height / 2.0;
        self.items.push(DisplayItem::Stroke(Box::new(StrokedPath {
            path: VectorPath {
                segments: vec![
                    Segment::MoveTo(x - side, y - side / 2.0),
                    Segment::LineTo(x, y + side / 2.0),
                    Segment::LineTo(x + side, y - side / 2.0),
                ],
            },
            width: side / 3.0,
            fill: field.fill,
            cap: LineCap::Butt,
            dash: None,
        })));
    }

    /// Records where a fragment of an element is for a live preview.
    pub(super) fn element(&mut self, element: Option<&Arc<ElementData>>, area: Bounds) {
        if self.tree.records_elements
            && let Some(element) = element
            && let Some(bounds) = self.visible_link_area(area)
        {
            // A paragraph consists of a box and the lines inside of it.
            let is_recorded = self.elements.last().is_some_and(|last| {
                Arc::ptr_eq(&last.element, element)
                    && last.x <= bounds.x
                    && last.y <= bounds.y
                    && last.x + last.width >= bounds.x + bounds.width
                    && last.y + last.height >= bounds.y + bounds.height
            });
            if is_recorded {
                return;
            }
            self.elements.push(ElementArea {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                shape: self.transform().and_then(|matrix| turned(matrix, area)),
                element: Arc::clone(element),
            });
        }
    }

    /// The product of the open transforms.
    pub(super) fn transform(&self) -> Option<Affine> {
        self.scopes
            .iter()
            .filter_map(|scope| match scope.kind {
                ScopeKind::Transform(matrix) => Some(matrix),
                _ => None,
            })
            .reduce(|outer, inner| outer * inner)
    }

    /// The rectangle around what is visible of `bounds` where the painter
    /// is: inside of the open clips and transforms.
    pub(super) fn visible_link_area(&self, mut bounds: Bounds) -> Option<Bounds> {
        let mut scopes = self.scopes.as_slice();
        // What transforms `bounds` up to `scopes`, from the inside out.
        let mut transform: Option<Affine> = None;
        loop {
            let innermost = scopes
                .iter()
                .rposition(|scope| matches!(scope.kind, ScopeKind::Transform(_)));
            let (outside, inside) = scopes.split_at(innermost.map_or(0, |index| index + 1));
            for scope in inside {
                let clip = match &scope.kind {
                    ScopeKind::Clip(clip) => clip.bounds?,
                    ScopeKind::Hidden => return None,
                    ScopeKind::Transform(_) | ScopeKind::Opacity => continue,
                };
                if let Some(transform) = transform.take() {
                    bounds = bounds.transform(transform);
                }
                let right = (bounds.x + bounds.width).min(clip.x + clip.width);
                let bottom = (bounds.y + bounds.height).min(clip.y + clip.height);
                bounds.x = bounds.x.max(clip.x);
                bounds.y = bounds.y.max(clip.y);
                bounds.width = right - bounds.x;
                bounds.height = bottom - bounds.y;
            }
            let is_visible = bounds.width > 0.0 && bounds.height > 0.0;
            if !is_visible {
                return None;
            }
            let Some((outermost, rest)) = outside.split_last() else {
                break;
            };
            if let ScopeKind::Transform(matrix) = outermost.kind {
                transform = Some(transform.map_or(matrix, |inner| matrix * inner));
            }
            scopes = rest;
        }
        Some(transform.map_or(bounds, |transform| bounds.transform(transform)))
    }
}

fn form_rect(bounds: Bounds) -> FormRect {
    FormRect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    }
}

/// The matrix that puts the unit square on `bounds` after `transform`, unless
/// the result is as upright as before.
fn turned(transform: Affine, bounds: Bounds) -> Option<Matrix> {
    let [a, b, c, d, ..] = transform.as_coeffs();
    let is_upright = b == 0.0 && c == 0.0 || a == 0.0 && d == 0.0;
    let [x, y, width, height] = [bounds.x, bounds.y, bounds.width, bounds.height].map(f64::from);
    let matrix = transform * Affine::translate((x, y)) * Affine::scale_non_uniform(width, height);
    (!is_upright).then(|| Matrix(matrix.as_coeffs().map(|value| value as f32)))
}
