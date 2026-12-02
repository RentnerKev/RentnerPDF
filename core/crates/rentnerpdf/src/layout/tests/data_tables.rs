//! Data-driven tables: a data table must lay out and paginate exactly like
//! the element table with the same rows and cells (scenarios and a property
//! test over random tables), satisfy the pagination invariants, and address
//! its rows with the documented IR paths.

use proptest::prelude::*;
use serde_json::{Value, json};

use super::super::paginate::Fragment;
use super::super::tree::BoxId;
use super::{Laid, invariants, try_lay_out_with_assets};
use crate::limits::Limits;

/// A cell of a data row.
#[derive(Debug, Clone)]
enum Datum {
    Text(String),
    /// Minor units; `None` is an empty cell (NaN in the channel).
    Number(Option<i64>),
}

#[derive(Debug, Clone)]
struct ColumnSpec {
    header: Option<&'static str>,
    width: &'static str,
    align: Option<&'static str>,
    class: Option<&'static str>,
    /// A number column (with a format); its cells are `Datum::Number`.
    number: bool,
    sum: bool,
}

#[derive(Debug, Clone)]
struct DataSpec {
    columns: Vec<ColumnSpec>,
    rows: Vec<Vec<Datum>>,
    row_class: Option<&'static str>,
    header_class: Option<&'static str>,
    cell_class: Option<&'static str>,
    /// The label of a data table's `totals` row (an element table's
    /// footer row); `None` leaves it out.
    totals_row: Option<&'static str>,
    /// Running totals.
    totals: bool,
    repeat_header: bool,
    repeat_footer: Option<bool>,
}

const FORMAT: &str = r#"{"minorUnits":2,"decimal":",","group":".","suffix":" €"}"#;

impl DataSpec {
    fn column_json(&self, data: bool) -> Vec<Value> {
        self.columns
            .iter()
            .map(|column| {
                let mut value = json!({ "width": column.width });
                if let Some(align) = column.align {
                    value["align"] = json!(align);
                }
                if column.number {
                    value["format"] = serde_json::from_str(FORMAT).unwrap_or_default();
                }
                if column.sum {
                    value["sum"] = json!(true);
                }
                if data {
                    if let Some(header) = column.header {
                        value["header"] = json!(header);
                    }
                    if let Some(class) = column.class {
                        value["className"] = json!(class);
                    }
                }
                value
            })
            .collect()
    }

    fn common(&self, table: &mut Value) {
        if let Some(class) = self.cell_class {
            table["cellClassName"] = json!(class);
        }
        table["repeatHeader"] = json!(self.repeat_header);
        if let Some(repeat) = self.repeat_footer {
            table["repeatFooter"] = json!(repeat);
        }
        if self.totals {
            table["runningTotals"] = json!({
                "carryForwardLabel": "Übertrag",
                "broughtForwardLabel": "Übertrag",
                "className": "font-bold",
            });
        }
    }

    /// The data table and the channel buffers `[text, ends, values]`.
    fn data(&self) -> (Value, Vec<Vec<u8>>) {
        let mut text = String::new();
        let mut ends = Vec::new();
        let mut values = Vec::new();
        let mut end = 0_u32;
        let mut columns = self.column_json(true);
        for (col, column) in self.columns.iter().enumerate() {
            let mut cells = 0_u32;
            let at = if column.number {
                values.len() / 8
            } else {
                ends.len() / 4
            };
            for row in &self.rows {
                match &row[col] {
                    Datum::Text(cell) => {
                        text.push_str(cell);
                        end += u32::try_from(cell.encode_utf16().count()).unwrap_or(0);
                        ends.extend_from_slice(&end.to_le_bytes());
                    }
                    #[allow(clippy::cast_precision_loss, reason = "small test values")]
                    Datum::Number(value) => {
                        let value = value.map_or(f64::NAN, |value| value as f64);
                        values.extend_from_slice(&value.to_le_bytes());
                    }
                }
                cells += 1;
            }
            let field = if column.number { "values" } else { "text" };
            columns[col][field] = json!({ "at": at, "len": cells });
        }
        let mut table = json!({
            "t": "table",
            "rows": self.rows.len(),
            "columns": columns,
        });
        if let Some(class) = self.row_class {
            table["rowClassName"] = json!(class);
        }
        if let Some(class) = self.header_class {
            table["headerClassName"] = json!(class);
        }
        if let Some(label) = self.totals_row {
            table["totals"] = json!({ "label": label, "className": "border-t" });
        }
        self.common(&mut table);
        (table, vec![text.into_bytes(), ends, values])
    }

