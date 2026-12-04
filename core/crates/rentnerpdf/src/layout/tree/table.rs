//! Building table boxes: rows in visual order, cells with their grid
//! places, text boxes for `value` cells and the generated running-total
//! rows. Styles come in the order `style::document` pushed them.
//!
//! Data-driven tables build the same table box from their columns: the
//! header row from the `header`s, one row per body row with the cells read
//! from the columnar channel, and the totals row with the grand totals.
//! IR paths address body rows like element rows (`children[row]`), the
//! header row as `.columns` and the totals row as `.totals`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use super::{BoxId, BoxKind, Builder, NodeRole, PendingPath, PendingText};
use crate::error::{Error, ErrorCode};
use crate::ir::{RunningTotals, TableChild, TableColumn, TableNode};
use crate::layout::structure::BoxTag;
use crate::layout::table::{
    GeneratedCell, GeneratedRow, TableBox, TableCell, TableRow, Totals, align_factor,
};
use crate::layout::text::{TextLeaf, paragraph_style};
use crate::style::{ColumnWidth, NodeStyle, TextStyle};
use crate::table::{
    CellPlace, Section, TableGrid, TotalsContent, TotalsRow, data_sums, format_value, row_cells,
    totals_cells, value_text, widest_sums,
};
use crate::text::ParagraphStyle;

type ParagraphStyles = HashMap<*const TextStyle, Arc<ParagraphStyle>>;

fn out_of_step() -> Error {
    Error::new(ErrorCode::Internal, "styles and IR nodes are out of step")
}

