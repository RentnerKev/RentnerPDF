//! Tables whose cells come from the data channel.

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use super::{Built, ElementRow, column_widths, out_of_step};
use crate::display::Fill;
use crate::error::{Error, ErrorCode};
use crate::ir::{CellNode, RowChild, TableChild, TableColumn, TableNode};
use crate::layout::box_style::Display;
use crate::layout::paint_style::fill;
use crate::layout::structure::BoxTag;
use crate::layout::table::{TableBox, TableCell, align_factor};
use crate::layout::text::{DecorationLine, PreparedParagraph, TextLeaf, decoration_lines};
use crate::layout::tree::sharing::ShapeReuse;
use crate::layout::tree::{
    BoxChildren, BoxId, BoxKind, Builder, CUSTOM_CELL, DATA_ROW, NodeRole, PendingPath,
    PendingText, PreparedBox,
};
use crate::navigation;
use crate::style::{Direction, NodeContext, NodeStyle, TableStyle};
use crate::table::{
    CellPlace, DataRow, DataRows, Section, TotalsContent, data_row_places, format_value,
    sum_columns, totals_cells,
};

/// Pre-resolved row, cell and text styles for one `TableStyle` body variant.
struct PreparedDataRow {
    pub(super) row: Rc<PreparedBox>,
    row_hidden: bool,
    row_vertical_align: Option<crate::style::VerticalAlign>,
    pub(super) cells: Vec<PreparedDataCell>,
    any_cell_hidden: bool,
}

struct PreparedDataCell {
    cell: Rc<PreparedBox>,
    align: f32,
    text_node: Rc<PreparedBox>,
    paragraph: Arc<PreparedParagraph>,
    fill: Fill,
    decorations: Option<Box<[DecorationLine]>>,
}

impl<'a> Builder<'a> {
    fn prepare_data_row(
        &mut self,
        shared: &[NodeStyle],
        columns: usize,
        lang: Option<&str>,
    ) -> Result<PreparedDataRow, Error> {
        let row_style = shared.first().ok_or_else(out_of_step)?;
        let row = self.prepare_box(row_style, NodeRole::TablePart);
        let row_hidden = row.style.display == Display::None;
        let row_vertical_align = self.pools.computed(row_style.computed).vertical_align;
        let mut cells = Vec::with_capacity(columns);
        let mut any_cell_hidden = false;
        for col in 0..columns {
            let cell_style = shared.get(1 + 2 * col).ok_or_else(out_of_step)?;
            let text_style = shared.get(2 + 2 * col).ok_or_else(out_of_step)?;
            let cell = self.prepare_box(cell_style, NodeRole::TablePart);
            if cell.style.display == Display::None {
                any_cell_hidden = true;
            }
            let text_node = self.prepare_box(text_style, NodeRole::Text);
            let text_id = text_style
                .text
                .ok_or_else(|| Error::new(ErrorCode::Internal, "text node without text style"))?;
            let paragraph = self.prepared_paragraph(text_id, lang);
            let resolved_text = self.pools.text(text_id);
            let decorations = decoration_lines(
                &resolved_text.decorations,
                &paragraph.style,
                self.fonts,
                &paragraph.chain,
            );
            cells.push(PreparedDataCell {
                cell,
                align: self.cell_align(cell_style, row_style),
                text_node,
                paragraph,
                fill: fill(resolved_text.color),
                decorations,
            });
        }
        Ok(PreparedDataRow {
            row,
            row_hidden,
            row_vertical_align,
            cells,
            any_cell_hidden,
        })
    }

