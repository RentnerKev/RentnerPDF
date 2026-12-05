//! Styling tables: rows count `first:`, `odd:`, … within their section,
//! cells get the table's `cellClassName` before their own classes and the
//! text alignment of their column, `value` cells and the generated
//! running-total rows get the styles of the text they show.
//!
//! Styles are pushed in the order the box tree consumes them: the table,
//! then each row in document order with its cells and their content, then
//! the carried-forward and the brought-forward row.
//!
//! Data-driven tables push their rows in visual order (`DataRows`): the
//! header row (if a column has a `header`), every body row and the totals
//! row, each with one cell and one text style per column (the totals row:
//! per generated cell), element rows like those of element tables, then
//! the running-total rows. Body rows that differ only in their index get
//! the same styles, so they are computed once per set of `first:`,
//! `last:`, `odd:` and `even:` conditions; a column's custom cells
//! (`cells`) are styled one by one, with their content.

use std::borrow::Cow;
use std::sync::Arc;

use super::{Inherited, NodeStyle, Styler, UNSTYLED};
use crate::error::Error;
use crate::ir::{self, CellNode, RowNode, StyleLength, TableChild, TableNode};
use crate::style::decl::{TextAlign, Track, TrackBreadth};
use crate::style::units::Length;
use crate::style::utilities::parse_track_list;
use crate::style::variant::{Conditions, NodeContext};
use crate::table::{
    DataRow, DataRows, TableGrid, TotalsRow, data_row_places, row_cells, totals_cells, value_text,
};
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

/// Where a cell sits and what it shows.
struct CellAt<'a> {
    path: &'a str,
    col: usize,
    /// Position and count among the row's cells.
    index: usize,
    count: usize,
    /// The column's classes, between the table's and the cell's own.
    column_classes: Option<&'a str>,
    /// One generated text instead of the cell's children.
    text: bool,
}

