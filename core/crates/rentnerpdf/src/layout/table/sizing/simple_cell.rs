//! Direct block layout for the common case of one in-flow text leaf in a
//! cell. Other cells use the generic Taffy block algorithm.

use taffy::{
    AvailableSpace, LayoutPartialTree, Point, Rect, ResolveOrZero, Size,
    style::ExpandedLengthPercentage,
};

use crate::layout::tree::{BoxId, BoxKind, BoxTree};

/// The one-child subset of block layout used by ordinary ledger cells.
pub(super) struct SimpleCell {
    text: BoxId,
    padding: Rect<f32>,
}

impl BoxTree {
    /// Visits the cells and leaves laid out directly by the table algorithm.
    pub(in crate::layout) fn visit_simple_cell_boxes(&self, mut visit: impl FnMut(BoxId)) {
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
                if let Some(text) = SimpleCell::eligible(self, id) {
                    visit(id);
                    visit(text);
                }
            }
        }
    }
}

impl SimpleCell {
    fn eligible(tree: &BoxTree, id: BoxId) -> Option<BoxId> {
        let cell = tree.node(id);
        let &[text] = cell.children.as_slice() else {
            return None;
        };
        let leaf = tree.node(text);
        if !matches!(cell.kind, BoxKind::Container)
            || leaf.text().is_none()
            || !leaf.children.is_empty()
            || !simple_block_style(&cell.style)
            || !simple_block_style(&leaf.style)
            || leaf.style.padding != Rect::zero()
        {
            return None;
        }
        let Rect {
            left,
            right,
            top,
            bottom,
        } = cell.style.padding;
        [left, right, top, bottom]
            .into_iter()
            .all(|padding| {
                matches!(
                    padding.expand(),
                    ExpandedLengthPercentage::Length(value) if value.is_finite() && value >= 0.0
                )
            })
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
        let padding = cell.style.padding.resolve_or_zero(None, |_, _| 0.0);
        Some(Self { text, padding })
    }

    pub(super) fn intrinsic_width(&self, tree: &mut BoxTree, width: AvailableSpace) -> Option<f32> {
        let BoxKind::Text(leaf) = &mut tree.node_mut(self.text).kind else {
            return None;
        };
        let available = Size {
            width,
            height: AvailableSpace::MinContent,
        };
        let width = leaf.measure(Size::NONE, available).width.max(0.0);
        Some(width + self.padding.horizontal_axis_sum())
    }

    fn child_size(&self, tree: &mut BoxTree, width: f32) -> Option<Size<f32>> {
        let BoxKind::Text(leaf) = &mut tree.node_mut(self.text).kind else {
            return None;
        };
        let inset = self.padding.horizontal_axis_sum();
        let width = (width.max(inset) - inset).max(0.0);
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
        let mut layout = taffy::Layout::with_order(0);
        layout.location = Point {
            x: self.padding.left + 0.0,
            y: self.padding.top + 0.0,
        };
        layout.size = size;
        tree.set_unrounded_layout(self.text.into(), &layout);
        true
    }
}

fn simple_block_style(style: &taffy::Style) -> bool {
    let defaults: taffy::Style = taffy::Style::DEFAULT;
    style.display == taffy::Display::Block
        && style.position == taffy::Position::Static
        && style.direction == taffy::Direction::Ltr
        && style.size == defaults.size
        && style.min_size == defaults.min_size
        && style.max_size == defaults.max_size
        && style.box_sizing == defaults.box_sizing
        && style.aspect_ratio.is_none()
        && !style.item_is_table
        && !style.item_is_replaced
        && style.overflow == defaults.overflow
        && style.contain == defaults.contain
        && style.align_content == defaults.align_content
        && style.justify_items == defaults.justify_items
        && style.justify_self.is_none()
        && style.text_align == defaults.text_align
        && style.margin == Rect::zero()
        && style.border == Rect::zero()
}
