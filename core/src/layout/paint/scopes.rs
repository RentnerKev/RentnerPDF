//! What spans several boxes: overflow clips, opacity groups and the outlines
//! that wait for the end of either.

use super::shapes::{Borders, Bounds, Radii};
use super::{Painter, shapes};
use crate::display::{ArtifactKind, DisplayItem, Mark, VectorPath};
use crate::layout::paginate::{Fragment, FragmentKind};
use crate::layout::tree::BoxId;

/// An open overflow clip or opacity group.
pub(super) struct Scope {
    pub(super) id: BoxId,
    /// `None` for an opacity group.
    pub(super) clip: Option<OverflowClip>,
    /// How many outlines were pending before it: those after are inside.
    pub(super) outlines: usize,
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
            if fragment.is_some_and(|fragment| self.is_inside(scope.id, fragment)) {
                break;
            }
            self.pop_scope();
        }
    }

    /// Whether `fragment` is content of box `outer`: its lines, or a
    /// fragment of a descendant. An absolutely positioned box is inside the
    /// boxes around its containing block, as CSS clips it.
    fn is_inside(&self, outer: BoxId, fragment: &Fragment) -> bool {
        let tree = self.tree;
        let mut current = match fragment.kind {
            FragmentKind::Lines { .. } => Some(fragment.node),
            FragmentKind::Positioned => self.containing_block(fragment.node),
            FragmentKind::Box { .. }
            | FragmentKind::Atomic { .. }
            | FragmentKind::Totals { .. } => tree.node(fragment.node).parent,
        };
        while let Some(id) = current {
            if id == outer {
                return true;
            }
            current = tree.node(id).parent;
        }
        false
    }

    /// The box absolutely positioned box `id` is hoisted to: the closest one
    /// around it that such boxes are hoisted to at all, since a box always
    /// takes over every one inside it. Its style does not tell: table rows
    /// can be `relative` and never take any.
    fn containing_block(&self, id: BoxId) -> Option<BoxId> {
        let tree = self.tree;
        let mut current = tree.node(id).parent;
        while let Some(ancestor) = current {
            let node = tree.node(ancestor);
            if !node.hoisted().is_empty() {
                debug_assert!(node.hoisted().contains(&id));
                return Some(ancestor);
            }
            current = node.parent;
        }
        None
    }

    /// The opacity of box `id` when it is painted. An absolutely positioned
    /// box is outside of the groups between it and its containing block and
    /// takes their opacities along.
    pub(super) fn opacity(&self, id: BoxId) -> f32 {
        let node = self.tree.node(id);
        let mut opacity = node.style.opacity;
        if node.is_out_of_flow() {
            let mut current = node.parent;
            while let Some(ancestor) = current {
                let node = self.tree.node(ancestor);
                // The containing block, see `containing_block`.
                if !node.hoisted().is_empty() {
                    break;
                }
                opacity *= node.style.opacity;
                current = node.parent;
            }
        }
        opacity
    }

    /// Starts the group of box `id` if it has an `opacity` below 1.
    pub(super) fn push_opacity(&mut self, id: BoxId, opacity: f32) -> bool {
        if opacity >= 1.0 {
            return false;
        }
        self.items.push(DisplayItem::PushOpacity(opacity));
        self.scopes.push(Scope {
            id,
            clip: None,
            outlines: self.outlines.len(),
        });
        true
    }

    /// The corner radii of a fragment of box `id` `height` tall.
    pub(super) fn radii(&self, id: BoxId, first: bool, last: bool, height: f32) -> Radii {
        let node = self.tree.node(id);
        let Some(decoration) = node
            .decoration
            .as_deref()
            .filter(|decoration| decoration.has_radius())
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
    ) -> bool {
        let node = self.tree.node(id);
        let overflow = node.style.overflow;
        if overflow == crate::style::Overflow::Visible {
            return false;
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
        self.items.push(DisplayItem::PushClip(path));
        self.scopes.push(Scope {
            id,
            clip: Some(OverflowClip {
                bounds: padding_box,
                area: (bounds, first, last),
            }),
            outlines: self.outlines.len(),
        });
        true
    }

    /// Ends the innermost clip or group, after the outlines inside of it.
    pub(super) fn pop_scope(&mut self) {
        self.draw_outlines(0);
        match self.scopes.pop() {
            Some(Scope { clip: Some(_), .. }) => self.items.push(DisplayItem::PopClip),
            Some(Scope { clip: None, .. }) => self.end_group(),
            None => {}
        }
    }

    /// Ends the items of the innermost opacity group; a group without items
    /// leaves nothing behind.
    pub(super) fn end_group(&mut self) {
        if !matches!(self.items.last(), Some(DisplayItem::PushOpacity(_))) {
            self.items.push(DisplayItem::PopOpacity);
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

    /// The index of the first pending outline inside the innermost clip or
    /// group.
    fn first_inner_outline(&self) -> usize {
        let first = self.scopes.last().map_or(0, |scope| scope.outlines);
        first.min(self.outlines.len())
    }

    /// Draws the pending outlines from index `from` on that are inside the
    /// innermost clip or group.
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
        let Some(container) = self.containing_block(id) else {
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
        let Some(&Scope {
            id: clip,
            clip:
                Some(OverflowClip {
                    area: (bounds, first, last),
                    ..
                }),
            outlines,
        }) = self.scopes.last()
        else {
            return;
        };
        let own = outlines.wrapping_sub(1);
        if clip != id
            || self
                .outlines
                .get(own)
                .is_none_or(|outline| outline.id != id)
        {
            return;
        }
        self.pop_scope();
        self.draw_outlines(own);
        self.push_overflow_clip(id, bounds, first, last);
    }

    /// The row of `cell`, a box painted for box `table`, if that row is a
    /// group with its cells.
    pub(super) fn row_with_opacity(&self, table: BoxId, cell: BoxId) -> Option<BoxId> {
        let cell = self.tree.node(cell);
        if cell.is_out_of_flow() || self.tree.node(table).table().is_none() {
            return None;
        }
        cell.parent.filter(|&row| self.tree.node(row).has_opacity())
    }

    /// Starts the group of `row` with its background and borders; `x` and
    /// `y` are the origin of its table.
    pub(super) fn push_row_group(&mut self, row: BoxId, x: f32, y: f32) {
        let node = self.tree.node(row);
        let layout = &node.layout;
        self.push_opacity(row, node.style.opacity);
        self.decoration(
            row,
            x + layout.location.x,
            y + layout.location.y,
            layout.size.height,
            true,
            true,
        );
    }
}
