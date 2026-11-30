//! Trivial consumer: walks the whole decoded document so that no decoder
//! work can be skipped, and computes running totals like a ledger would.

use crate::ir::{ColumnValues, Document, Element, Node, Style, Text};

/// Rows per page used for the simulated carried-forward totals.
const ROWS_PER_PAGE: usize = 50;

/// Aggregates over every decoded value.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Summary {
    pub nodes: u64,
    /// Bytes of text content, table headers and text cells.
    pub text_bytes: u64,
    /// Bytes of `className` strings and style colors.
    pub class_bytes: u64,
    pub style_sum: f64,
    pub rows: u64,
    pub amount_total: i64,
    /// Sum of the running totals carried to the next page.
    pub carried_total: i64,
}

impl Summary {
    /// One number that differs when any decoded value differs (with high
    /// probability); used to check that all formats decode the same IR.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn checksum(&self) -> f64 {
        self.nodes as f64
            + self.text_bytes as f64 * 3.0
            + self.class_bytes as f64 * 5.0
            + self.style_sum
            + self.rows as f64 * 7.0
            + self.amount_total as f64
            + self.carried_total as f64 * 0.5
    }

    fn style(&mut self, style: Option<&Style<'_>>) {
        let Some(style) = style else { return };
        for value in [
            style.width,
            style.height,
            style.padding,
            style.margin,
            style.font_size,
        ]
        .into_iter()
        .flatten()
        {
            self.style_sum += f64::from(value);
        }
        self.style_sum += style.font_weight.map_or(0.0, f64::from);
        for color in [&style.color, &style.background].into_iter().flatten() {
            self.class_bytes += color.len() as u64;
        }
    }

    fn class_name(&mut self, class_name: Option<&str>) {
        self.class_bytes += class_name.map_or(0, |value| value.len() as u64);
    }

    fn element(&mut self, element: &Element<'_>) {
        self.class_name(element.class_name.as_deref());
        self.style(element.style.as_deref());
        for child in &element.children {
            self.node(child);
        }
    }

    fn text(&mut self, text: &Text<'_>) {
        self.class_name(text.class_name.as_deref());
        self.style(text.style.as_deref());
        self.text_bytes += text.text.len() as u64;
    }

    fn node(&mut self, node: &Node<'_>) {
        self.nodes += 1;
        match node {
            Node::Page(element) | Node::View(element) => self.element(element),
            Node::Text(text) => self.text(text),
            Node::Table(table) => {
                self.class_name(table.class_name.as_deref());
                self.style(table.style.as_deref());
                self.rows += table.row_count() as u64;
                for column in &table.columns {
                    self.text_bytes += column.header.len() as u64;
                    self.style_sum += column.width.map_or(0.0, f64::from);
                    match &column.values {
                        ColumnValues::Text(values) => {
                            for value in values {
                                self.text_bytes += value.len() as u64;
                            }
                        }
                        ColumnValues::Int(values) => {
                            let mut running = 0_i64;
                            for (row, &value) in values.iter().enumerate() {
                                running = running.wrapping_add(value);
                                if (row + 1) % ROWS_PER_PAGE == 0 {
                                    self.carried_total = self.carried_total.wrapping_add(running);
                                }
                            }
                            self.amount_total = self.amount_total.wrapping_add(running);
                        }
                    }
                }
            }
        }
    }
}

/// Walks every node, string and number of `document`.
#[must_use]
pub fn consume(document: &Document<'_>) -> Summary {
    let mut summary = Summary {
        text_bytes: document
            .title
            .as_ref()
            .map_or(0, |title| title.len() as u64),
        ..Summary::default()
    };
    for page in &document.pages {
        summary.node(page);
    }
    summary
}