impl Builder<'_> {
    /// Builds the box of `table`, child `index` of `parent`, with its rows,
    /// cells and generated rows.
    pub(super) fn table<'s>(
        &mut self,
        parent: BoxId,
        index: usize,
        table: &TableNode,
        style: &NodeStyle,
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<BoxId, Error> {
        let id = self.push(
            style,
            NodeRole::Container,
            Some(parent),
            index,
            BoxKind::Container,
        )?;
        self.markers(id, &table.markers, None);
        let lang = table.lang.as_deref().or(lang);
        let repeat_header = table
            .repeat_header
            .or(style.computed.repeat_header)
            .unwrap_or(true);
        if table.rows.is_some() {
            let columns: Box<[ColumnWidth]> = match &style.table {
                Some(table_style) if table_style.columns.len() == table.columns.len() => {
                    table_style.columns.clone()
                }
                _ => vec![ColumnWidth::Auto; table.columns.len()].into_boxed_slice(),
            };
            self.data_table(id, table, columns, repeat_header, styles, lang)?;
            return Ok(id);
        }
        let grid = match style.table.as_deref().and_then(|style| style.grid.as_ref()) {
            Some(grid) => Cow::Borrowed(grid),
            None => Cow::Owned(TableGrid::new(table)),
        };
        let columns: Box<[ColumnWidth]> = match &style.table {
            Some(table_style) if table_style.columns.len() == grid.columns => {
                table_style.columns.clone()
            }
            _ => vec![ColumnWidth::Auto; grid.columns].into_boxed_slice(),
        };
        let mut built: Vec<Option<(BoxId, Vec<TableCell>)>> =
            Vec::with_capacity(table.children.len());
        for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
            let row_style = styles.next().ok_or_else(out_of_step)?;
            let row_id = self.push(
                row_style,
                NodeRole::TablePart,
                Some(id),
                row_index,
                BoxKind::Container,
            )?;
            let places = grid.cells.get(row_index).map_or(&[][..], Vec::as_slice);
            let mut cells = Vec::with_capacity(row.children.len());
            for ((cell_index, cell), place) in row_cells(row).enumerate().zip(places) {
                let cell_style = styles.next().ok_or_else(out_of_step)?;
                let cell_id = self.push(
                    cell_style,
                    NodeRole::TablePart,
                    Some(row_id),
                    cell_index,
                    BoxKind::Container,
                )?;
                if self.tagged {
                    self.tree.node_mut(cell_id).tag = Some(Box::new(BoxTag::cell(cell)));
                }
                let cell_lang = cell.lang.as_deref().or(lang);
                let format = table
                    .columns
                    .get(place.col)
                    .and_then(|column| column.format.as_ref());
                if let Some(text) = value_text(cell, format) {
                    let text_style = styles.next().ok_or_else(out_of_step)?;
                    let text_id = self.text_box(cell_id, &text, text_style, cell_lang, None)?;
                    self.tree.node_mut(text_id).generated = Some(".value");
                    self.tree.node_mut(cell_id).children = vec![text_id];
                } else {
                    self.children(cell_id, &cell.children, styles, cell_lang)?;
                }
                let align = cell_style
                    .computed
                    .vertical_align
                    .or(row_style.computed.vertical_align);
                cells.push(TableCell {
                    id: cell_id,
                    place: *place,
                    value: cell.value,
                    align: align_factor(align),
                });
            }
            self.tree.node_mut(row_id).children = cells.iter().map(|cell| cell.id).collect();
            built.push(Some((row_id, cells)));
        }
        let mut rows = Vec::with_capacity(grid.rows.len());
        let mut all_cells = Vec::new();
        for place in &grid.rows {
            let (row_id, cells) = built
                .get_mut(place.child)
                .and_then(Option::take)
                .ok_or_else(out_of_step)?;
            let start = all_cells.len();
            all_cells.extend(cells);
            rows.push(TableRow {
                id: row_id,
                section: place.section,
                cells: start..all_cells.len(),
            });
        }
        let totals = match &table.running_totals {
            Some(totals) => {
                let widest = widest_sums(table, &grid);
                Some(Box::new(
                    self.totals(id, table, totals, &widest, styles, lang)?,
                ))
            }
            None => None,
        };
        let node = self.tree.node_mut(id);
        node.children = rows.iter().map(|row| row.id).collect();
        node.kind = BoxKind::Table(Box::new(TableBox {
            columns,
            rows: rows.into_boxed_slice(),
            cells: all_cells.into_boxed_slice(),
            repeat_header,
            repeat_footer: table.repeat_footer != Some(false),
            totals,
            split_rows: table.split_rows == Some(true),
            row_gap: 0.0,
        }));
        Ok(id)
    }

    /// The carried-forward and brought-forward rows, sized with the widest
    /// running sum each `sum` column reaches (`widest`, one per column).
    fn totals<'s>(
        &mut self,
        table_id: BoxId,
        table: &TableNode,
        totals: &RunningTotals,
        widest: &[Option<String>],
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<Totals, Error> {
        let columns = widest.len();
        let plan = totals_cells(table, columns);
        let mut rows = Vec::with_capacity(2);
        for kind in TotalsRow::BOTH {
            let row_style = styles.next().ok_or_else(out_of_step)?;
            let row_id = self.push(
                row_style,
                NodeRole::TablePart,
                Some(table_id),
                0,
                BoxKind::Container,
            )?;
            self.tree.node_mut(row_id).generated = Some(".runningTotals");
            let mut cells = Vec::with_capacity(plan.len());
            for (index, cell) in plan.iter().enumerate() {
                let cell_style = styles.next().ok_or_else(out_of_step)?;
                let cell_id = self.push(
                    cell_style,
                    NodeRole::TablePart,
                    Some(row_id),
                    index,
                    BoxKind::Container,
                )?;
                let text_style = styles.next().ok_or_else(out_of_step)?;
                let text = match cell.content {
                    TotalsContent::Label => match kind {
                        TotalsRow::CarriedForward => totals.carry_forward_label.as_str(),
                        TotalsRow::BroughtForward => totals.brought_forward_label.as_str(),
                    },
                    TotalsContent::Sum => widest
                        .get(cell.col)
                        .and_then(Option::as_deref)
                        .unwrap_or(""),
                    TotalsContent::Empty => "",
                };
                let text_id = self.text_box(cell_id, text, text_style, lang, None)?;
                self.tree.node_mut(cell_id).children = vec![text_id];
                let align = cell_style
                    .computed
                    .vertical_align
                    .or(row_style.computed.vertical_align);
                cells.push(GeneratedCell {
                    id: cell_id,
                    text: text_id,
                    col: cell.col,
                    col_span: cell.col_span,
                    content: cell.content,
                    align: align_factor(align),
                });
            }
            self.tree.node_mut(row_id).children = cells.iter().map(|cell| cell.id).collect();
            rows.push(GeneratedRow {
                id: row_id,
                cells: cells.into_boxed_slice(),
            });
        }
        let brought = rows.pop().ok_or_else(out_of_step)?;
        let carried = rows.pop().ok_or_else(out_of_step)?;
        let column = |col: usize| table.columns.get(col);
        Ok(Totals {
            sum: (0..columns)
                .map(|col| column(col).is_some_and(|column| column.sum == Some(true)))
                .collect(),
            formats: (0..columns)
                .map(|col| column(col).and_then(|column| column.format.clone()))
                .collect(),
            carried,
            brought,
        })
    }

    /// A text box with generated `text` as the only child of `parent`.
    fn text_box(
        &mut self,
        parent: BoxId,
        text: &str,
        style: &NodeStyle,
        lang: Option<&str>,
        paragraphs: Option<&mut ParagraphStyles>,
    ) -> Result<BoxId, Error> {
        let Some(text_style) = &style.text else {
            return Err(
                Error::new(ErrorCode::Internal, "text node without text style")
                    .at(self.tree.path(parent)),
            );
        };
        let leaf = match paragraphs {
            Some(paragraphs) => {
                let paragraph = paragraphs
                    .entry(Arc::as_ptr(text_style))
                    .or_insert_with(|| Arc::new(paragraph_style(text_style, lang, self.fonts)));
                TextLeaf::unshaped_with_paragraph(text_style, Arc::clone(paragraph))
            }
            None => TextLeaf::unshaped(self.fonts, text_style, lang),
        };
        let id = self.push(
            style,
            NodeRole::Text,
            Some(parent),
            0,
            BoxKind::Text(Box::new(leaf)),
        )?;
        self.pending.push(PendingText {
            id,
            text: text.to_owned(),
            at: PendingPath::Parent(parent),
        });
        Ok(id)
    }
}

