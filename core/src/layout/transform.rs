//! Where transformed boxes are drawn. Layout and pagination use the boxes as
//! they are without their transforms; only painting and what points at a
//! place on a page (links, anchors, bookmarks) follow them.
//!
//! A box split over pages is transformed on every page around the origin of
//! its part there, as CSS Fragmentation applies transforms after the breaks.

use super::tree::{BoxId, BoxTree};
use crate::display::Affine as Matrix;
use crate::geometry::{Affine, Rect};
use crate::style::Position;

/// How a box or a part of it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Placement {
    /// Where layout put it.
    Plain,
    Transformed(Matrix),
    /// Without any area left, as with `scale-0`.
    Hidden,
}

impl BoxTree {
    /// The placement of a part of box `id` with the border box
    /// `[x, y, width, height]`.
    #[inline]
    pub(super) fn placement(&self, id: BoxId, border_box: [f32; 4]) -> Placement {
        if self.has_transforms {
            self.transformed_placement(id, border_box)
        } else {
            Placement::Plain
        }
    }

    fn transformed_placement(&self, id: BoxId, border_box: [f32; 4]) -> Placement {
        let Some(transform) = self.node(id).style.transform.as_deref() else {
            return Placement::Plain;
        };
        match transform.matrix(border_box) {
            Some(Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])) => Placement::Plain,
            Some(matrix) => Placement::Transformed(matrix),
            None => Placement::Hidden,
        }
    }

    /// The transform of what is inside of such a part, itself inside of what
    /// `around` transforms.
    pub(super) fn transform_inside(
        &self,
        around: Option<Affine>,
        id: BoxId,
        border_box: [f32; 4],
    ) -> Option<Affine> {
        match self.placement(id, border_box) {
            Placement::Transformed(matrix) => {
                let matrix = Affine::from(matrix);
                Some(around.map_or(matrix, |around| around * matrix))
            }
            Placement::Plain | Placement::Hidden => around,
        }
    }

    /// The row that box `id` is a cell of.
    pub(super) fn row_of_cell(&self, id: BoxId) -> Option<BoxId> {
        let node = self.node(id);
        node.parent
            .filter(|&row| node.style.is_table_part && self.node(row).style.is_table_part)
    }

    /// Whether the absolutely positioned boxes in box `id` are placed in it.
    /// A transform makes a box their containing block; the cells take them
    /// for a table row.
    pub(super) fn contains_positioned(&self, id: BoxId) -> bool {
        let style = &self.node(id).style;
        style.position != Position::Static
            || self.has_transforms
                && (style.transform.is_some()
                    || self
                        .row_of_cell(id)
                        .is_some_and(|row| self.node(row).style.transform.is_some()))
    }
}

/// The rectangle `[x, y, width, height]` around a transformed one.
pub(super) fn bounding_box(matrix: Affine, [x, y, width, height]: [f32; 4]) -> [f32; 4] {
    let [x, y, width, height] = [x, y, width, height].map(f64::from);
    let bounds = matrix.transform_rect_bbox(Rect::new(x, y, x + width, y + height));
    [bounds.x0, bounds.y0, bounds.width(), bounds.height()].map(|value| value as f32)
}
