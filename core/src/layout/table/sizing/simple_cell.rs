//! Direct block layout for the common case of one in-flow text leaf in a
//! cell. Other cells use the generic block algorithm.

use std::rc::Rc;

use crate::hash::FxHashMap;
use crate::layout::box_style::{BoxStyle, Dimension, Display};
use crate::layout::geometry::{AvailableSpace, Layout, Point, Rect, Size};
use crate::style::{Direction, Overflow, Position};

use crate::layout::tree::{BoxId, BoxKind, BoxTree};

/// The one-child subset of block layout used by ordinary ledger cells.
pub(super) struct SimpleCell {
    text: BoxId,
    padding: Rect<f32>,
}

impl BoxTree {
    /// Visits the cells and leaves laid out directly by the table algorithm.
    pub(in crate::layout) fn visit_simple_cell_boxes(&self, mut visit: impl FnMut(BoxId)) {
        let mut styles = SimpleStyles::default();
        for node in &self.nodes {
            let Some(table) = node.table() else {
                continue;
            };
            let regular = table.cells.iter().map(|cell| cell.id);
            let generated = table.totals.iter().flat_map(|totals| {
                [&totals.carried, &totals.brought]
                    .into_iter()
                    .flat_map(|row| row.cells.iter().map(|cell| cell.id))
            });
            for id in regular.chain(generated) {
                if let Some(text) = SimpleCell::eligible(self, id, &mut styles) {
                    visit(id);
                    visit(text);
                }
            }
        }
    }
}

/// Whether the styles of a cell and of its text, by address, allow the direct
/// layout. The cells of a table share a few of them.
type SimpleStyles = FxHashMap<(*const BoxStyle, *const BoxStyle), bool>;

impl SimpleCell {
    fn eligible(tree: &BoxTree, id: BoxId, styles: &mut SimpleStyles) -> Option<BoxId> {
        let cell = tree.node(id);
        let &[text] = cell.children.as_slice() else {
            return None;
        };
        let leaf = tree.node(text);
        if !matches!(cell.kind, BoxKind::Container) || !leaf.is_text() || !leaf.children.is_empty()
        {
            return None;
        }
        styles
            .entry((Rc::as_ptr(&cell.style), Rc::as_ptr(&leaf.style)))
            .or_insert_with(|| are_simple(&cell.style, &leaf.style))
            .then_some(text)
    }

    pub(super) fn get(tree: &BoxTree, id: BoxId) -> Option<Self> {
        if !tree.caches.is_skipped(id.index()) {
            return None;
        }
        // Eligibility is evaluated when caches are created. These styles
        // and child lists are fixed for the duration of a layout pass.
        let cell = tree.node(id);
        let &text = cell.children.first()?;
        let padding = cell.style.padding.non_negative(None);
        Some(Self { text, padding })
    }

    pub(super) fn intrinsic_width(&self, tree: &BoxTree, width: AvailableSpace) -> Option<f32> {
        let leaf = tree.text(self.text)?;
        // A column width query needs no line breaking or measured height.
        let width = leaf.width_at(None, width).max(0.0);
        Some(width + self.padding.horizontal_axis_sum())
    }

    fn child_size(&self, tree: &mut BoxTree, width: f32) -> Option<Size<f32>> {
        let index = tree.node(self.text).text_index()?;
        let leaf = &mut tree.texts[index as usize];
        let inset = self.padding.horizontal_axis_sum();
        let width = (width.max(inset) - inset).max(0.0);
        tree.caches.charge(|| leaf.line_work(width));
        let size = leaf.measure(
            Size {
                width: Some(width),
                height: None,
            },
            Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::MaxContent,
            },
        );
        Some(Size {
            width,
            height: size.height.max(0.0),
        })
    }

    pub(super) fn height(&self, tree: &mut BoxTree, width: f32) -> Option<f32> {
        let size = self.child_size(tree, width)?;
        Some(
            ((self.padding.top + size.height) + self.padding.bottom)
                .max(self.padding.vertical_axis_sum()),
        )
    }

    pub(super) fn place_text(&self, tree: &mut BoxTree, width: f32) -> bool {
        let Some(size) = self.child_size(tree, width) else {
            return false;
        };
        tree.node_mut(self.text).layout = Layout {
            location: Point {
                x: self.padding.left + 0.0,
                y: self.padding.top + 0.0,
            },
            size,
            ..Layout::default()
        };
        true
    }
}

fn are_simple(cell: &BoxStyle, text: &BoxStyle) -> bool {
    let Rect {
        left,
        right,
        top,
        bottom,
    } = cell.padding;
    simple_block_style(cell)
        && simple_block_style(text)
        && text.padding == Rect::all(Dimension::ZERO)
        && [left, right, top, bottom].into_iter().all(|padding| {
            matches!(
                padding,
                Dimension::Length { points: value, fraction: 0.0 } if value.is_finite() && value >= 0.0
            )
        })
}

fn simple_block_style(style: &BoxStyle) -> bool {
    style.display == Display::Block
        && style.position == Position::Static
        && style.direction == Direction::Ltr
        && style.size == Size::default()
        && style.min_size == Size::default()
        && style.max_size == Size::default()
        && style.aspect_ratio.is_none()
        && style.overflow == Overflow::Visible
        && style.margin == Rect::all(Dimension::ZERO)
        && style.border == Rect::all(Dimension::ZERO)
}
