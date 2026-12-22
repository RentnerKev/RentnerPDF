//! The table algorithm: column widths from the column descriptions and
//! the cells' min-content and max-content widths, row heights from the
//! cells laid out at their column widths. It runs as a custom layout mode
//! on the box tree, so tables size like any other box in
//! block, flex and grid containers.
//!
//! Columns:
//!
//! - Every column is at least as wide as the min-content width of its
//!   cells (its longest word); a cell spanning several columns widens them
//!   in proportion to their max-content widths.
//! - A length (or percentage of the table's content width) is used as
//!   given, `min-content` and `max-content` take the cells' widths.
//! - `auto` columns grow from their min-content towards their max-content
//!   width with the free space; `fr` columns share what remains, as in CSS
//!   grid. Without `fr` columns, `auto` columns also take the rest.
//! - The table fills its container's width (like a block box) unless its
//!   style sets a width; columns that need more overflow it.
//!
//! Rows are as tall as their tallest cell; a cell spanning several rows
//! adds what it needs beyond them to its last row. A row's vertical padding
//! and borders add to its height; `gap-y` separates rows and `gap-x`
//! columns. Cells are stretched to their rows, and their content sits at
//! the top, middle (default) or bottom of the free space. Hidden rows take
//! no space, and spans across them end with the last visible row.

mod simple_cell;

use crate::layout::box_style::Display;
use crate::layout::geometry::{
    AvailableSpace, Candidate, LayoutInput, LayoutOutput, OwnSizes, Point, Rect, RequestedAxis,
    RunMode, Size, clamp_size, translate,
};
use crate::style::Direction;

use simple_cell::SimpleCell;

use super::TableBox;
use crate::layout::tree::{BoxId, BoxKind, BoxTree};
use crate::style::ColumnWidth;
use crate::table::CellPlace;

/// Measures or places a table on the box tree; `min_size` and `max_size`
/// are the resolved limits of its style.
pub(in crate::layout) fn compute_table_layout(
    tree: &mut BoxTree,
    id: BoxId,
    inputs: LayoutInput,
    min_size: Size<Option<f32>>,
    max_size: Size<Option<f32>>,
) -> LayoutOutput {
    // The table's structure moves out while its cells are laid out, so the
    // tree can be borrowed mutably; nothing below reads this table's kind.
    let kind = std::mem::replace(&mut tree.node_mut(id).kind, BoxKind::Container);
    let BoxKind::Table(mut table) = kind else {
        tree.node_mut(id).kind = kind;
        return LayoutOutput::default();
    };
    // Cells that hold one text are not measured as boxes of their own.
    tree.caches.charge(|| table.cells.len());
    let layout = Layout::new(tree, id, inputs, min_size, max_size);
    let output = layout.run(tree, &mut table, inputs);
    tree.node_mut(id).kind = BoxKind::Table(table);
    output
}

/// How a column takes space.
#[derive(Debug, Clone, Copy)]
enum Sizing {
    Fixed(f32),
    Auto,
    Fr(f32),
}

/// One cell to size: a table cell or a generated running-total cell.
#[derive(Debug, Clone, Copy)]
struct Item {
    id: BoxId,
    col: usize,
    col_span: usize,
}

/// The table's resolved box properties and its cells' intrinsic widths.
struct Layout {
    padding: Rect<f32>,
    border: Rect<f32>,
    size: Size<Option<f32>>,
    min_size: Size<Option<f32>>,
    max_size: Size<Option<f32>>,
    column_gap: f32,
    row_gap: f32,
    font_size: f32,
    /// `dir="rtl"`: the first column is the rightmost.
    rtl: bool,
}

impl Layout {
    fn new(
        tree: &BoxTree,
        id: BoxId,
        inputs: LayoutInput,
        min_size: Size<Option<f32>>,
        max_size: Size<Option<f32>>,
    ) -> Self {
        let node = tree.node(id);
        let style = &node.style;
        let parent_width = inputs.parent_size.width;
        let padding = style.padding.non_negative(parent_width);
        let border = style.border.non_negative(parent_width);
        Self {
            padding,
            border,
            size: Size {
                width: (inputs.own_sizes == OwnSizes::All)
                    .then(|| style.size.width.resolve(parent_width))
                    .flatten(),
                height: style.size.height.resolve(inputs.parent_size.height),
            },
            min_size,
            max_size,
            column_gap: style
                .gap
                .width
                .resolve(parent_width)
                .unwrap_or(0.0)
                .max(0.0),
            row_gap: style
                .gap
                .height
                .resolve(parent_width)
                .unwrap_or(0.0)
                .max(0.0),
            font_size: node.font_size,
            rtl: style.direction == Direction::Rtl,
        }
    }