    /// The element table with the same rows and cells.
    fn element(&self) -> Value {
        let class =
            |class: Option<&str>| class.map_or(json!({}), |class| json!({ "className": class }));
        let mut children = Vec::new();
        if self.columns.iter().any(|column| column.header.is_some()) {
            let mut row = class(self.header_class);
            row["t"] = json!("row");
            row["header"] = json!(true);
            row["children"] = self
                .columns
                .iter()
                .map(|column| match column.header {
                    Some(header) if !header.is_empty() => {
                        json!({ "t": "cell", "children": [{ "t": "text", "text": header }] })
                    }
                    _ => json!({ "t": "cell" }),
                })
                .collect();
            children.push(row);
        }
        for data in &self.rows {
            let mut row = class(self.row_class);
            row["t"] = json!("row");
            row["children"] = self
                .columns
                .iter()
                .zip(data)
                .map(|(column, datum)| {
                    let mut cell = class(column.class);
                    cell["t"] = json!("cell");
                    match datum {
                        Datum::Text(text) if !text.is_empty() => {
                            cell["children"] = json!([{ "t": "text", "text": text }]);
                        }
                        Datum::Number(Some(value)) => cell["value"] = json!(value),
                        Datum::Text(_) | Datum::Number(None) => {}
                    }
                    cell
                })
                .collect();
            children.push(row);
        }
        if let Some(label) = self.totals_row {
            let first_sum = self
                .columns
                .iter()
                .position(|column| column.sum)
                .unwrap_or(self.columns.len());
            let mut cells = Vec::new();
            if first_sum > 0 {
                cells.push(json!({
                    "t": "cell",
                    "colSpan": first_sum,
                    "children": [{ "t": "text", "text": label }],
                }));
            }
            for (col, column) in self.columns.iter().enumerate().skip(first_sum) {
                if column.sum {
                    let total: i64 = self
                        .rows
                        .iter()
                        .filter_map(|row| match row[col] {
                            Datum::Number(value) => value,
                            Datum::Text(_) => None,
                        })
                        .sum();
                    cells.push(json!({ "t": "cell", "value": total }));
                } else {
                    cells.push(json!({ "t": "cell" }));
                }
            }
            children.push(json!({
                "t": "row",
                "footer": true,
                "className": "border-t",
                "children": cells,
            }));
        }
        let mut table = json!({
            "t": "table",
            "columns": self.column_json(false),
            "children": children,
        });
        self.common(&mut table);
        // Data tables write their totals row once unless asked otherwise.
        if self.repeat_footer.is_none() {
            table["repeatFooter"] = json!(false);
        }
        table
    }
}

/// A document of `height`-point pages with `before` above the table.
fn document(height: u16, before: usize, table: Value, channel: bool) -> String {
    templated(height, before, table, channel, false)
}

/// Like [`document`], with a page header and a footer with the page number
/// when `regions` is set.
fn templated(height: u16, before: usize, table: Value, channel: bool, regions: bool) -> String {
    let mut children: Vec<Value> = (0..before)
        .map(|index| json!({ "t": "text", "text": format!("Absatz {index}") }))
        .collect();
    children.push(table);
    let mut document = json!({
        "v": 1,
        "pages": [{
            "size": { "width": 300, "height": height },
            "className": "p-[10pt] text-[9pt] leading-[11pt]",
            "children": children,
        }],
    });
    if channel {
        document["channel"] = json!({ "text": 0, "ends": 1, "values": 2 });
    }
    if regions {
        document["pages"][0]["header"] =
            json!({ "t": "text", "text": "Journal", "className": "mb-[4pt]" });
        document["pages"][0]["footer"] = json!({
            "t": "text",
            "text": ["Seite ", { "t": "pageNumber" }, " von ", { "t": "totalPages" }],
        });
    }
    document.to_string()
}

/// Lays out `spec` as a data table and as an element table.
fn both(spec: &DataSpec, height: u16, before: usize) -> (Laid, Laid) {
    let (table, buffers) = spec.data();
    let data = try_lay_out_with_assets(
        &document(height, before, table, true),
        buffers,
        &Limits::default(),
    )
    .unwrap_or_else(|error| panic!("data table: {error}"));
    let element = try_lay_out_with_assets(
        &document(height, before, spec.element(), false),
        Vec::new(),
        &Limits::default(),
    )
    .unwrap_or_else(|error| panic!("element table: {error}"));
    (data, element)
}

