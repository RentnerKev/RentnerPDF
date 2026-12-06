//! Table nodes: a table holds rows, a row holds cells, a cell holds content
//! nodes. Rows are header, body or footer rows; header rows repeat at the
//! top and footer rows at the bottom of every page the table spans.
//!
//! A data-driven table (D-09) has no children: `rows` says how many body
//! rows it has, and each column references its cells in the document's
//! columnar channel (D-06) as a `{ at, len }` range. Its header row comes
//! from the columns' `header`s and its totals row from `totals`. Both kinds
//! share the column descriptions (`width`, `align`, `sum`, `format`), the
//! running totals and the table layout.

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_keyword, wire_struct};

use super::Node;
use super::style::{Style, StyleLength, TextAlign};

/// A table: rows of cells laid out in columns. Header rows come first and
/// footer rows last, whatever their position among the children (like
/// `thead` and `tfoot`). The table fills its container's width unless its
/// style sets one.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct TableNode {
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<TableChild>>", optional))]
    pub children: Vec<TableChild>,
    /// Column descriptions in order. Columns without one (or tables
    /// without `columns`) are `auto`; the column count is the larger of
    /// this list and the widest row.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<TableColumn>>", optional))]
    pub columns: Vec<TableColumn>,
    /// Classes every cell gets before its own `className`, including the
    /// cells of generated running-total rows, for example `px-2 py-1`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub cell_class_name: Option<String>,
    /// Repeat the header rows at the top of every page the table spans.
    /// Default `true`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub repeat_header: Option<bool>,
    /// Repeat the footer rows at the bottom of every page the table spans.
    /// Default `true`; with `false` they appear once, after the last body
    /// row. Data tables: repeats the `totals` row, default `false` (it
    /// holds the grand totals).
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub repeat_footer: Option<bool>,
    /// Carried-forward and brought-forward rows with the running sums of
    /// the `sum` columns at every page break of the table.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub running_totals: Option<RunningTotals>,
    /// Lets a body row taller than the space left on a page split across
    /// pages: the content of each cell breaks like a block's and the row
    /// continues below the repeated header. Rows with `break-inside-avoid`
    /// stay whole when they fit on a page; rows that row spans join never
    /// split. Default `false`: such a row moves to the next page whole.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub split_rows: Option<bool>,
    /// Makes this a data-driven table with this many body rows, whose
    /// cells the columns reference in the document's columnar channel
    /// (`text` and `values`). Its `children` are element rows mixed in:
    /// header rows before the header row built from the columns, body rows
    /// where their `before` says, footer rows after the `totals` row.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub rows: Option<u32>,
    /// Data tables: classes of every body row, for example `odd:bg-gray-50`;
    /// `first:`, `last:`, `odd:` and `even:` count the body rows.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub row_class_name: Option<String>,
    /// Data tables: classes of the header row built from the columns'
    /// `header`s, for example `font-bold border-b`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub header_class_name: Option<String>,
    /// Data tables: a row after the body rows with the totals of the
    /// `sum` columns.
    #[cfg_attr(feature = "typescript", ts(as = "Option<TableTotals>"))]
    pub totals: Option<Box<TableTotals>>,
    /// Tailwind CSS v4 utility classes of the table box, for example `text-sm`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `table` (the default),
    /// `presentation` for a table that only arranges content (its cells'
    /// content belongs to the enclosing element) or `artifact`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Language of this subtree as a BCP 47 tag.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction: `rtl` places the first column at the right.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<super::Dir>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<super::BookmarkSetting>,
    /// Running markers set where the table starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    #[cfg_attr(
        feature = "typescript",
        ts(as = "Option<Vec<super::MarkerSet>>", optional)
    )]
    pub markers: Vec<super::MarkerSet>,
}

