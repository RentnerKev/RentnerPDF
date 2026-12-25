//! Measuring and placing the boxes of cells and rows.

use super::simple_cell::SimpleCell;
use crate::layout::box_style::Display;
use crate::layout::geometry::{
    AvailableSpace, Candidate, LayoutInput, LayoutOutput, OwnSizes, Point, RequestedAxis, RunMode,
    Size,
};
use crate::layout::tree::{BoxId, BoxTree};

/// Lays out or measures a cell using its cached box measurements.
fn child_layout(
    tree: &mut BoxTree,
    id: BoxId,
    run_mode: RunMode,
    axis: RequestedAxis,
    known_dimensions: Size<Option<f32>>,
    parent_size: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
) -> LayoutOutput {
    tree.compute_child_layout(
        id,
        LayoutInput {
            run_mode,
            axis,
            known_dimensions,
            parent_size,
            available_space,
            own_sizes: OwnSizes::All,
            collapse: false,
        },
    )
}

/// The border-box width of a cell for an intrinsic sizing mode.
pub(super) fn measure_width(tree: &mut BoxTree, id: BoxId, mode: AvailableSpace) -> f32 {
    if let Some(width) = SimpleCell::get(tree, id).and_then(|cell| cell.intrinsic_width(tree, mode))
    {
        return width;
    }
    let available = Size {
        width: mode,
        height: AvailableSpace::MaxContent,
    };
    let output = child_layout(
        tree,
        id,
        RunMode::ComputeSize,
        RequestedAxis::Horizontal,
        Size::NONE,
        Size::NONE,
        available,
    );
    output.size.width
}

/// The border-box height of a cell at `width`.
pub(super) fn measure_height(
    tree: &mut BoxTree,
    id: BoxId,
    width: f32,
    parent_size: Size<Option<f32>>,
) -> f32 {
    if let Some(height) = SimpleCell::get(tree, id).and_then(|cell| cell.height(tree, width)) {
        return height;
    }
    let known = Size {
        width: Some(width),
        height: None,
    };
    let available = Size {
        width: AvailableSpace::Definite(width),
        height: AvailableSpace::MaxContent,
    };
    let output = child_layout(
        tree,
        id,
        RunMode::ComputeSize,
        RequestedAxis::Vertical,
        known,
        parent_size,
        available,
    );
    output.size.height
}

/// A row's top and bottom padding plus border, and its specified minimum
/// height (`h-*`, `min-h-*`).
pub(super) fn row_box(tree: &BoxTree, id: BoxId, content_width: f32) -> (f32, f32, f32) {
    let style = &tree.node(id).style;
    let basis = Some(content_width);
    let padding = style.padding.non_negative(basis);
    let border = style.border.non_negative(basis);
    let parent = Size {
        width: basis,
        height: None,
    };
    let minimum = style
        .size
        .height
        .resolve(parent.height)
        .unwrap_or(0.0)
        .max(style.min_size.height.resolve(parent.height).unwrap_or(0.0));
    (
        padding.top + border.top,
        padding.bottom + border.bottom,
        minimum,
    )
}

/// Stores the layout of a row (or a box placed like one) with its padding
/// and borders, so painting finds them.
pub(super) fn set_layout(
    tree: &mut BoxTree,
    id: BoxId,
    x: f32,
    y: f32,
    size: Size<f32>,
    basis: f32,
) {
    let style = &tree.node(id).style;
    let padding = style.padding.non_negative(Some(basis));
    let border = style.border.non_negative(Some(basis));
    tree.node_mut(id).layout = crate::layout::geometry::Layout {
        location: Point { x, y },
        size,
        border,
        padding,
        ..Default::default()
    };
}

pub(super) struct CellLayout {
    pub(super) position: Point,
    pub(super) size: Size<f32>,
    pub(super) natural_height: f32,
    pub(super) align: f32,
}

/// Lays out a cell at its final size and records where its content sits;
/// returns the absolutely positioned boxes inside whose containing block
/// is outside the cell, relative to the cell.
pub(super) fn place_cell(
    tree: &mut BoxTree,
    id: BoxId,
    parent_size: Size<Option<f32>>,
    cell: CellLayout,
) -> Vec<Candidate> {
    let CellLayout {
        position: Point { x, y },
        size,
        natural_height,
        align,
    } = cell;
    let candidates =
        if SimpleCell::get(tree, id).is_some_and(|cell| cell.place_text(tree, size.width)) {
            Vec::new()
        } else {
            child_layout(
                tree,
                id,
                RunMode::PerformLayout,
                RequestedAxis::Both,
                size.map(Some),
                parent_size,
                size.map(AvailableSpace::Definite),
            )
            .oof_candidates
        };
    set_layout(tree, id, x, y, size, parent_size.width.unwrap_or(0.0));
    let node = tree.node_mut(id);
    // Flex and grid cells align their items themselves.
    let block = !matches!(node.style.display, Display::Flex | Display::Grid);
    node.content_offset = if block {
        ((size.height - natural_height) * align).max(0.0)
    } else {
        0.0
    };
    candidates
}