    /// Builds the rows of the data table `table` (box `id`) and makes it a
    /// table box; see the module documentation.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn data_table<'s>(
        &mut self,
        id: BoxId,
        table: &TableNode,
        plan: &DataRows,
        table_style: &TableStyle,
        direction: Direction,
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
        // Reserve arena storage up front so large data tables avoid repeated
        // reallocations and fragmentation (especially in WebAssembly). The
        // tree starts with room for every box, those of data tables included.
        let estimated_pending = body
            .saturating_add(2)
            .saturating_mul(count)
            .min(self.text.limits.max_nodes);
        self.pending.reserve(estimated_pending);
        self.tree.texts.reserve(estimated_pending);
        let has_custom_cells = table.columns.iter().any(|column| !column.cells.is_empty());
        let prepared_variants: Vec<PreparedDataRow> = table_style
            .body_style_variants()
            .map(|variant| self.prepare_data_row(variant, count, lang))
            .collect::<Result<Vec<_>, _>>()?;
        let mut built = Built {
            table_id: id,
            styles,
            lang,
            rows: Vec::with_capacity(body.saturating_add(2)),
            cells: Vec::with_capacity(body.saturating_add(2).saturating_mul(count)),
            has_hidden_rows: false,
            has_hidden_cells: false,
            has_row_span: false,
        };
        // Summed once the body rows are built, which come before the footer.
        let mut sums = None;
        // Element rows take `children[index]`; data rows move aside.
        let elements = plan.has_elements();
        for place in plan.iter() {
            match place.row {
                DataRow::Element(child) => {
                    let Some(TableChild::Row(row)) = table.children.get(child) else {
                        return Err(out_of_step());
                    };
                    let element = ElementRow {
                        table_id: id,
                        index: child,
                        row,
                    };
                    let visual = built.rows.len();
                    let (row_id, cells) = self.element_row(
                        table,
                        &element,
                        data_row_places(row, visual),
                        built.styles,
                        built.lang,
                    )?;
                    built.push_element_row(&self.tree, row_id, place.section, cells);
                }
                DataRow::Header => {
                    let headers = table
                        .columns
                        .iter()
                        .map(|column| Cow::Owned(column.header.clone().unwrap_or_default()));
                    let row = self.data_row(0, Section::Header, headers, None, &mut built)?;
                    self.tree.node_mut(row).extras_mut().generated = Some(".columns");
                }
                DataRow::Data(row) => {
                    let texts = table
                        .columns
                        .iter()
                        .map(|column| cell_text(column, row, channel));
                    let context =
                        NodeContext::new(place.index_in_section, place.section_len, direction);
                    let variant_index = table_style
                        .body_style_index(&context)
                        .ok_or_else(out_of_step)?;
                    let prepared = &prepared_variants[variant_index];
                    let row_id = self.data_row(
                        row,
                        Section::Body,
                        texts,
                        Some((table, prepared, has_custom_cells)),
                        &mut built,
                    )?;
                    if elements {
                        self.tree.node_mut(row_id).extras_mut().generated = Some(DATA_ROW);
                    }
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
                DataRow::Totals => {
                    if let Some(totals) = &table.totals {
                        let sums = sums.get_or_insert_with(|| {
                            sum_columns(table, plan.columns(), built.values(&self.tree))
                        });
                        let label = totals.label.as_deref();
                        let totals = (label, sums.totals.as_slice());
                        self.data_totals(table, plan.columns(), totals, &mut built)?;
                    }
                }
            }
        }
        let totals = match &table.running_totals {
            Some(totals) => {
                // One entry per column of the grid, which element rows may widen.
                let widest = sums
                    .unwrap_or_else(|| sum_columns(table, plan.columns(), built.values(&self.tree)))
                    .widest;
                Some(Box::new(self.totals(
                    id,
                    table,
                    totals,
                    &widest,
                    built.styles,
                    built.lang,
                )?))
            }
            None => None,
        };
        let node = self.tree.node_mut(id);
        node.children = built.rows.iter().map(|row| row.id).collect();
        node.kind = BoxKind::Table(Box::new(TableBox {
            columns: column_widths(table_style, plan.columns()),
            rows: built.rows.into_boxed_slice(),
            cells: built.cells.into_boxed_slice(),
            repeat_header,
            // The totals row holds the grand totals: once, unless asked.
            repeat_footer: table.repeat_footer == Some(true),
            totals,
            split_rows: table.split_rows == Some(true),
            has_hidden_rows: built.has_hidden_rows,
            has_hidden_cells: built.has_hidden_cells,
            has_row_span: built.has_row_span,
            row_gap: 0.0,
            borders: None,
        }));
        Ok(())
    }

