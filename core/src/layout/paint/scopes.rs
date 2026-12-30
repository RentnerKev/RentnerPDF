//! What spans several boxes: transforms, opacity groups, overflow clips and
//! the outlines that wait for the end of any of them.

use super::shapes::{Borders, Bounds, Radii};
use super::{Painter, shapes};
use crate::display::{ArtifactKind, DisplayItem, Mark, VectorPath};
use crate::geometry::Affine;
use crate::layout::paginate::Fragment;
use crate::layout::transform::Placement;
use crate::layout::tree::BoxId;
use crate::style::Overflow;

/// An open transform, opacity group or overflow clip.
pub(super) struct Scope {
    pub(super) id: BoxId,
    pub(super) kind: ScopeKind,
    /// How many outlines were pending before it: those after are inside.
    outlines: usize,
}

pub(super) enum ScopeKind {
    Transform(Affine),
    /// A transform that leaves nothing to see.
    Hidden,
    Opacity,
    Clip(OverflowClip),
}

pub(super) struct OverflowClip {
    /// The rectangle around the padding box, for link annotations; an empty
    /// clip hides all links.
    pub(super) bounds: Option<Bounds>,
    /// The fragment of the box it belongs to, and whether that is the first
    /// and the last one.
    area: (Bounds, bool, bool),
}

pub(super) struct PendingOutline {
    pub(super) id: BoxId,
    pub(super) artifact: ArtifactKind,
    pub(super) lines: Borders,
}

impl Painter<'_, '_> {
    /// Ends the clips and groups of the boxes `fragment` is not inside; all
    /// of them without a fragment.
    pub(super) fn leave_scopes(&mut self, fragment: Option<&Fragment>) {
        while let Some(scope) = self.scopes.last() {
            if fragment.is_some_and(|fragment| self.tree.is_inside(scope.id, fragment)) {
                break;
            }
            self.pop_scope();
        }
    }

    /// The opacity of box `id` when it is painted. An absolutely positioned
    /// box is outside of the groups between it and its containing block and
    /// takes their opacities along.
    #[inline]
    pub(super) fn opacity(&self, id: BoxId) -> f32 {
        if self.tree.has_opacities {
            self.group_opacity(id)
        } else {
            1.0
        }
    }

    fn group_opacity(&self, id: BoxId) -> f32 {
        let node = self.tree.node(id);
        let mut opacity = node.style.opacity;
        if node.is_out_of_flow() {
            let mut current = node.parent;
            while let Some(ancestor) = current {
                let node = self.tree.node(ancestor);
                // The containing block, see `BoxTree::containing_block`.
                if !node.hoisted().is_empty() {
                    break;
                }
                opacity *= node.style.opacity;
                current = node.parent;
            }
        }
        opacity
    }

    fn push_scope(&mut self, id: BoxId, kind: ScopeKind, start: DisplayItem) {
        self.items.push(start);
        self.scopes.push(Scope {
            id,
            kind,
            outlines: self.outlines.len(),
        });
    }

    /// Starts the transform of box `id`, if it has one, for its part with
    /// the border box `bounds`.
    pub(super) fn push_transform(&mut self, id: BoxId, bounds: Bounds) {
        let border_box = [bounds.x, bounds.y, bounds.width, bounds.height];
        let (kind, start) = match self.tree.placement(id, border_box) {
            Placement::Plain => return,
            Placement::Transformed(matrix) => (
                ScopeKind::Transform(matrix.into()),
                DisplayItem::PushTransform(matrix),
            ),
            // Nothing is visible inside a clip without area.
            Placement::Hidden => (
                ScopeKind::Hidden,
                DisplayItem::PushClip(VectorPath::default()),
            ),
        };
        self.push_scope(id, kind, start);
    }

    /// The open transforms as one, if there are any; `None` where they leave
    /// nothing to see.
    pub(super) fn frame_transform(&self) -> Option<Option<Affine>> {
        let mut transform: Option<Affine> = None;
        for scope in &self.scopes {
            match scope.kind {
                ScopeKind::Hidden => return None,
                ScopeKind::Transform(matrix) => {
                    transform = Some(transform.map_or(matrix, |outer| outer * matrix));
                }
                ScopeKind::Opacity | ScopeKind::Clip(_) => {}
            }
        }
        Some(transform)
    }

    /// Starts the group of box `id` if it has an `opacity` below 1.
    pub(super) fn push_opacity(&mut self, id: BoxId, opacity: f32) {
        if opacity < 1.0 {
            self.push_scope(id, ScopeKind::Opacity, DisplayItem::PushOpacity(opacity));
        }
    }

    /// The corner radii of a fragment of box `id` `height` tall.
    pub(super) fn radii(&self, id: BoxId, first: bool, last: bool, height: f32) -> Radii {
        let node = self.tree.node(id);
        let Some(decoration) = node
            .decoration
            .as_deref()
            .filter(|decoration| decoration.has_radius)
        else {
            return Radii::default();
        };
        let size = node.layout.size;
        Radii::resolve(&decoration.radii, size.width, size.height, node.font_size)
            .slice(first, last)
            .fit(size.width, height)
    }

    /// Starts a padding-box clip when this fragment hides or clips its overflow.
    pub(super) fn push_overflow_clip(
        &mut self,
        id: BoxId,
        bounds: Bounds,
        first: bool,
        last: bool,
    ) {
        let node = self.tree.node(id);
        if node.style.overflow == Overflow::Visible {
            return;
        }
        let border = node.layout.border;
        let insets = [
            if first { border.top } else { 0.0 },
            border.right,
            if last { border.bottom } else { 0.0 },
            border.left,
        ];
        let radii = self.radii(id, first, last, bounds.height).inset(insets);
        // A box without a padding box shows none of its content.
        let padding_box = bounds.inset(insets);
        let path = padding_box.map_or_else(VectorPath::default, |inner| {
            shapes::rounded_path(inner, &radii)
        });
        let clip = OverflowClip {
            bounds: padding_box,
            area: (bounds, first, last),
        };
        self.push_scope(id, ScopeKind::Clip(clip), DisplayItem::PushClip(path));
    }

