//! Styling tables: rows count `first:`, `odd:`, … within their section,
//! cells get the table's `cellClassName` before their own classes and the
//! text alignment of their column, `value` cells and the generated
//! running-total rows get the styles of the text they show.
//!
//! Styles are pushed in the order the box tree consumes them: the table,
//! then each row in document order with its cells and their content, then
//! the carried-forward and the brought-forward row.

use std::borrow::Cow;
use std::sync::Arc;

use super::{Inherited, NodeStyle, Styler, UNSTYLED};
use crate::error::Error;
use crate::ir::{self, StyleLength, TableChild, TableNode};
use crate::style::decl::{Direction, TextAlign, Track, TrackBreadth};
use crate::style::units::Length;
use crate::style::utilities::parse_track_list;
use crate::style::variant::NodeContext;
use crate::table::{TableGrid, TotalsRow, row_cells, totals_cells, value_text};
use crate::warning::{Warning, WarningCode};

/// What layout needs from a table's own description.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableStyle {
    /// One width per column of the table's grid.
    pub(crate) columns: Box<[ColumnWidth]>,
}

/// The specified width of a table column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ColumnWidth {
    /// Between the content's min-content and max-content width; takes the
    /// free space when no column is `fr`.
    Auto,
    MinContent,
    MaxContent,
    /// A length; percentages refer to the table's content width. The
    /// column is never narrower than its min-content width.
    Length(Length),
    /// A share of the free space, at least the min-content width.
    Fr(f32),
}