    fn insets(&self) -> Rect<f32> {
        self.padding + self.border
    }

    fn run(&self, tree: &mut BoxTree, table: &mut TableBox, inputs: LayoutInput) -> LayoutOutput {
        let insets = self.insets();
        let horizontal = insets.left + insets.right;
        // Hidden rows take no height, gap or column width, like other
        // hidden boxes; their cells are not laid out.
        let hidden: Vec<bool> = if table.has_hidden_rows {
            table
                .rows
                .iter()
                .map(|row| tree.node(row.id).is_hidden())
                .collect()
        } else {
            Vec::new()
        };
        let row_hidden = |row: usize| hidden.get(row).copied().unwrap_or(false);
        let columns = table.columns.len();
        let gaps = |span: usize| self.column_gap * span.saturating_sub(1) as f32;
        let outer_width = inputs.known_dimensions.width.or(self.size.width);
        let definite = outer_width.is_some()
            || matches!(inputs.available_space.width, AvailableSpace::Definite(_));
        // Truncated cells let their columns shrink, unless the content asks
        // for its own width.
        let minimum = if inputs.known_dimensions.width.is_none()
            && inputs.available_space.width == AvailableSpace::MinContent
        {
            AvailableSpace::MinContent
        } else {
            AvailableSpace::CutContent
        };
        let (col_min, col_max) = intrinsic_widths(tree, table, &hidden, gaps, definite, minimum);

        let sizing_for = |content_width: Option<f32>| -> Vec<Sizing> {
            table
                .columns
                .iter()
                .enumerate()
                .map(|(col, width)| match *width {
                    ColumnWidth::Auto => Sizing::Auto,
                    ColumnWidth::Fr(fr) => Sizing::Fr(fr),
                    ColumnWidth::MinContent => Sizing::Fixed(col_min[col]),
                    ColumnWidth::MaxContent => Sizing::Fixed(col_max[col]),
                    // Percentages of an unknown width behave as `auto`, as in CSS.
                    ColumnWidth::Length(length)
                        if length.percent != 0.0 && content_width.is_none() =>
                    {
                        Sizing::Auto
                    }
                    ColumnWidth::Length(length) => {
                        let points = length.resolve(content_width.unwrap_or(0.0), self.font_size);
                        Sizing::Fixed(points.max(col_min[col]))
                    }
                })
                .collect()
        };
        let all_gaps = gaps(columns);
        let intrinsic = |maximum: bool| -> f32 {
            let sizing = sizing_for(None);
            let mut total = all_gaps;
            let mut fr_unit: f32 = 0.0;
            for (col, sizing) in sizing.iter().enumerate() {
                match *sizing {
                    Sizing::Fixed(width) => total += width,
                    Sizing::Auto => total += if maximum { col_max[col] } else { col_min[col] },
                    Sizing::Fr(fr) if maximum && fr > 0.0 => {
                        fr_unit = fr_unit.max(col_max[col] / fr)
                    }
                    Sizing::Fr(_) => total += col_min[col],
                }
            }
            if maximum {
                for (col, sizing) in sizing.iter().enumerate() {
                    if let Sizing::Fr(fr) = *sizing
                        && fr > 0.0
                    {
                        total += (fr * fr_unit).max(col_min[col]);
                    }
                }
            }
            total
        };

        // The content width: given, or the space available (a block box
        // fills it), or the table's intrinsic width when measured.
        let min_content = intrinsic(false);
        let content_width = match outer_width {
            Some(width) => width - horizontal,
            None => match inputs.available_space.width {
                AvailableSpace::MinContent | AvailableSpace::CutContent => min_content,
                AvailableSpace::MaxContent => intrinsic(true),
                AvailableSpace::Definite(available) => (available - horizontal).max(min_content),
            },
        };
        let content_width = clamp_size(
            content_width + horizontal,
            self.min_size.width,
            self.max_size.width,
            horizontal,
        ) - horizontal;
        let widths = distribute(
            &sizing_for(Some(content_width)),
            &col_min,
            &col_max,
            content_width - all_gaps,
        );
        let mut offsets = Vec::with_capacity(columns);
        let mut x = insets.left;
        for width in &widths {
            offsets.push(x);
            x += width + self.column_gap;
        }
        let span_width = |col: usize, span: usize| -> f32 {
            widths
                .get(col..col + span)
                .map_or(0.0, |spanned| spanned.iter().sum())
                + gaps(span)
        };
        // A cell's left edge relative to its row's content box; right to
        // left, columns run from the right edge.
        let cell_x = |col: usize, span: usize| -> f32 {
            let x = offsets.get(col).copied().unwrap_or(insets.left) - insets.left;
            if self.rtl {
                content_width - x - span_width(col, span)
            } else {
                x
            }
        };
        let parent_size = Size {
            width: Some(content_width),
            height: None,
        };

        // Rows: vertical insets, specified minimum heights and cell heights.
        let row_count = table.rows.len();
        let mut row_top_inset = vec![0.0; row_count];
        let mut row_bottom_inset = vec![0.0; row_count];
        let mut row_inner = vec![0.0_f32; row_count];
        for (index, row) in table.rows.iter().enumerate() {
            if row_hidden(index) {
                continue;
            }
            let (top, bottom, minimum) = row_box(tree, row.id, content_width);
            row_top_inset[index] = top;
            row_bottom_inset[index] = bottom;
            row_inner[index] = (minimum - top - bottom).max(0.0);
        }
        // The last row a cell spans, without hidden rows at the end.
        let last_row = |place: CellPlace| {
            if place.row_span == 1 {
                return place.row.min(row_count.saturating_sub(1));
            }
            let end = (place.row + place.row_span).min(row_count);
            if hidden.is_empty() {
                end.saturating_sub(1)
            } else {
                (place.row..end)
                    .rfind(|&row| !row_hidden(row))
                    .unwrap_or(end.saturating_sub(1))
            }
        };
        // Between two visible rows: the first's bottom edges, the gap and
        // the second's top edges.
        let between = |row: usize| {
            let gap = if row_hidden(row + 1) {
                0.0
            } else {
                self.row_gap
            };
            row_bottom_inset[row] + gap + row_top_inset[row + 1]
        };
        let mut natural = vec![0.0_f32; table.cells.len()];
        let mut spanning = Vec::new();
        for (index, cell) in table.cells.iter().enumerate() {
            if row_hidden(cell.place.row) {
                continue;
            }
            let width = span_width(cell.place.col, cell.place.col_span);
            let height = measure_height(tree, cell.id, width, parent_size);
            natural[index] = height;
            if cell.place.row_span == 1 {
                if let Some(inner) = row_inner.get_mut(cell.place.row) {
                    *inner = inner.max(height);
                }
            } else {
                spanning.push(index);
            }
        }
        spanning.sort_by_key(|&index| table.cells[index].place.row_span);
        for index in spanning {
            let place = table.cells[index].place;
            let last = last_row(place);
            let spanned: f32 = (place.row..=last).map(|row| row_inner[row]).sum::<f32>()
                + (place.row..last).map(between).sum::<f32>();
            if let Some(inner) = row_inner.get_mut(last) {
                *inner += (natural[index] - spanned).max(0.0);
            }
        }
        let mut row_tops = Vec::with_capacity(row_count);
        let mut y = insets.top;
        let mut shown = false;
        for index in 0..row_count {
            // A hidden row sits where the row above it ends.
            if !row_hidden(index) {
                if shown {
                    y += self.row_gap;
                }
                shown = true;
            }
            row_tops.push(y);
            y += row_top_inset[index] + row_inner[index] + row_bottom_inset[index];
        }
        let content_height = y - insets.top;
        let row_height =
            |index: usize| row_top_inset[index] + row_inner[index] + row_bottom_inset[index];

        let mut height = content_height + insets.top + insets.bottom;
        if let Some(specified) = self.size.height {
            height = height.max(specified);
        }
        height = height.max(self.min_size.height.unwrap_or(0.0));
        let size = Size {
            width: content_width + horizontal,
            height: inputs.known_dimensions.height.unwrap_or(height),
        };
        if inputs.run_mode != RunMode::PerformLayout {
            return LayoutOutput::from_outer_size(size);
        }

        // Final layout: rows relative to the table, cells relative to their row.
        table.row_gap = self.row_gap;
        // Absolutely positioned boxes in cells that are no containing block
        // themselves, relative to the table.
        let mut candidates = Vec::new();
        for (index, row) in table.rows.iter().enumerate() {
            set_layout(
                tree,
                row.id,
                insets.left,
                row_tops[index],
                Size {
                    width: content_width,
                    height: row_height(index),
                },
                content_width,
            );
        }
        for (index, cell) in table.cells.iter().enumerate() {
            let place = cell.place;
            if row_hidden(place.row) {
                continue;
            }
            let last = last_row(place);
            let (Some(&first_top), Some(&last_top)) = (row_tops.get(place.row), row_tops.get(last))
            else {
                continue;
            };
            let top = first_top + row_top_inset[place.row];
            let bottom = last_top + row_height(last) - row_bottom_inset[last];
            let cell_size = Size {
                width: span_width(place.col, place.col_span),
                height: (bottom - top).max(natural[index]),
            };
            let x = cell_x(place.col, place.col_span);
            let mut unclaimed = place_cell(
                tree,
                cell.id,
                parent_size,
                CellLayout {
                    position: Point {
                        x,
                        y: row_top_inset[place.row],
                    },
                    size: cell_size,
                    natural_height: natural[index],
                    align: cell.align,
                },
            );
            if !unclaimed.is_empty() {
                let offset = tree.node(cell.id).content_offset;
                translate(
                    &mut unclaimed,
                    Point {
                        x: insets.left + x,
                        y: first_top + row_top_inset[place.row] + offset,
                    },
                );
                candidates.append(&mut unclaimed);
            }
        }
        if let Some(totals) = &table.totals {
            for row in [&totals.carried, &totals.brought] {
                let (top_inset, bottom_inset, minimum) = row_box(tree, row.id, content_width);
                let sizes: Vec<(f32, f32)> = row
                    .cells
                    .iter()
                    .map(|cell| {
                        let width = span_width(cell.col, cell.col_span);
                        (width, measure_height(tree, cell.id, width, parent_size))
                    })
                    .collect();
                let inner = sizes
                    .iter()
                    .map(|&(_, height)| height)
                    .fold((minimum - top_inset - bottom_inset).max(0.0), f32::max);
                set_layout(
                    tree,
                    row.id,
                    insets.left,
                    0.0,
                    Size {
                        width: content_width,
                        height: top_inset + inner + bottom_inset,
                    },
                    content_width,
                );
                for (cell, &(width, natural)) in row.cells.iter().zip(&sizes) {
                    let x = cell_x(cell.col, cell.col_span);
                    let cell_size = Size {
                        width,
                        height: inner,
                    };
                    // Generated cells hold one text: nothing to position.
                    place_cell(
                        tree,
                        cell.id,
                        parent_size,
                        CellLayout {
                            position: Point { x, y: top_inset },
                            size: cell_size,
                            natural_height: natural,
                            align: cell.align,
                        },
                    );
                }
            }
        }
        let mut output = LayoutOutput::from_outer_size(size);
        output.oof_candidates = candidates;
        output
    }
}