wire_struct!(TableNode {
    children: "children" => default,
    columns: "columns" => default,
    cell_class_name: "cellClassName" => optional,
    repeat_header: "repeatHeader" => optional,
    repeat_footer: "repeatFooter" => optional,
    running_totals: "runningTotals" => optional,
    split_rows: "splitRows" => optional,
    rows: "rows" => optional,
    row_class_name: "rowClassName" => optional,
    header_class_name: "headerClassName" => optional,
    totals: "totals" => optional,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    lang: "lang" => optional,
    dir: "dir" => optional,
    id: "id" => optional,
    bookmark: "bookmark" => optional,
    markers: "markers" => default,
});

/// A table child; `t` selects the kind.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(tag = "t", rename_all = "lowercase")
)]
pub enum TableChild {
    Row(RowNode),
}

/// The kinds of [`TableChild`] as written in `t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TableChildKind {
    Row,
}

impl ReadJson for TableChild {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        super::tagged::read(reader, |kind: TableChildKind, payload| match kind {
            TableChildKind::Row => payload.read::<RowNode>().map(Self::Row),
        })
    }
}

wire_keyword!(TableChildKind { "row" => Row });

/// One column of a table.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct TableColumn {
    /// Points as a number, or `"auto"` (default; sized by the content),
    /// a fraction of the free space such as `"1fr"`, a CSS length such as
    /// `"30mm"`, or a percentage of the table width. A column is never
    /// narrower than its longest word.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub width: Option<StyleLength>,
    /// Default text alignment of the column's cells; a cell's own classes win.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub align: Option<TextAlign>,
    /// Sum the cells' `value`s in the running totals.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub sum: Option<bool>,
    /// How the cells' `value`s and the running sums are written.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub format: Option<NumberFormat>,
    /// Data tables: the row property the column shows, for messages.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub key: Option<String>,
    /// Data tables: the text of the column's header cell.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub header: Option<String>,
    /// Data tables: classes of the column's body cells, after the table's
    /// `cellClassName`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Data tables: the column's text cells, `len` consecutive entries of
    /// the channel's `ends` from `at`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text: Option<ChannelRange>,
    /// Data tables: the column's number cells in integer minor units,
    /// `len` consecutive entries of the channel's `values` from `at`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub values: Option<ChannelRange>,
    /// Data tables: the column's body cells as element cells, one per body
    /// row, for content of their own (custom cell rendering). A cell
    /// without children shows the column's text or value; cells take no
    /// `colSpan`, `rowSpan` or `value`. Without `cells`, the column builds
    /// text cells.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<RowChild>>", optional))]
    pub cells: Vec<RowChild>,
}

wire_struct!(TableColumn {
    width: "width" => optional,
    align: "align" => optional,
    sum: "sum" => optional,
    format: "format" => optional,
    key: "key" => optional,
    header: "header" => optional,
    class_name: "className" => optional,
    text: "text" => optional,
    values: "values" => optional,
    cells: "cells" => default,
});

/// Cells in the columnar channel: `len` consecutive entries from `at`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ChannelRange {
    pub at: u32,
    pub len: u32,
}

wire_struct!(ChannelRange {
    at: "at" => required,
    len: "len" => required,
});

/// The totals row of a data table, in its footer section: the label over
/// the columns before the first `sum` column, then the total of every `sum`
/// column.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct TableTotals {
    /// For example `Total`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub label: Option<String>,
    /// Classes of the totals row, for example `font-bold border-t`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
}

wire_struct!(TableTotals {
    label: "label" => optional,
    class_name: "className" => optional,
});

/// Formats integer minor units without a locale database (D-10):
/// `{ minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }` writes
/// `123456` as `1.234,56 €`. Negative values start with `-`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct NumberFormat {
    /// Digits after the decimal separator, 0 to 18. Default 0.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub minor_units: Option<u8>,
    /// Decimal separator. Default `.`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub decimal: Option<String>,
    /// Thousands separator. Default none.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub group: Option<String>,
    /// Text before the number, after the sign.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub prefix: Option<String>,
    /// Text after the number.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub suffix: Option<String>,
}