/// The styles of a data row for one set of conditions, and what its cells
/// inherit.
struct SharedRow {
    conditions: Conditions,
    styles: Vec<NodeStyle>,
    inherited: Inherited,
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
            let cols = grid.cells.get(index).map_or(&[][..], Vec::as_slice);
            self.element_row(
                table,
                row,
                &row_path,
                &context,
                cols.iter().map(|place| place.col),
                inherited,
                nodes,
            )?;
        }
        self.running_totals(table, grid.columns, path, inherited, nodes)?;
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
            grid: Some(grid),
        })
    }

    /// Styles element row `row` and its cells, whose columns are `cols`.
    #[allow(clippy::too_many_arguments)]
    fn element_row(
        &mut self,
        table: &TableNode,
        row: &RowNode,
        row_path: &str,
        context: &NodeContext,
        mut cols: impl Iterator<Item = usize>,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let style = self.node(
            row.class_name.as_deref(),
            row.style.as_deref(),
            context,
            row_path,
        )?;
        let row_inherited = inherited.child(&style);
        nodes.push(row_inherited.node_style(style, None));
        let count = row.children.len();
        for (index, cell) in row_cells(row).enumerate() {
            let col = cols.next().unwrap_or(0);
            let format = table
                .columns
                .get(col)
                .and_then(|column| column.format.as_ref());
            let at = CellAt {
                path: &format!("{row_path}.children[{index}]"),
                col,
                index,
                count,
                column_classes: None,
                text: value_text(cell, format).is_some(),
            };
            self.cell(table, cell, &at, &row_inherited, nodes)?;
        }
        Ok(())
    }

    /// Styles a cell and its content: its children, or the one text it
    /// shows.
    fn cell(
        &mut self,
        table: &TableNode,
        cell: &CellNode,
        at: &CellAt<'_>,
        row_inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let own = joined(at.column_classes, cell.class_name.as_deref());
        let class_name = joined(table.cell_class_name.as_deref(), own.as_deref());
        let cell_direction =
            row_inherited.resolve_dir(cell.dir, || super::auto_direction(&cell.children));
        let style = self.node(
            class_name.as_deref(),
            cell.style.as_deref(),
            &NodeContext::new(at.index, at.count, cell_direction.layout()),
            at.path,
        )?;
        let cell_inherited = column_parent(row_inherited, table, at.col)
            .child(&style)
            .with_direction(cell_direction)
            .with_lang(cell.lang.as_deref());
        nodes.push(cell_inherited.node_style(style, None));
        if at.text {
            let text = cell_inherited.text_style();
            nodes.push(cell_inherited.node_style(Arc::clone(&UNSTYLED), Some(text)));
        } else {
            self.children(&cell.children, at.path, &cell_inherited, nodes)?;
        }
        Ok(())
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
        let plan = DataRows::new(table);
        let count = plan.columns();
        let mut columns = Vec::with_capacity(count);
        for col in 0..count {
            columns.push(self.column_width(table, col, path)?);
        }
        let rows = usize::try_from(rows).unwrap_or(usize::MAX);
        // The body rows, then at most a header, a footer and two
        // running-total rows: a push past the reservation would double a
        // large table's styles.
        nodes.reserve(
            rows.saturating_add(4)
                .saturating_mul(2 * table.columns.len() + 1),
        );
        let direction = inherited.layout_direction();
        let custom = table.columns.iter().any(|column| !column.cells.is_empty());
        let row_path = format!("{path}.rowClassName");
        let mut shared: Vec<SharedRow> = Vec::new();
        for place in plan.iter() {
            let context = NodeContext::new(place.index_in_section, place.section_len, direction);
            match place.row {
                DataRow::Element(child) => {
                    let Some(TableChild::Row(row)) = table.children.get(child) else {
                        continue;
                    };
                    self.element_row(
                        table,
                        row,
                        &format!("{path}.children[{child}]"),
                        &context,
                        data_row_places(row, 0).map(|place| place.col),
                        inherited,
                        nodes,
                    )?;
                }
                DataRow::Header => {
                    let row_path = format!("{path}.headerClassName");
                    let header = self.data_row(
                        table,
                        RowStyle {
                            class_name: table.header_class_name.as_deref(),
                            context: &context,
                            path: &row_path,
                        },
                        path,
                        inherited,
                        false,
                    )?;
                    nodes.extend(header.styles);
                }
                DataRow::Data(row) => {
                    let conditions = context.conditions();
                    let index = match shared
                        .iter()
                        .position(|other| other.conditions == conditions)
                    {
                        Some(index) => index,
                        None => {
                            let mut row = self.data_row(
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
                            row.conditions = conditions;
                            shared.push(row);
                            shared.len() - 1
                        }
                    };
                    let Some(styles) = shared.get(index) else {
                        continue;
                    };
                    if custom {
                        self.custom_row(table, row, styles, path, nodes)?;
                    } else {
                        nodes.extend(styles.styles.iter().cloned());
                    }
                }
                DataRow::Totals => {
                    if let Some(totals) = &table.totals {
                        self.generated_row(
                            table,
                            count,
                            RowStyle {
                                class_name: totals.class_name.as_deref(),
                                context: &context,
                                path: &format!("{path}.totals"),
                            },
                            &format!("{path}.cellClassName"),
                            inherited,
                            nodes,
                        )?;
                    }
                }
            }
        }
        self.running_totals(table, count, path, inherited, nodes)?;
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
            grid: None,
        })
    }

    /// The styles of data row `row` of a table with custom cells: the
    /// shared ones, a custom cell's own instead of its column's.
    fn custom_row(
        &mut self,
        table: &TableNode,
        row: usize,
        shared: &SharedRow,
        path: &str,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        nodes.extend(shared.styles.first().cloned());
        let count = table.columns.len();
        for (col, column) in table.columns.iter().enumerate() {
            match column.cells.get(row) {
                Some(ir::RowChild::Cell(cell)) => {
                    let at = CellAt {
                        path: &format!("{path}.columns[{col}].cells[{row}]"),
                        col,
                        index: col,
                        count,
                        column_classes: column.class_name.as_deref(),
                        text: cell.children.is_empty(),
                    };
                    self.cell(table, cell, &at, &shared.inherited, nodes)?;
                }
                None => nodes.extend(
                    shared
                        .styles
                        .get(1 + 2 * col..3 + 2 * col)
                        .unwrap_or(&[])
                        .iter()
                        .cloned(),
                ),
            }
        }
        Ok(())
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
    ) -> Result<SharedRow, Error> {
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
        Ok(SharedRow {
            conditions: row.context.conditions(),
            styles,
            inherited: row_inherited,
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
