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

mod cells;
mod columns;
mod simple_cell;

use crate::layout::geometry::{
    AvailableSpace, LayoutInput, LayoutOutput, OwnSizes, Point, Rect, Size, clamp_size, translate,
};
use crate::style::Direction;

use super::TableBox;
use crate::layout::tree::{BoxId, BoxKind, BoxTree};
use crate::style::ColumnWidth;
use crate::table::CellPlace;
use cells::{CellLayout, measure_height, place_cell, row_box, set_layout};
use columns::{distribute, intrinsic_widths};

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
        let mut output = LayoutOutput::from_outer_size(size);
        if inputs.needs_positions() {
            // As in CSS, the baseline of cells that are not aligned at theirs
            // is where their content can end in the first row.
            output.baseline = (0..row_count).find(|&row| !row_hidden(row)).map(|first| {
                let bottom = row_tops[first] + row_height(first) - row_bottom_inset[first];
                let insets = table
                    .row_cells(&table.rows[first])
                    .iter()
                    .map(|cell| row_box(tree, cell.id, content_width).1);
                bottom - insets.reduce(f32::min).unwrap_or(0.0)
            });
        }
        if !inputs.place() {
            return output;
        }

        // Final layout: rows relative to the table, cells relative to their row.
        table.row_gap = self.row_gap;
        if let Some(borders) = &mut table.borders {
            let mut edges = Vec::with_capacity(columns + 1);
            edges.extend((0..columns).map(|col| insets.left + cell_x(col, 1)));
            if self.rtl {
                edges.reverse();
            }
            let last = if self.rtl {
                0
            } else {
                columns.saturating_sub(1)
            };
            edges.push(edges.last().unwrap_or(&insets.left) + widths.get(last).unwrap_or(&0.0));
            borders.edges = edges.into_boxed_slice();
        }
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
        output.oof_candidates = candidates;
        output
    }
}