/// Both layouts have the same boxes on the same pages at the same places.
fn same_layout(data: &Laid, element: &Laid) -> Result<(), String> {
    if data.tree.nodes.len() != element.tree.nodes.len() {
        return Err(format!(
            "{} boxes in the data table's tree, {} in the element table's",
            data.tree.nodes.len(),
            element.tree.nodes.len()
        ));
    }
    if data.page_count() != element.page_count() {
        return Err(format!(
            "{} pages for the data table, {} for the element table",
            data.page_count(),
            element.page_count()
        ));
    }
    for (index, (left, right)) in data
        .pagination
        .pages
        .iter()
        .zip(&element.pagination.pages)
        .enumerate()
    {
        let describe = |fragments: &[Fragment]| -> Vec<String> {
            fragments
                .iter()
                .map(|fragment| {
                    format!(
                        "{} {:.3} {:.3} {:.3} {:?}",
                        fragment.node.index(),
                        fragment.x,
                        fragment.y,
                        fragment.height,
                        fragment.kind
                    )
                })
                .collect()
        };
        let (left, right) = (describe(&left.fragments), describe(&right.fragments));
        if left != right {
            return Err(format!(
                "page {index} differs:\ndata    {left:?}\nelement {right:?}"
            ));
        }
    }
    Ok(())
}

impl Laid {
    /// Pages on which box `id` has a fragment.
    fn pages_with(&self, id: BoxId) -> Vec<usize> {
        self.pagination
            .pages
            .iter()
            .enumerate()
            .filter(|(_, page)| page.fragments.iter().any(|fragment| fragment.node == id))
            .map(|(index, _)| index)
            .collect()
    }
}

fn text(value: &str) -> Datum {
    Datum::Text(value.to_owned())
}

fn ledger(rows: usize) -> DataSpec {
    DataSpec {
        columns: vec![
            ColumnSpec {
                header: Some("Datum"),
                width: "auto",
                align: None,
                class: None,
                number: false,
                sum: false,
            },
            ColumnSpec {
                header: Some("Buchungstext"),
                width: "1fr",
                align: None,
                class: Some("text-gray-700"),
                number: false,
                sum: false,
            },
            ColumnSpec {
                header: Some("Betrag"),
                width: "60pt",
                align: Some("right"),
                class: Some("font-bold"),
                number: true,
                sum: true,
            },
        ],
        rows: (0..rows)
            .map(|row| {
                vec![
                    text(&format!("{:02}.12.2026", row % 28 + 1)),
                    text(if row % 5 == 0 {
                        "Überweisung mit längerem Verwendungszweck für die Lieferung"
                    } else {
                        "Lastschrift"
                    }),
                    Datum::Number(if row % 7 == 3 {
                        None
                    } else {
                        Some(i64::try_from(row).unwrap_or(0) * 1_234 - 5_000)
                    }),
                ]
            })
            .collect(),
        row_class: Some("odd:bg-[#eee] border-b"),
        header_class: Some("font-bold border-b"),
        cell_class: Some("px-[2pt] py-[1pt]"),
        totals_row: Some("Summe"),
        totals: true,
        repeat_header: true,
        repeat_footer: None,
    }
}

#[test]
fn a_ledger_paginates_like_the_element_table() {
    let (data, element) = both(&ledger(60), 260, 1);
    assert!(data.page_count() > 2, "{} pages", data.page_count());
    same_layout(&data, &element).unwrap();
    invariants::check(&data).unwrap();
}

#[test]
fn a_ledger_between_header_and_footer_paginates_like_the_element_table() {
    let spec = ledger(60);
    let (table, buffers) = spec.data();
    let data = try_lay_out_with_assets(
        &templated(300, 1, table, true, true),
        buffers,
        &Limits::default(),
    )
    .unwrap_or_else(|error| panic!("data table: {error}"));
    let element = try_lay_out_with_assets(
        &templated(300, 1, spec.element(), false, true),
        Vec::new(),
        &Limits::default(),
    )
    .unwrap_or_else(|error| panic!("element table: {error}"));
    assert!(data.page_count() > 2, "{} pages", data.page_count());
    same_layout(&data, &element).unwrap();
    invariants::check(&data).unwrap();
}

#[test]
fn rows_have_the_documented_paths() {
    let (data, _) = both(&ledger(30), 260, 1);
    let table = "pages[0].children[1]";
    let header = data.node(&format!("{table}.columns"));
    assert_eq!(data.tree.node(header).children.len(), 3);
    let first = data.node(&format!("{table}.children[0]"));
    let last = data.node(&format!("{table}.children[29]"));
    assert!(first < last);
    let totals = data.node(&format!("{table}.totals"));
    // The totals row is placed once, on the last page.
    let pages = data.pages_with(totals);
    assert_eq!(pages, vec![data.page_count() - 1]);
    let cell = data.node(&format!("{table}.children[3].children[1]"));
    assert_eq!(
        data.tree.node(cell).parent,
        Some(data.node(&format!("{table}.children[3]")))
    );
}