impl Styler<'_> {
    /// Styles the rows, cells and generated rows of `table`, whose own
    /// style `inherited` is; returns the column widths.
    pub(super) fn table(
        &mut self,
        table: &TableNode,
        path: &str,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<TableStyle, Error> {
        let grid = TableGrid::new(table);
        let mut columns = Vec::with_capacity(grid.columns);
        for col in 0..grid.columns {
            columns.push(self.column_width(table, col, path)?);
        }
        let mut places = vec![None; table.children.len()];
        for row in &grid.rows {
            if let Some(place) = places.get_mut(row.child) {
                *place = Some(*row);
            }
        }
        for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
            let row_path = format!("{path}.children[{index}]");
            let context = places
                .get(index)
                .copied()
                .flatten()
                .map_or_else(NodeContext::default, |place| {
                    NodeContext::new(place.index_in_section, place.section_len, Direction::Ltr)
                });
            let style = self.node(
                row.class_name.as_deref(),
                row.style.as_ref(),
                &context,
                &row_path,
            )?;
            let row_inherited = inherited.child(&style);
            nodes.push(row_inherited.node_style(style, None));
            let count = row.children.len();
            for (cell_index, cell) in row_cells(row).enumerate() {
                let cell_path = format!("{row_path}.children[{cell_index}]");
                let col = grid
                    .cells
                    .get(index)
                    .and_then(|cells| cells.get(cell_index))
                    .map_or(0, |place| place.col);
                let class_name =
                    joined(table.cell_class_name.as_deref(), cell.class_name.as_deref());
                let style = self.node(
                    class_name.as_deref(),
                    cell.style.as_ref(),
                    &NodeContext::new(cell_index, count, Direction::Ltr),
                    &cell_path,
                )?;
                let cell_inherited = column_parent(&row_inherited, table, col).child(&style);
                nodes.push(cell_inherited.node_style(style, None));
                let format = table
                    .columns
                    .get(col)
                    .and_then(|column| column.format.as_ref());
                if value_text(cell, format).is_some() {
                    let text = cell_inherited.text_style();
                    nodes.push(cell_inherited.node_style(Arc::clone(&UNSTYLED), Some(text)));
                } else {
                    self.children(&cell.children, &cell_path, &cell_inherited, nodes)?;
                }
            }
        }
        if let Some(totals) = &table.running_totals {
            let totals_path = format!("{path}.runningTotals");
            let cells = totals_cells(table, grid.columns);
            for _ in TotalsRow::BOTH {
                let style = self.node(
                    totals.class_name.as_deref(),
                    None,
                    &NodeContext::default(),
                    &totals_path,
                )?;
                let row_inherited = inherited.child(&style);
                nodes.push(row_inherited.node_style(style, None));
                for (index, cell) in cells.iter().enumerate() {
                    let style = self.node(
                        table.cell_class_name.as_deref(),
                        None,
                        &NodeContext::new(index, cells.len(), Direction::Ltr),
                        &format!("{path}.cellClassName"),
                    )?;
                    let cell_inherited =
                        column_parent(&row_inherited, table, cell.col).child(&style);
                    nodes.push(cell_inherited.node_style(style, None));
                    let text = cell_inherited.text_style();
                    nodes.push(cell_inherited.node_style(Arc::clone(&UNSTYLED), Some(text)));
                }
            }
        }
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
        })
    }

    /// The width of column `col`; an invalid width is an `INVALID_VALUE`
    /// warning and the column is `auto`.
    fn column_width(
        &mut self,
        table: &TableNode,
        col: usize,
        path: &str,
    ) -> Result<ColumnWidth, Error> {
        let Some(width) = table
            .columns
            .get(col)
            .and_then(|column| column.width.as_ref())
        else {
            return Ok(ColumnWidth::Auto);
        };
        match self.parse_column_width(width) {
            Ok(width) => Ok(width),
            Err(message) => {
                let warning = Warning::new(WarningCode::InvalidValue, message)
                    .at(format!("{path}.columns[{col}].width"));
                self.report(warning, "width")?;
                Ok(ColumnWidth::Auto)
            }
        }
    }

    fn parse_column_width(&self, width: &StyleLength) -> Result<ColumnWidth, String> {
        let text = match width {
            StyleLength::Points(points) if points.is_finite() && *points >= 0.0 => {
                return Ok(ColumnWidth::Length(Length::pt(*points)));
            }
            StyleLength::Points(points) => {
                return Err(format!("`{points}` is not a column width"));
            }
            StyleLength::Css(text) => text,
        };
        let theme = self.system.theme();
        let resolved = theme
            .substitute(text)
            .ok_or_else(|| format!("cannot resolve the variables in `{text}`"))?;
        let mut tracks = Vec::new();
        let invalid = || {
            format!(
                "`{text}` is not a column width; use auto, a length such as 30mm, a percentage or 1fr"
            )
        };
        parse_track_list(resolved.trim(), theme.units(), &mut tracks).ok_or_else(invalid)?;
        let [Track::Breadth(breadth)] = tracks.as_slice() else {
            return Err(invalid());
        };
        Ok(match *breadth {
            TrackBreadth::Auto => ColumnWidth::Auto,
            TrackBreadth::MinContent => ColumnWidth::MinContent,
            TrackBreadth::MaxContent => ColumnWidth::MaxContent,
            TrackBreadth::Fr(fr) if fr.is_finite() && fr >= 0.0 => ColumnWidth::Fr(fr),
            TrackBreadth::Length(length)
                if length.is_finite()
                    && length.pt >= 0.0
                    && length.percent >= 0.0
                    && length.em >= 0.0 =>
            {
                ColumnWidth::Length(length)
            }
            TrackBreadth::Fr(_) | TrackBreadth::Length(_) => return Err(invalid()),
        })
    }
}

/// The table's cell classes, then the cell's own, so the cell's win.
fn joined<'a>(table: Option<&'a str>, cell: Option<&'a str>) -> Option<Cow<'a, str>> {
    match (table, cell) {
        (Some(table), Some(cell)) => Some(Cow::Owned(format!("{table} {cell}"))),
        (Some(only), None) | (None, Some(only)) => Some(Cow::Borrowed(only)),
        (None, None) => None,
    }
}

/// The row's inherited style with the column's text alignment, which the
/// cell inherits unless its own classes set one.
fn column_parent<'a>(row: &'a Inherited, table: &TableNode, col: usize) -> Cow<'a, Inherited> {
    let Some(align) = table.columns.get(col).and_then(|column| column.align) else {
        return Cow::Borrowed(row);
    };
    let mut parent = row.clone();
    parent.text_align = Some(match align {
        ir::TextAlign::Left => TextAlign::Left,
        ir::TextAlign::Center => TextAlign::Center,
        ir::TextAlign::Right => TextAlign::Right,
        ir::TextAlign::Justify => TextAlign::Justify,
        ir::TextAlign::Start => TextAlign::Start,
        ir::TextAlign::End => TextAlign::End,
    });
    Cow::Owned(parent)
}
