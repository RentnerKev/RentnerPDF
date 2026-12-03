//! Styling tables: rows count `first:`, `odd:`, … within their section,
//! cells get the table's `cellClassName` before their own classes and the
//! text alignment of their column, `value` cells and the generated
//! running-total rows get the styles of the text they show.
//!
//! Styles are pushed in the order the box tree consumes them: the table,
//! then each row in document order with its cells and their content, then
//! the carried-forward and the brought-forward row.
//!
//! Data-driven tables push the header row (if a column has a `header`),
//! every body row and the footer row (with `footer`), each with one cell
//! and one text style per column (the footer: per generated cell), then
//! the running-total rows. Body rows that differ only in their index get
//! the same styles, so they are computed once per set of `first:`,
//! `last:`, `odd:` and `even:` conditions.

use std::borrow::Cow;
use std::sync::Arc;

use super::{Inherited, NodeStyle, Styler, UNSTYLED};
use crate::error::Error;
use crate::ir::{self, StyleLength, TableChild, TableNode};
use crate::style::decl::{TextAlign, Track, TrackBreadth};
use crate::style::units::Length;
use crate::style::utilities::parse_track_list;
use crate::style::variant::{Conditions, NodeContext};
use crate::table::{TableGrid, TotalsRow, row_cells, totals_cells, value_text};
use crate::warning::{Warning, WarningCode};

/// What layout needs from a table's own description.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableStyle {
    /// One width per column of the table's grid.
    pub(crate) columns: Box<[ColumnWidth]>,
    /// The grid already built for an element table.
    pub(crate) grid: Option<TableGrid>,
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