wire_struct!(NumberFormat {
    minor_units: "minorUnits" => optional,
    decimal: "decimal" => optional,
    group: "group" => optional,
    prefix: "prefix" => optional,
    suffix: "suffix" => optional,
});

/// Running totals ("Übertrag"): at every page break inside the table, a
/// carried-forward row closes the page with the sums so far, and a
/// brought-forward row repeats them below the header on the next page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct RunningTotals {
    /// Label of the row at the bottom of a page, for example `Übertrag`.
    pub carry_forward_label: String,
    /// Label of the row at the top of the next page.
    pub brought_forward_label: String,
    /// Classes of both generated rows, for example `font-semibold bg-gray-100`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
}

wire_struct!(RunningTotals {
    carry_forward_label: "carryForwardLabel" => required,
    brought_forward_label: "broughtForwardLabel" => required,
    class_name: "className" => optional,
});

/// A table row.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct RowNode {
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<RowChild>>", optional))]
    pub children: Vec<RowChild>,
    /// A header row: placed before the body rows and repeated on every page.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub header: Option<bool>,
    /// A footer row: placed after the body rows and repeated on every page.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub footer: Option<bool>,
    /// Tailwind CSS v4 utility classes. `odd:`, `even:`, `first:` and
    /// `last:` count rows within their header, body or footer section.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Data tables: a body row goes before data row `before` (0 to
    /// `rows`); without it, after the last data row. Rows with the same
    /// place keep their order.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub before: Option<u32>,
}

wire_struct!(RowNode {
    children: "children" => default,
    header: "header" => optional,
    footer: "footer" => optional,
    class_name: "className" => optional,
    style: "style" => optional,
    before: "before" => optional,
});

/// A row child; `t` selects the kind.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(tag = "t", rename_all = "lowercase")
)]
pub enum RowChild {
    Cell(CellNode),
}

/// The kinds of [`RowChild`] as written in `t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowChildKind {
    Cell,
}

impl ReadJson for RowChild {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        super::tagged::read(reader, |kind: RowChildKind, payload| match kind {
            RowChildKind::Cell => payload.read::<CellNode>().map(Self::Cell),
        })
    }
}

wire_keyword!(RowChildKind { "cell" => Cell });

/// A table cell: a block box spanning one or more columns and rows.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[cfg_attr(feature = "typescript", ts(rename_all = "camelCase"))]
pub struct CellNode {
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Node>>", optional))]
    pub children: Vec<Node>,
    /// Columns the cell spans, 1 to 1,000. Default 1.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub col_span: Option<u16>,
    /// Rows the cell spans within its section, 1 to 65,534. Default 1.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub row_span: Option<u16>,
    /// A number in integer minor units (for example cents), at most
    /// 2^53 - 1 in magnitude. A cell without children shows it with its
    /// column's `format`; `sum` columns add it to the running totals.
    #[cfg_attr(feature = "typescript", ts(as = "Option<f64>"))]
    pub value: Option<i64>,
    /// Tailwind CSS v4 utility classes, for example `px-2 align-top`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `th` for a header cell or `td` for a
    /// data cell. Cells of header rows default to `th`, other cells to `td`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Header cells: the cells the header applies to. Default `col` in
    /// header rows and `row` elsewhere.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub scope: Option<HeaderScope>,
    /// Language of this cell as a BCP 47 tag.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of this cell's content.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<super::Dir>,
}

wire_struct!(CellNode {
    children: "children" => default,
    col_span: "colSpan" => optional,
    row_span: "rowSpan" => optional,
    value: "value" => optional,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    scope: "scope" => optional,
    lang: "lang" => optional,
    dir: "dir" => optional,
});

/// The cells a table header cell applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[cfg_attr(feature = "typescript", ts(rename_all = "lowercase"))]
pub enum HeaderScope {
    /// The cells below it in its column.
    Col,
    /// The cells beside it in its row.
    Row,
    /// Both its column and its row.
    Both,
}

wire_keyword!(HeaderScope {
    "col" => Col,
    "row" => Row,
    "both" => Both,
});