/// The min-content and max-content width of each column: single-column
/// cells first, then spanning cells from the narrowest span, which widen
/// their columns in proportion to the columns' max-content widths
/// (preferring columns without a fixed width).
fn intrinsic_widths(
    tree: &mut BoxTree,
    table: &TableBox,
    hidden: &[bool],
    gaps: impl Fn(usize) -> f32,
    definite: bool,
    minimum: AvailableSpace,
) -> (Vec<f32>, Vec<f32>) {
    let widths = &table.columns;
    let columns = widths.len();
    let row_hidden = |row: usize| hidden.get(row).copied().unwrap_or(false);
    let mut measure_max: Vec<_> = widths
        .iter()
        .map(|width| !definite || !matches!(width, ColumnWidth::Length(_) | ColumnWidth::Fr(_)))
        .collect();
    if definite {
        for cell in &table.cells {
            if cell.place.col_span > 1 && !row_hidden(cell.place.row) {
                // Max-content widths weight min-content growth across a span.
                let end = cell
                    .place
                    .col
                    .saturating_add(cell.place.col_span)
                    .min(columns);
                if let Some(spanned) = measure_max.get_mut(cell.place.col..end) {
                    spanned.fill(true);
                }
            }
        }
        if let Some(totals) = &table.totals {
            for row in [&totals.carried, &totals.brought] {
                for cell in &row.cells {
                    if cell.col_span > 1 {
                        let end = cell.col.saturating_add(cell.col_span).min(columns);
                        if let Some(spanned) = measure_max.get_mut(cell.col..end) {
                            spanned.fill(true);
                        }
                    }
                }
            }
        }
    }
    let mut col_min = vec![0.0_f32; columns];
    let mut col_max = vec![0.0_f32; columns];
    let mut spanning = Vec::new();
    let mut measure_item = |tree: &mut BoxTree, item: Item| {
        if item.col >= columns {
            return;
        }
        let spanned = widths.get(item.col..).unwrap_or_default();
        let minimum = if spanned
            .iter()
            .take(item.col_span)
            .all(|width| *width == ColumnWidth::MinContent)
        {
            AvailableSpace::MinContent
        } else {
            minimum
        };
        let min = measure_width(tree, item.id, minimum);
        let max = if measure_max[item.col] {
            measure_width(tree, item.id, AvailableSpace::MaxContent).max(min)
        } else {
            min
        };
        if item.col_span == 1 {
            col_min[item.col] = col_min[item.col].max(min);
            col_max[item.col] = col_max[item.col].max(max);
        } else {
            spanning.push((item, min, max));
        }
    };
    for cell in &table.cells {
        if row_hidden(cell.place.row) {
            continue;
        }
        measure_item(
            tree,
            Item {
                id: cell.id,
                col: cell.place.col,
                col_span: cell.place.col_span,
            },
        );
    }
    if let Some(totals) = &table.totals {
        for row in [&totals.carried, &totals.brought] {
            for cell in &row.cells {
                measure_item(
                    tree,
                    Item {
                        id: cell.id,
                        col: cell.col,
                        col_span: cell.col_span,
                    },
                );
            }
        }
    }
    spanning.sort_by_key(|(item, _, _)| item.col_span);
    for (item, min, max) in spanning {
        let end = (item.col + item.col_span).min(columns);
        let range = item.col..end;
        let gap = gaps(end - item.col);
        let flexible: Vec<usize> = range
            .clone()
            .filter(|&col| !matches!(widths.get(col), Some(ColumnWidth::Length(_))))
            .collect();
        let targets: Vec<usize> = if flexible.is_empty() {
            range.collect()
        } else {
            flexible
        };
        let weights: Vec<f32> = targets.iter().map(|&col| col_max[col]).collect();
        grow(&mut col_min, &targets, &weights, min - gap, item.col..end);
        grow(&mut col_max, &targets, &weights, max - gap, item.col..end);
    }
    for (max, min) in col_max.iter_mut().zip(&col_min) {
        *max = max.max(*min);
    }
    (col_min, col_max)
}

