//! What belongs to painted content but is not visible: marked content,
//! artifacts, figures, links and anchors.

use std::sync::Arc;

use super::shapes::Bounds;
use super::{PagePaint, Painter};
use crate::display::{ArtifactKind, ElementArea, FigureBounds, LinkArea, Mark, MarkSpan};
use crate::error::Error;
use crate::layout::structure::{key, link_alt};
use crate::layout::tree::BoxId;
use crate::navigation::ElementData;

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
        let Some(figures) = &mut self.figures else {
            return;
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
        self.elements.extend_from_slice(&paint.elements);
        Ok(())
    }

    /// Records the clickable area of this link or element fragment.
    pub(super) fn navigate(&mut self, id: BoxId, x: f32, y: f32, height: f32) {
        let node = self.tree.node(id);
        let Some(nav) = node.nav() else {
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
                element: Arc::clone(element),
            });
        }
    }

    pub(super) fn visible_link_area(&self, mut bounds: Bounds) -> Option<Bounds> {
        for clip in self.scopes.iter().filter_map(|scope| scope.clip.as_ref()) {
            let clip = clip.bounds?;
            let right = (bounds.x + bounds.width).min(clip.x + clip.width);
            let bottom = (bounds.y + bounds.height).min(clip.y + clip.height);
            bounds.x = bounds.x.max(clip.x);
            bounds.y = bounds.y.max(clip.y);
            bounds.width = right - bounds.x;
            bounds.height = bottom - bounds.y;
        }
        (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
    }
}
