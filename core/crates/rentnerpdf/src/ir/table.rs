//! Table nodes: a table holds rows, a row holds cells, a cell holds content
//! nodes. Rows are header, body or footer rows; header rows repeat at the
//! top and footer rows at the bottom of every page the table spans.
//!
//! The column descriptions (`width`, `align`, `sum`, `format`) and running
//! totals are shared with the data-driven tables of Phase 2 round 2, whose
//! columns add data keys and headers on top.

use serde::Deserialize;

use super::Node;
use super::style::{Style, StyleLength, TextAlign};

/// A table: rows of cells laid out in columns. Header rows come first and
/// footer rows last, whatever their position among the children (like
/// `thead` and `tfoot`). The table fills its container's width unless its
/// style sets one.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TableNode {
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<TableChild>>", optional))]
    pub children: Vec<TableChild>,
    /// Column descriptions in order. Columns without one (or tables
    /// without `columns`) are `auto`; the column count is the larger of
    /// this list and the widest row.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<TableColumn>>", optional))]
    pub columns: Vec<TableColumn>,
    /// Classes every cell gets before its own `className`, including the
    /// cells of generated running-total rows, for example `px-2 py-1`.
    pub cell_class_name: Option<String>,
    /// Repeat the header rows at the top of every page the table spans.
    /// Default `true`.
    pub repeat_header: Option<bool>,
    /// Repeat the footer rows at the bottom of every page the table spans.
    /// Default `true`; with `false` they appear once, after the last body row.
    pub repeat_footer: Option<bool>,
    /// Carried-forward and brought-forward rows with the running sums of
    /// the `sum` columns at every page break of the table.
    pub running_totals: Option<RunningTotals>,
    /// Tailwind CSS v4 utility classes of the table box, for example `text-sm`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Style>,
    /// Structure role for tagged PDF (used from Phase 5).
    pub role: Option<String>,
    /// Language of this subtree as a BCP 47 tag.
    pub lang: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    pub id: Option<String>,
    pub bookmark: Option<super::Bookmark>,
}

/// A table child; `t` selects the kind.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum TableChild {
    Row(RowNode),
}

/// One column of a table.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TableColumn {
    /// Points as a number, or `"auto"` (default; sized by the content),
    /// a fraction of the free space such as `"1fr"`, a CSS length such as
    /// `"30mm"`, or a percentage of the table width. A column is never
    /// narrower than its longest word.
    pub width: Option<StyleLength>,
    /// Default text alignment of the column's cells; a cell's own classes win.
    pub align: Option<TextAlign>,
    /// Sum the cells' `value`s in the running totals.
    pub sum: Option<bool>,
    /// How the cells' `value`s and the running sums are written.
    pub format: Option<NumberFormat>,
}

/// Formats integer minor units without a locale database (D-10):
/// `{ minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }` writes
/// `123456` as `1.234,56 €`. Negative values start with `-`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NumberFormat {
    /// Digits after the decimal separator, 0 to 18. Default 0.
    pub minor_units: Option<u8>,
    /// Decimal separator. Default `.`.
    pub decimal: Option<String>,
    /// Thousands separator. Default none.
    pub group: Option<String>,
    /// Text before the number, after the sign.
    pub prefix: Option<String>,
    /// Text after the number.
    pub suffix: Option<String>,
}

/// Running totals ("Übertrag"): at every page break inside the table, a
/// carried-forward row closes the page with the sums so far, and a
/// brought-forward row repeats them below the header on the next page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RunningTotals {
    /// Label of the row at the bottom of a page, for example `Übertrag`.
    pub carry_forward_label: String,
    /// Label of the row at the top of the next page.
    pub brought_forward_label: String,
    /// Classes of both generated rows, for example `font-semibold bg-gray-100`.
    pub class_name: Option<String>,
}

/// A table row.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RowNode {
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<RowChild>>", optional))]
    pub children: Vec<RowChild>,
    /// A header row: placed before the body rows and repeated on every page.
    pub header: Option<bool>,
    /// A footer row: placed after the body rows and repeated on every page.
    pub footer: Option<bool>,
    /// Tailwind CSS v4 utility classes. `odd:`, `even:`, `first:` and
    /// `last:` count rows within their header, body or footer section.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Style>,
}

/// A row child; `t` selects the kind.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum RowChild {
    Cell(CellNode),
}

/// A table cell: a block box spanning one or more columns and rows.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CellNode {
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Node>>", optional))]
    pub children: Vec<Node>,
    /// Columns the cell spans, 1 to 1,000. Default 1.
    pub col_span: Option<u16>,
    /// Rows the cell spans within its section, 1 to 65,534. Default 1.
    pub row_span: Option<u16>,
    /// A number in integer minor units (for example cents), at most
    /// 2^53 - 1 in magnitude. A cell without children shows it with its
    /// column's `format`; `sum` columns add it to the running totals.
    #[cfg_attr(feature = "typescript", ts(as = "Option<f64>"))]
    pub value: Option<i64>,
    /// Tailwind CSS v4 utility classes, for example `px-2 align-top`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Style>,
    /// Structure role for tagged PDF, for example `th` (used from Phase 5).
    pub role: Option<String>,
    /// Language of this cell as a BCP 47 tag.
    pub lang: Option<String>,
}