    /// One row of a data table with a cell per column showing `texts`, or
    /// a body row's custom cell of the column in `custom`; `index` is the
    /// body row.
    fn data_row<'s>(
        &mut self,
        index: usize,
        section: Section,
        texts: impl Iterator<Item = Cow<'a, str>>,
        body: Option<(&TableNode, &PreparedDataRow, bool)>,
        built: &mut Built<'_, impl Iterator<Item = &'s NodeStyle>>,
    ) -> Result<BoxId, Error> {
        let (row_id, header_row_style) = match body {
            Some((_, prepared, _)) => {
                if prepared.row_hidden {
                    built.has_hidden_rows = true;
                }
                let id = self.push_prepared(
                    &prepared.row,
                    Some(built.table_id),
                    index,
                    BoxKind::Container,
                )?;
                (id, None)
            }
            None => {
                let row_style = built.styles.next().ok_or_else(out_of_step)?;
                let id = self.push(
                    row_style,
                    NodeRole::TablePart,
                    Some(built.table_id),
                    index,
                    BoxKind::Container,
                )?;
                if self.tree.node(id).is_hidden() {
                    built.has_hidden_rows = true;
                }
                (id, Some(row_style))
            }
        };
        let visual = built.rows.len();
        let start = built.cells.len();
        if let Some((_, prepared, false)) = body {
            if prepared.any_cell_hidden {
                built.has_hidden_cells = true;
            }
            for (col, (text, cell)) in texts.zip(&prepared.cells).enumerate() {
                let cell_id =
                    self.push_prepared(&cell.cell, Some(row_id), col, BoxKind::Container)?;
                if !text.is_empty() {
                    let leaf = TextLeaf::empty(
                        Arc::clone(&cell.paragraph),
                        cell.fill,
                        cell.decorations.clone(),
                    );
                    let leaf_index = self.tree.push_text(leaf)?;
                    let text_id = self.push_prepared(
                        &cell.text_node,
                        Some(cell_id),
                        0,
                        BoxKind::Text(leaf_index),
                    )?;
                    self.pending.push(PendingText {
                        id: text_id,
                        text,
                        ends: None,
                        reuse: ShapeReuse::GeneratedCell,
                        at: PendingPath::Parent(cell_id),
                    });
                    self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                }
                built.cells.push(TableCell {
                    id: cell_id,
                    place: CellPlace {
                        row: visual,
                        col,
                        row_span: 1,
                        col_span: 1,
                    },
                    value: None,
                    align: cell.align,
                });
            }
            self.tree.node_mut(row_id).children = built.finish_row(row_id, section, start);
            return Ok(row_id);
        }
        for (col, text) in texts.enumerate() {
            let custom_cell = body
                .and_then(|(table, _, _)| table.columns.get(col))
                .and_then(|column| column.cells.get(index))
                .map(|RowChild::Cell(cell)| cell);
            let prepared_cell = body
                .filter(|_| custom_cell.is_none())
                .and_then(|(_, prepared, _)| prepared.cells.get(col));
            let (cell_id, align) = match prepared_cell {
                Some(cell) => {
                    if cell.cell.style.display == Display::None {
                        built.has_hidden_cells = true;
                    }
                    let id =
                        self.push_prepared(&cell.cell, Some(row_id), col, BoxKind::Container)?;
                    (id, cell.align)
                }
                None => {
                    let cell_style = built.styles.next().ok_or_else(out_of_step)?;
                    let id = self.push(
                        cell_style,
                        NodeRole::TablePart,
                        Some(row_id),
                        col,
                        BoxKind::Container,
                    )?;
                    if let Some(cell) = custom_cell {
                        self.background(id, cell.background, cell_style)?;
                        self.box_notes(id, &cell.notes)?;
                    }
                    if self.tree.node(id).is_hidden() {
                        built.has_hidden_cells = true;
                    }
                    let align = match (header_row_style, body) {
                        (Some(row_style), _) => self.cell_align(cell_style, row_style),
                        (None, Some((_, prepared, _))) => align_factor(
                            self.pools
                                .computed(cell_style.computed)
                                .vertical_align
                                .or(prepared.row_vertical_align),
                        ),
                        (None, None) => {
                            align_factor(self.pools.computed(cell_style.computed).vertical_align)
                        }
                    };
                    (id, align)
                }
            };
            if let Some(cell) = custom_cell {
                let extras = self.tree.node_mut(cell_id).extras_mut();
                extras.generated = Some(CUSTOM_CELL);
                extras.nav = navigation::of_part(cell.dataset.as_ref());
                if self.tagged {
                    extras.tag = Some(Box::new(BoxTag::cell(cell)));
                }
            }
            let lang = custom_cell
                .and_then(|cell: &CellNode| cell.lang.as_deref())
                .or(built.lang);
            if let Some(cell) = custom_cell.filter(|cell| !cell.children.is_empty()) {
                self.children(cell_id, &cell.children, built.styles, lang)?;
            } else if let Some(cell) = prepared_cell {
                // Empty cells have no line box, like an empty HTML cell.
                if !text.is_empty() {
                    let leaf = TextLeaf::empty(
                        Arc::clone(&cell.paragraph),
                        cell.fill,
                        cell.decorations.clone(),
                    );
                    let leaf_index = self.tree.push_text(leaf)?;
                    let text_id = self.push_prepared(
                        &cell.text_node,
                        Some(cell_id),
                        0,
                        BoxKind::Text(leaf_index),
                    )?;
                    self.pending.push(PendingText {
                        id: text_id,
                        text,
                        ends: None,
                        reuse: ShapeReuse::GeneratedCell,
                        at: PendingPath::Parent(cell_id),
                    });
                    self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                }
            } else {
                let text_style = built.styles.next().ok_or_else(out_of_step)?;
                // Empty cells have no line box, like an empty HTML cell.
                if !text.is_empty() {
                    let text_id =
                        self.text_box(cell_id, text, text_style, lang, ShapeReuse::Independent)?;
                    self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                }
            }
            built.cells.push(TableCell {
                id: cell_id,
                place: CellPlace {
                    row: visual,
                    col,
                    row_span: 1,
                    col_span: 1,
                },
                value: None,
                align,
            });
        }
        self.tree.node_mut(row_id).children = built.finish_row(row_id, section, start);
        Ok(row_id)
    }

    /// The totals row, in the footer section: the label over the columns
    /// before the first `sum` column, then the grand total of each `sum`
    /// column.
    fn data_totals<'s>(
        &mut self,
        table: &TableNode,
        columns: usize,
        (label, totals): (Option<&str>, &[i128]),
        built: &mut Built<'_, impl Iterator<Item = &'s NodeStyle>>,
    ) -> Result<(), Error> {
        let plan = totals_cells(table, columns);
        let row_style = built.styles.next().ok_or_else(out_of_step)?;
        let row_id = self.push(
            row_style,
            NodeRole::TablePart,
            Some(built.table_id),
            0,
            BoxKind::Container,
        )?;
        if self.tree.node(row_id).is_hidden() {
            built.has_hidden_rows = true;
        }
        self.tree.node_mut(row_id).extras_mut().generated = Some(".totals");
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
            if self.tree.node(cell_id).is_hidden() {
                built.has_hidden_cells = true;
            }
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
                let text_id = self.text_box(
                    cell_id,
                    Cow::Owned(text),
                    text_style,
                    built.lang,
                    ShapeReuse::Independent,
                )?;
                self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
            }
            built.cells.push(TableCell {
                id: cell_id,
                place: CellPlace {
                    row: visual,
                    col: cell.col,
                    row_span: 1,
                    col_span: cell.col_span,
                },
                value: None,
                align: self.cell_align(cell_style, row_style),
            });
        }
        self.tree.node_mut(row_id).children = built.finish_row(row_id, Section::Footer, start);
        Ok(())
    }
}

/// What body cell `row` of `column` shows: its text, or its value in the
/// column's format.
fn cell_text<'c>(
    column: &TableColumn,
    row: usize,
    channel: &'c crate::channel::Channel<'c>,
) -> Cow<'c, str> {
    if let Some(range) = column.text {
        return Cow::Borrowed(channel.text(range, row));
    }
    match column.values.and_then(|range| channel.value(range, row)) {
        Some(value) => Cow::Owned(format_value(i128::from(value), column.format.as_ref())),
        None => Cow::Borrowed(""),
    }
}