/// Builds the rows and cells of a data table in visual order, taking
/// their styles as the nodes are added.
struct DataRows<'a, Styles> {
    table_id: BoxId,
    styles: &'a mut Styles,
    lang: Option<&'a str>,
    paragraphs: ParagraphStyles,
    rows: Vec<TableRow>,
    cells: Vec<TableCell>,
}

impl Builder<'_> {
    /// Builds the rows of the data table `table` (box `id`) and makes it a
    /// table box; see the module documentation.
    fn data_table<'s>(
        &mut self,
        id: BoxId,
        table: &TableNode,
        columns: Box<[ColumnWidth]>,
        repeat_header: bool,
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        let assets = self.assets;
        let channel = assets.channel();
        let count = table.columns.len();
        let body = table
            .rows
            .and_then(|rows| usize::try_from(rows).ok())
            .unwrap_or(0);
        let mut built = DataRows {
            table_id: id,
            styles,
            lang,
            paragraphs: HashMap::new(),
            rows: Vec::with_capacity(body.saturating_add(2)),
            cells: Vec::with_capacity(body.saturating_add(2).saturating_mul(count)),
        };
        if table.columns.iter().any(|column| column.header.is_some()) {
            let headers = table
                .columns
                .iter()
                .map(|column| std::borrow::Cow::Borrowed(column.header.as_deref().unwrap_or("")));
            let row = self.data_row(0, Section::Header, headers, &mut built)?;
            self.tree.node_mut(row).generated = Some(".columns");
        }
        for row in 0..body {
            let texts = table
                .columns
                .iter()
                .map(|column| cell_text(column, row, channel));
            self.data_row(row, Section::Body, texts, &mut built)?;
            // The values of `sum` columns feed the running totals.
            let cells = built.rows.last().map_or(0..0, |last| last.cells.clone());
            for (cell, column) in built
                .cells
                .get_mut(cells)
                .unwrap_or(&mut [])
                .iter_mut()
                .zip(&table.columns)
            {
                cell.value = column.values.and_then(|range| channel.value(range, row));
            }
        }
        let sums = data_sums(table, channel);
        if let Some(totals) = &table.totals {
            self.data_totals(table, totals.label.as_deref(), &sums.totals, &mut built)?;
        }
        let totals = match &table.running_totals {
            Some(totals) => Some(Box::new(self.totals(
                id,
                table,
                totals,
                &sums.widest,
                built.styles,
                built.lang,
            )?)),
            None => None,
        };
        let node = self.tree.node_mut(id);
        node.children = built.rows.iter().map(|row| row.id).collect();
        node.kind = BoxKind::Table(Box::new(TableBox {
            columns,
            rows: built.rows.into_boxed_slice(),
            cells: built.cells.into_boxed_slice(),
            repeat_header,
            // The totals row holds the grand totals: once, unless asked.
            repeat_footer: table.repeat_footer == Some(true),
            totals,
            split_rows: table.split_rows == Some(true),
            row_gap: 0.0,
        }));
        Ok(())
    }

    /// One row of a data table with a cell per column showing `texts`;
    /// `index` is its IR child index (the body row).
    fn data_row<'s, 't>(
        &mut self,
        index: usize,
        section: Section,
        texts: impl Iterator<Item = std::borrow::Cow<'t, str>>,
        built: &mut DataRows<'_, impl Iterator<Item = &'s NodeStyle>>,
    ) -> Result<BoxId, Error> {
        let row_style = built.styles.next().ok_or_else(out_of_step)?;
        let row_id = self.push(
            row_style,
            NodeRole::TablePart,
            Some(built.table_id),
            index,
            BoxKind::Container,
        )?;
        let visual = built.rows.len();
        let start = built.cells.len();
        for (col, text) in texts.enumerate() {
            let cell_style = built.styles.next().ok_or_else(out_of_step)?;
            let text_style = built.styles.next().ok_or_else(out_of_step)?;
            let cell_id = self.push(
                cell_style,
                NodeRole::TablePart,
                Some(row_id),
                col,
                BoxKind::Container,
            )?;
            // Empty cells have no line box, like an empty HTML cell.
            if !text.is_empty() {
                let text_id = self.text_box(
                    cell_id,
                    &text,
                    text_style,
                    built.lang,
                    Some(&mut built.paragraphs),
                )?;
                self.tree.node_mut(cell_id).children = vec![text_id];
            }
            let align = cell_style
                .computed
                .vertical_align
                .or(row_style.computed.vertical_align);
            built.cells.push(TableCell {
                id: cell_id,
                place: CellPlace {
                    row: visual,
                    col,
                    row_span: 1,
                    col_span: 1,
                },
                value: None,
                align: align_factor(align),
            });
        }
        let cells = start..built.cells.len();
        self.tree.node_mut(row_id).children = built
            .cells
            .get(cells.clone())
            .unwrap_or(&[])
            .iter()
            .map(|cell| cell.id)
            .collect();
        built.rows.push(TableRow {
            id: row_id,
            section,
            cells,
        });
        Ok(row_id)
    }

    /// The totals row, in the footer section: the label over the columns
    /// before the first `sum` column, then the grand total of each `sum`
    /// column.
    fn data_totals<'s>(
        &mut self,
        table: &TableNode,
        label: Option<&str>,
        totals: &[i128],
        built: &mut DataRows<'_, impl Iterator<Item = &'s NodeStyle>>,
    ) -> Result<(), Error> {
        let plan = totals_cells(table, table.columns.len());
        let row_style = built.styles.next().ok_or_else(out_of_step)?;
        let row_id = self.push(
            row_style,
            NodeRole::TablePart,
            Some(built.table_id),
            0,
            BoxKind::Container,
        )?;
        self.tree.node_mut(row_id).generated = Some(".totals");
        let visual = built.rows.len();
        let start = built.cells.len();
        for (index, cell) in plan.iter().enumerate() {
            let cell_style = built.styles.next().ok_or_else(out_of_step)?;
            let text_style = built.styles.next().ok_or_else(out_of_step)?;
            let cell_id = self.push(
                cell_style,
                NodeRole::TablePart,
                Some(row_id),
                index,
                BoxKind::Container,
            )?;
            let text = match cell.content {
                TotalsContent::Label => label.unwrap_or("").to_owned(),
                TotalsContent::Sum => format_value(
                    totals.get(cell.col).copied().unwrap_or(0),
                    table
                        .columns
                        .get(cell.col)
                        .and_then(|column| column.format.as_ref()),
                ),
                TotalsContent::Empty => String::new(),
            };
            if !text.is_empty() {
                let text_id = self.text_box(cell_id, &text, text_style, built.lang, None)?;
                self.tree.node_mut(cell_id).children = vec![text_id];
            }
            let align = cell_style
                .computed
                .vertical_align
                .or(row_style.computed.vertical_align);
            built.cells.push(TableCell {
                id: cell_id,
                place: CellPlace {
                    row: visual,
                    col: cell.col,
                    row_span: 1,
                    col_span: cell.col_span,
                },
                value: None,
                align: align_factor(align),
            });
        }
        let cells = start..built.cells.len();
        self.tree.node_mut(row_id).children = built
            .cells
            .get(cells.clone())
            .unwrap_or(&[])
            .iter()
            .map(|cell| cell.id)
            .collect();
        built.rows.push(TableRow {
            id: row_id,
            section: Section::Footer,
            cells,
        });
        Ok(())
    }
}

/// What body cell `row` of `column` shows: its text, or its value in the
/// column's format.
fn cell_text<'c>(
    column: &TableColumn,
    row: usize,
    channel: &'c crate::channel::Channel,
) -> std::borrow::Cow<'c, str> {
    if let Some(range) = column.text {
        return std::borrow::Cow::Borrowed(channel.text(range, row));
    }
    match column.values.and_then(|range| channel.value(range, row)) {
        Some(value) => {
            std::borrow::Cow::Owned(format_value(i128::from(value), column.format.as_ref()))
        }
        None => std::borrow::Cow::Borrowed(""),
    }
}
