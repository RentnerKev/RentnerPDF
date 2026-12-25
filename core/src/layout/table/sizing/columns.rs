//! Column widths from the cells' intrinsic widths and the free space.

use super::Sizing;
use super::cells::measure_width;
use crate::layout::geometry::AvailableSpace;
use crate::layout::table::TableBox;
use crate::layout::tree::{BoxId, BoxTree};
use crate::style::ColumnWidth;

/// One cell to size: a table cell or a generated running-total cell.
#[derive(Debug, Clone, Copy)]
struct Item {
    id: BoxId,
    col: usize,
    col_span: usize,
}

/// The min-content and max-content width of each column: single-column
/// cells first, then spanning cells from the narrowest span, which widen
/// their columns in proportion to the columns' max-content widths
/// (preferring columns without a fixed width).
pub(super) fn intrinsic_widths(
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
pub(super) fn distribute(
    sizing: &[Sizing],
    col_min: &[f32],
    col_max: &[f32],
    available: f32,
) -> Vec<f32> {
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