    /// Ends the innermost scope, after the outlines inside of it.
    fn pop_scope(&mut self) {
        self.draw_outlines(0);
        match self.scopes.pop().map(|scope| scope.kind) {
            Some(ScopeKind::Transform(_)) => self.end_group(DisplayItem::PopTransform),
            Some(ScopeKind::Opacity) => self.end_group(DisplayItem::PopOpacity),
            Some(ScopeKind::Hidden | ScopeKind::Clip(_)) => self.items.push(DisplayItem::PopClip),
            None => {}
        }
        if !self.pending_marks.is_empty() {
            self.draw_pending_marks();
        }
    }

    /// Ends the innermost scopes until `count` are left.
    #[inline]
    pub(super) fn pop_scopes(&mut self, count: usize) {
        while self.scopes.len() > count {
            self.pop_scope();
        }
    }

    /// Ends the items of the innermost transform or opacity group with
    /// `end`; one without items leaves nothing behind.
    pub(super) fn end_group(&mut self, end: DisplayItem) {
        if !matches!(
            self.items.last(),
            Some(DisplayItem::PushOpacity(_) | DisplayItem::PushTransform(_))
        ) {
            self.items.push(end);
            return;
        }
        self.items.pop();
        while self
            .marks
            .last()
            .is_some_and(|mark| mark.start > self.items.len())
        {
            self.marks.pop();
        }
    }

    /// The index of the first pending outline inside the innermost scope.
    fn first_inner_outline(&self) -> usize {
        let first = self.scopes.last().map_or(0, |scope| scope.outlines);
        first.min(self.outlines.len())
    }

    /// Draws the pending outlines from index `from` on that are inside the
    /// innermost scope.
    pub(super) fn draw_outlines(&mut self, from: usize) {
        let from = from
            .max(self.first_inner_outline())
            .min(self.outlines.len());
        for PendingOutline {
            artifact, lines, ..
        } in self.outlines.split_off(from)
        {
            self.mark(Mark::Artifact(artifact));
            lines.paint(&mut self.items);
        }
    }

    /// Draws the outlines of the box that positioned box `id` belongs to
    /// and of its content: the positioned box is above them.
    pub(super) fn draw_outlines_below(&mut self, id: BoxId) {
        if self.outlines.is_empty() {
            return;
        }
        let Some(container) = self.tree.containing_block(id) else {
            return;
        };
        let inside = |mut id: BoxId| loop {
            if id == container {
                break true;
            }
            match self.tree.node(id).parent {
                Some(parent) => id = parent,
                None => break false,
            }
        };
        // The content of the box came last, and so did its outlines.
        let below = self.outlines[self.first_inner_outline()..]
            .iter()
            .rev()
            .take_while(|outline| inside(outline.id))
            .count();
        self.draw_outlines(self.outlines.len() - below);
        self.draw_outline_of_clip(container);
    }

    /// Draws the outline of box `id` if it is still pending and the clip of
    /// that box is the innermost one, which does not apply to it: the clip
    /// ends for the outline and starts again.
    pub(super) fn draw_outline_of_clip(&mut self, id: BoxId) {
        let Some(Scope {
            id: clip,
            kind: ScopeKind::Clip(_),
            outlines,
        }) = self.scopes.last()
        else {
            return;
        };
        let own = outlines.wrapping_sub(1);
        let is_pending = |outline: &PendingOutline| outline.id == id;
        if *clip == id && self.outlines.get(own).is_some_and(is_pending) {
            self.outside_clip(id, |painter| painter.draw_outlines(own));
        }
    }

    /// Paints with `paint` outside of the overflow clip of box `id` if that
    /// is the innermost scope: the clip ends before and starts again after.
    pub(super) fn outside_clip(&mut self, id: BoxId, paint: impl FnOnce(&mut Self)) {
        let area = match self.scopes.last() {
            Some(Scope {
                id: clip,
                kind: ScopeKind::Clip(clipped),
                ..
            }) if *clip == id => Some(clipped.area),
            _ => None,
        };
        let Some((bounds, first, last)) = area else {
            return paint(self);
        };
        self.pop_scope();
        paint(self);
        self.push_overflow_clip(id, bounds, first, last);
    }

    /// The row of `cell`, a box painted for box `table`, if that row is a
    /// group with its cells.
    pub(super) fn row_group(&self, table: BoxId, cell: BoxId) -> Option<BoxId> {
        let cell = self.tree.node(cell);
        if cell.is_out_of_flow() || self.tree.node(table).table().is_none() {
            return None;
        }
        cell.parent.filter(|&row| self.tree.node(row).is_group())
    }

    /// Paints the background and borders of `row`, a group with its cells
    /// if it is one; `x` and `y` are the origin of its table.
    pub(super) fn row(&mut self, row: BoxId, x: f32, y: f32) {
        let node = self.tree.node(row);
        let layout = &node.layout;
        let bounds = Bounds {
            x: x + layout.location.x,
            y: y + layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        };
        self.push_transform(row, bounds);
        if self.tree.shows_frames {
            self.frame(row, bounds, (true, true));
        }
        self.navigate(row, bounds.x, bounds.y, bounds.height);
        self.push_opacity(row, node.style.opacity);
        self.decoration(row, bounds.x, bounds.y, bounds.height, true, true);
    }
}