struct RowStyle<'a> {
    class_name: Option<&'a str>,
    context: &'a NodeContext,
    path: &'a str,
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
        if let Some(rows) = table.rows {
            return self.data_table(table, rows, path, inherited, nodes);
        }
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
        let direction = inherited.layout_direction();
        for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
            let row_path = format!("{path}.children[{index}]");
            let context = places
                .get(index)
                .copied()
                .flatten()
                .map_or_else(NodeContext::default, |place| {
                    NodeContext::new(place.index_in_section, place.section_len, direction)
                })
                .with_direction(direction);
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
                let cell_direction =
                    row_inherited.resolve_dir(cell.dir, || super::auto_direction(&cell.children));
                let style = self.node(
                    class_name.as_deref(),
                    cell.style.as_ref(),
                    &NodeContext::new(cell_index, count, cell_direction.layout()),
                    &cell_path,
                )?;
                let cell_inherited = column_parent(&row_inherited, table, col)
                    .child(&style)
                    .with_direction(cell_direction)
                    .with_lang(cell.lang.as_deref());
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
        self.running_totals(table, grid.columns, path, inherited, nodes)?;
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
            grid: Some(grid),
        })
    }

    /// Styles the carried-forward and brought-forward rows of `table`.
    fn running_totals(
        &mut self,
        table: &TableNode,
        columns: usize,
        path: &str,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let Some(totals) = &table.running_totals else {
            return Ok(());
        };
        let totals_path = format!("{path}.runningTotals");
        for _ in TotalsRow::BOTH {
            self.generated_row(
                table,
                columns,
                RowStyle {
                    class_name: totals.class_name.as_deref(),
                    context: &NodeContext::default().with_direction(inherited.layout_direction()),
                    path: &totals_path,
                },
                &format!("{path}.cellClassName"),
                inherited,
                nodes,
            )?;
        }
        Ok(())
    }

    /// Styles a generated row with the label and sum cells of
    /// `totals_cells`: the row, then a cell and a text style per cell.
    fn generated_row(
        &mut self,
        table: &TableNode,
        columns: usize,
        row: RowStyle<'_>,
        cell_path: &str,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let cells = totals_cells(table, columns);
        let style = self.node(row.class_name, None, row.context, row.path)?;
        let row_inherited = inherited.child(&style);
        nodes.push(row_inherited.node_style(style, None));
        for (index, cell) in cells.iter().enumerate() {
            let style = self.node(
                table.cell_class_name.as_deref(),
                None,
                &NodeContext::new(index, cells.len(), inherited.layout_direction()),
                cell_path,
            )?;
            let cell_inherited = column_parent(&row_inherited, table, cell.col).child(&style);
            nodes.push(cell_inherited.node_style(style, None));
            let text = cell_inherited.text_style();
            nodes.push(cell_inherited.node_style(Arc::clone(&UNSTYLED), Some(text)));
        }
        Ok(())
    }

    /// Styles a data-driven table with `rows` body rows; see the module
    /// documentation for the order.
    fn data_table(
        &mut self,
        table: &TableNode,
        rows: u32,
        path: &str,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<TableStyle, Error> {
        let count = table.columns.len();
        let mut columns = Vec::with_capacity(count);
        for col in 0..count {
            columns.push(self.column_width(table, col, path)?);
        }
        if table.columns.iter().any(|column| column.header.is_some()) {
            let row_path = format!("{path}.headerClassName");
            let header = self.data_row(
                table,
                RowStyle {
                    class_name: table.header_class_name.as_deref(),
                    context: &NodeContext::new(0, 1, inherited.layout_direction()),
                    path: &row_path,
                },
                path,
                inherited,
                false,
            )?;
            nodes.extend(header);
        }
        let rows = usize::try_from(rows).unwrap_or(usize::MAX);
        // The body rows, then at most a footer and two running-total rows:
        // a push past the reservation would double a large table's styles.
        nodes.reserve(rows.saturating_add(3).saturating_mul(2 * count + 1));
        let row_path = format!("{path}.rowClassName");
        let mut shared: Vec<(Conditions, Vec<NodeStyle>)> = Vec::new();
        for row in 0..rows {
            let context = NodeContext::new(row, rows, inherited.layout_direction());
            let conditions = context.conditions();
            let index = match shared.iter().position(|(other, _)| *other == conditions) {
                Some(index) => index,
                None => {
                    let styles = self.data_row(
                        table,
                        RowStyle {
                            class_name: table.row_class_name.as_deref(),
                            context: &context,
                            path: &row_path,
                        },
                        path,
                        inherited,
                        true,
                    )?;
                    shared.push((conditions, styles));
                    shared.len() - 1
                }
            };
            if let Some((_, styles)) = shared.get(index) {
                nodes.extend(styles.iter().cloned());
            }
        }
        if let Some(totals) = &table.totals {
            self.generated_row(
                table,
                count,
                RowStyle {
                    class_name: totals.class_name.as_deref(),
                    // The only row of the footer section, like an element row.
                    context: &NodeContext::new(0, 1, inherited.layout_direction()),
                    path: &format!("{path}.totals"),
                },
                &format!("{path}.cellClassName"),
                inherited,
                nodes,
            )?;
        }
        self.running_totals(table, count, path, inherited, nodes)?;
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
            grid: None,
        })
    }

    /// The styles of one row of a data table: the row, then a cell and a
    /// text style per column. Body cells take their column's classes after
    /// the table's `cellClassName`; header cells only the latter.
    fn data_row(
        &mut self,
        table: &TableNode,
        row: RowStyle<'_>,
        path: &str,
        inherited: &Inherited,
        body: bool,
    ) -> Result<Vec<NodeStyle>, Error> {
        let count = table.columns.len();
        let mut styles = Vec::with_capacity(2 * count + 1);
        let style = self.node(row.class_name, None, row.context, row.path)?;
        let row_inherited = inherited.child(&style);
        styles.push(row_inherited.node_style(style, None));
        for (col, column) in table.columns.iter().enumerate() {
            let own = if body {
                column.class_name.as_deref()
            } else {
                None
            };
            let class_name = joined(table.cell_class_name.as_deref(), own);
            let style = self.node(
                class_name.as_deref(),
                None,
                &NodeContext::new(col, count, inherited.layout_direction()),
                &format!("{path}.columns[{col}]"),
            )?;
            let cell_inherited = column_parent(&row_inherited, table, col).child(&style);
            styles.push(cell_inherited.node_style(style, None));
            let text = cell_inherited.text_style();
            styles.push(cell_inherited.node_style(Arc::clone(&UNSTYLED), Some(text)));
        }
        Ok(styles)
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