#[test]
fn a_repeated_totals_row_shows_the_grand_total_on_every_page() {
    let mut spec = ledger(40);
    spec.repeat_footer = Some(true);
    let (data, element) = both(&spec, 260, 0);
    same_layout(&data, &element).unwrap();
    let totals = data.node("pages[0].children[0].totals");
    assert_eq!(
        data.pages_with(totals),
        (0..data.page_count()).collect::<Vec<_>>()
    );
}

#[test]
fn empty_and_unicode_cells_match_element_cells() {
    let mut spec = ledger(0);
    spec.totals_row = None;
    spec.totals = false;
    spec.columns[2].sum = false;
    spec.rows = vec![
        vec![text(""), text("Grüße 😀 – 日本"), Datum::Number(None)],
        vec![text("x"), text(""), Datum::Number(Some(-1))],
        vec![text(""), text(""), Datum::Number(None)],
    ];
    spec.columns[0].header = None;
    let (data, element) = both(&spec, 400, 0);
    same_layout(&data, &element).unwrap();
}

#[test]
fn a_table_without_headers_has_no_header_row() {
    let mut spec = ledger(12);
    for column in &mut spec.columns {
        column.header = None;
    }
    let (data, element) = both(&spec, 200, 0);
    same_layout(&data, &element).unwrap();
    let table = data.tree.node(data.node("pages[0].children[0]"));
    let first = data.node("pages[0].children[0].children[0]");
    assert_eq!(table.children.first(), Some(&first));
}

const WORDS: &[&str] = &[
    "Rechnung",
    "Übertrag",
    "a",
    "Lieferung",
    "net",
    "Kundennummer",
    "tax",
];
const ROW_CLASSES: &[&str] = &["", "odd:bg-[#eee]", "py-[2pt] border-b", "even:text-[11pt]"];
const COLUMN_CLASSES: &[&str] = &["", "font-bold", "px-[3pt]", "text-[8pt]"];
const WIDTHS: &[&str] = &["auto", "1fr", "40pt", "25%"];

fn column() -> impl Strategy<Value = ColumnSpec> {
    (
        prop::option::of(prop::sample::select(&["Spalte", "Betrag", ""][..])),
        prop::sample::select(WIDTHS),
        prop::option::of(prop::sample::select(&["right", "center"][..])),
        prop::option::of(prop::sample::select(COLUMN_CLASSES)),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(header, width, align, class, number, sum)| ColumnSpec {
            header,
            width,
            align,
            class,
            number,
            sum: number && sum,
        })
}

fn datum(number: bool) -> BoxedStrategy<Datum> {
    if number {
        prop::option::weighted(0.85, -200_000_i64..200_000)
            .prop_map(Datum::Number)
            .boxed()
    } else {
        prop::collection::vec(prop::sample::select(WORDS), 0..8)
            .prop_map(|words| Datum::Text(words.join(" ")))
            .boxed()
    }
}

fn spec() -> impl Strategy<Value = DataSpec> {
    prop::collection::vec(column(), 1..5)
        .prop_flat_map(|columns| {
            let row: Vec<_> = columns.iter().map(|column| datum(column.number)).collect();
            (
                Just(columns),
                prop::collection::vec(row, 0..30),
                prop::option::of(prop::sample::select(ROW_CLASSES)),
                any::<bool>(),
                any::<bool>(),
                any::<bool>(),
                prop::option::of(any::<bool>()),
            )
        })
        .prop_map(
            |(columns, rows, row_class, totals_row, totals, repeat_header, repeat_footer)| {
                let summed = columns.iter().any(|column| column.sum);
                DataSpec {
                    columns,
                    rows,
                    row_class,
                    header_class: Some("font-bold"),
                    cell_class: Some("px-[2pt]"),
                    totals_row: (totals_row && summed).then_some("Summe"),
                    totals: totals && summed,
                    repeat_header,
                    repeat_footer,
                }
            },
        )
}

proptest! {
    #![proptest_config(super::properties::config())]

    #[test]
    fn data_tables_paginate_like_element_tables(
        spec in spec(),
        height in 90_u16..320,
        before in 0_usize..4,
    ) {
        let (data, element) = both(&spec, height, before);
        if let Err(message) = same_layout(&data, &element) {
            return Err(TestCaseError::fail(format!("{message}\n{spec:?}")));
        }
        if let Err(message) = invariants::check(&data) {
            return Err(TestCaseError::fail(format!("{message}\n{spec:?}")));
        }
    }
}