/// Grows `targets` so `values[span]` sums to at least `needed`, in
/// proportion to `weights` (evenly if they are all zero).
fn grow(
    values: &mut [f32],
    targets: &[usize],
    weights: &[f32],
    needed: f32,
    span: std::ops::Range<usize>,
) {
    let current: f32 = values.get(span).map_or(0.0, |spanned| spanned.iter().sum());
    let extra = needed - current;
    if extra <= 0.0 || targets.is_empty() {
        return;
    }
    let total: f32 = weights.iter().sum();
    for (&col, &weight) in targets.iter().zip(weights) {
        let share = if total > 0.0 {
            weight / total
        } else {
            1.0 / targets.len() as f32
        };
        if let Some(value) = values.get_mut(col) {
            *value += extra * share;
        }
    }
}

/// Column widths for `available` points (the content width without gaps).
fn distribute(sizing: &[Sizing], col_min: &[f32], col_max: &[f32], available: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = sizing
        .iter()
        .enumerate()
        .map(|(col, sizing)| match *sizing {
            Sizing::Fixed(width) => width,
            Sizing::Auto | Sizing::Fr(_) => col_min[col],
        })
        .collect();
    let used = |widths: &[f32]| widths.iter().sum::<f32>();
    // `auto` columns grow towards their max-content widths.
    let mut free = available - used(&widths);
    if free > 0.0 {
        let growable: f32 = sizing
            .iter()
            .enumerate()
            .filter(|(_, sizing)| matches!(sizing, Sizing::Auto))
            .map(|(col, _)| col_max[col] - col_min[col])
            .sum();
        if growable > 0.0 {
            let grow = free.min(growable);
            for (col, sizing) in sizing.iter().enumerate() {
                if matches!(sizing, Sizing::Auto) {
                    widths[col] += (col_max[col] - col_min[col]) / growable * grow;
                }
            }
            free -= grow;
        }
    }
    let has_fr = sizing.iter().any(|sizing| matches!(sizing, Sizing::Fr(_)));
    if has_fr {
        // CSS grid's "find the size of an fr": columns whose share is below
        // their minimum keep the minimum and leave the rest to the others.
        let fixed: f32 = sizing
            .iter()
            .zip(&widths)
            .filter(|(sizing, _)| !matches!(sizing, Sizing::Fr(_)))
            .map(|(_, width)| width)
            .sum();
        let mut frozen = vec![false; sizing.len()];
        loop {
            let frozen_width: f32 = (0..sizing.len())
                .filter(|&col| frozen[col])
                .map(|col| widths[col])
                .sum();
            let flex: f32 = sizing
                .iter()
                .enumerate()
                .filter(|&(col, _)| !frozen[col])
                .map(|(_, sizing)| match *sizing {
                    Sizing::Fr(fr) => fr,
                    _ => 0.0,
                })
                .sum();
            let space = (available - fixed - frozen_width).max(0.0);
            let unit = if flex > 0.0 {
                space / flex.max(1.0)
            } else {
                0.0
            };
            let mut changed = false;
            for (col, sizing) in sizing.iter().enumerate() {
                if let Sizing::Fr(fr) = *sizing
                    && !frozen[col]
                    && fr * unit < col_min[col]
                {
                    frozen[col] = true;
                    widths[col] = col_min[col];
                    changed = true;
                }
            }
            if !changed {
                for (col, sizing) in sizing.iter().enumerate() {
                    if let Sizing::Fr(fr) = *sizing
                        && !frozen[col]
                    {
                        widths[col] = fr * unit;
                    }
                }
                break;
            }
        }
    } else if free > 0.0 {
        // Without `fr` columns, `auto` columns share the rest like an HTML
        // table at full width: in proportion to their max-content widths.
        let autos: Vec<usize> = (0..sizing.len())
            .filter(|&col| matches!(sizing[col], Sizing::Auto))
            .collect();
        let total: f32 = autos.iter().map(|&col| col_max[col]).sum();
        for &col in &autos {
            let share = if total > 0.0 {
                col_max[col] / total
            } else {
                1.0 / autos.len() as f32
            };
            widths[col] += free * share;
        }
    }
    widths
}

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
fn measure_width(tree: &mut BoxTree, id: BoxId, mode: AvailableSpace) -> f32 {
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
fn measure_height(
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
fn row_box(tree: &BoxTree, id: BoxId, content_width: f32) -> (f32, f32, f32) {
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
fn set_layout(tree: &mut BoxTree, id: BoxId, x: f32, y: f32, size: Size<f32>, basis: f32) {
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

struct CellLayout {
    position: Point,
    size: Size<f32>,
    natural_height: f32,
    align: f32,
}

/// Lays out a cell at its final size and records where its content sits;
/// returns the absolutely positioned boxes inside whose containing block
/// is outside the cell, relative to the cell.
fn place_cell(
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
