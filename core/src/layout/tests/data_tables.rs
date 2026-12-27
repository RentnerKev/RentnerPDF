//! Data-driven tables: a data table must lay out and paginate exactly like
//! the element table with the same rows and cells (scenarios and a property
//! test over random tables), satisfy the pagination invariants, and address
//! its rows with the documented IR paths.

use proptest::prelude::*;
use serde_json::{Value, json};

use super::super::paginate::{Fragment, FragmentKind};
use super::super::tree::BoxId;
use super::{Laid, invariants, text_node, try_lay_out_with_assets};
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
    class: Option<&'static str>,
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
        if let Some(class) = self.class {
            table["className"] = json!(class);
        }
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
        class: None,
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
fn generated_body_rows_share_templates_without_losing_their_box_count() {
    let styled_ledger = |rows| {
        let (table, _) = ledger(rows).data();
        let document =
            crate::ir::Document::from_json(templated(300, 0, table, true, true).as_bytes())
                .expect("data table document");
        let (styles, _) =
            crate::style::style_document(&document, &super::STYLES, true).expect("valid styles");
        styles
    };
    let short = styled_ledger(5);
    let long = styled_ledger(500);
    assert_eq!(short.pages[0].nodes.len(), long.pages[0].nodes.len());
    // Each generated row still adds a row box and two styles per column.
    assert_eq!(long.box_count - short.box_count, (500 - 5) * (1 + 2 * 3));
}

#[test]
fn repeated_cells_share_shaping_only_with_the_same_prepared_style() {
    let mut spec = ledger(72);
    spec.columns.truncate(2);
    spec.columns[0].header = None;
    spec.columns[1].header = None;
    spec.columns[1].class = Some("uppercase");
    spec.rows = (0..72).map(|_| vec![text("Büro"), text("Büro")]).collect();
    spec.totals_row = None;
    spec.totals = false;
    let (table, assets) = spec.data();
    let ir = document(260, 0, table, true);
    let laid = try_lay_out_with_assets(&ir, assets, &Limits::default()).unwrap();
    let leaves = laid.tree.texts.iter();
    let mut regular = None;
    let mut uppercase = None;
    let mut count = 0;
    for leaf in leaves {
        let shaped = leaf.shaped();
        let group = match shaped.paragraph.text.as_str() {
            "Büro" => &mut regular,
            "BÜRO" => &mut uppercase,
            text => panic!("unexpected text {text:?}"),
        };
        assert!(std::ptr::eq(*group.get_or_insert(shaped), shaped));
        count += 1;
    }
    assert_eq!(count, 144);
    assert!(regular.is_some());
    assert!(uppercase.is_some());

    // This Greek letter occupies two UTF-8 bytes before uppercasing and
    // six after. Report the first failing cell even when duplicates share
    // its shaping result.
    spec.rows = (0..72)
        .map(|_| vec![text("\u{390}"), text("\u{390}")])
        .collect();
    let (table, assets) = spec.data();
    let ir = document(260, 0, table, true);
    let limits = Limits {
        max_text_bytes: 4,
        ..Limits::default()
    };
    let error = try_lay_out_with_assets(&ir, assets, &limits)
        .err()
        .expect("uppercase text exceeds the shaping limit");
    assert_eq!(error.code(), crate::ErrorCode::LimitExceeded);
    assert_eq!(
        error.path(),
        Some("pages[0].children[0].children[0].children[1]")
    );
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

/// The element rows mixed into a ledger: a header row above the column
/// headers, body rows before data rows 0 and 10 and after the last one,
/// and a footer row below the totals row; with the amount they add.
fn mixed_rows() -> (Vec<Value>, i64) {
    let rows = vec![
        json!({ "t": "row", "footer": true, "children": [
            { "t": "cell", "colSpan": 3, "children": [text_node("Alle Beträge in Euro")] },
        ] }),
        json!({ "t": "row", "header": true, "className": "bg-[#ddd]", "children": [
            { "t": "cell", "colSpan": 3, "children": [text_node("Konto 4711")] },
        ] }),
        json!({ "t": "row", "before": 10, "children": [
            { "t": "cell", "colSpan": 2, "children": [text_node("Zwischenstand")] },
            { "t": "cell" },
        ] }),
        json!({ "t": "row", "before": 0, "className": "italic", "children": [
            { "t": "cell", "colSpan": 2, "children": [text_node("Vortrag")] },
            { "t": "cell", "value": 10_000 },
        ] }),
        json!({ "t": "row", "children": [
            { "t": "cell", "children": [text_node("Nachtrag")] },
            { "t": "cell", "children": [text_node("Korrektur")] },
            { "t": "cell", "value": -250 },
        ] }),
    ];
    (rows, 10_000 - 250)
}

/// Lays out a data table and the element table with the same rows.
fn lay_out_pair(data: (Value, Vec<Vec<u8>>), element: Value, height: u16) -> (Laid, Laid) {
    let (table, buffers) = data;
    let data = try_lay_out_with_assets(
        &document(height, 1, table, true),
        buffers,
        &Limits::default(),
    )
    .unwrap_or_else(|error| panic!("data table: {error}"));
    let element = try_lay_out_with_assets(
        &document(height, 1, element, false),
        Vec::new(),
        &Limits::default(),
    )
    .unwrap_or_else(|error| panic!("element table: {error}"));
    (data, element)
}

#[test]
fn element_rows_mix_into_the_data_rows_like_an_element_table() {
    let spec = ledger(30);
    let (rows, added) = mixed_rows();
    let (mut table, buffers) = spec.data();
    table["children"] = json!(rows);
    // The element table lists the same rows in visual order.
    let mut element = spec.element();
    let mut children = element["children"].as_array().cloned().unwrap_or_default();
    let mut totals = children.pop().unwrap_or_default();
    let sum = totals["children"][1]["value"].as_i64().unwrap_or(0);
    totals["children"][1]["value"] = json!(sum + added);
    let plain = |index: usize| {
        let mut row = rows[index].clone();
        if let Some(row) = row.as_object_mut() {
            row.remove("before");
        }
        row
    };
    children.insert(0, plain(1));
    children.insert(2, plain(3));
    children.insert(13, plain(2));
    children.push(plain(4));
    children.push(totals);
    children.push(plain(0));
    element["children"] = json!(children);
    let (data, element) = lay_out_pair((table, buffers), element, 260);
    assert!(data.page_count() > 2, "{} pages", data.page_count());
    same_layout(&data, &element).unwrap();
    invariants::check(&data).unwrap();
    // Paths: element rows keep `children[index]`, data rows move aside.
    let table = "pages[0].children[1]";
    let vortrag = data.node(&format!("{table}.children[3]"));
    let row_0 = data.node(&format!("{table}.rows[0]"));
    let row_29 = data.node(&format!("{table}.rows[29]"));
    assert!(vortrag < row_0 && row_0 < row_29);
    data.node(&format!("{table}.rows[3].children[1].children[0]"));
}

#[test]
fn hidden_rows_add_nothing_to_the_totals() {
    // Every other body row is hidden, and so is an element row with a
    // large amount.
    let mut spec = ledger(30);
    spec.row_class = Some("even:hidden");
    let (mut table, buffers) = spec.data();
    table["children"] = json!([{ "t": "row", "before": 5, "className": "hidden", "children": [
        { "t": "cell", "colSpan": 2, "children": [text_node("Storno")] },
        { "t": "cell", "value": 1_000_000_000_i64 },
    ] }]);
    let laid = try_lay_out_with_assets(&document(260, 1, table, true), buffers, &Limits::default())
        .unwrap_or_else(|error| panic!("data table: {error}"));
    let table = "pages[0].children[1]";
    let row = |index: usize| laid.node(&format!("{table}.rows[{index}]"));
    let visible: Vec<usize> = (0..30)
        .filter(|&index| !laid.tree.node(row(index)).is_hidden())
        .collect();
    assert!(!visible.is_empty() && visible.len() < 30, "{visible:?}");
    let amount = |index: usize| match spec.rows[index][2] {
        Datum::Number(value) => i128::from(value.unwrap_or(0)),
        Datum::Text(_) => 0,
    };
    // The totals row shows the grand total of the visible rows.
    let total = visible.iter().map(|&index| amount(index)).sum::<i128>();
    let format = crate::ir::NumberFormat {
        minor_units: Some(2),
        decimal: Some(",".into()),
        group: Some(".".into()),
        prefix: None,
        suffix: Some(" €".into()),
    };
    let totals = laid.tree.node(laid.node(&format!("{table}.totals")));
    let sum = laid.tree.node(totals.children[1]).children[0];
    assert_eq!(
        laid.tree
            .text(sum)
            .map(|leaf| leaf.shaped().paragraph.text.as_str()),
        Some(crate::table::format_value(total, Some(&format)).as_str())
    );
    // The carried-forward rows show the visible rows placed so far.
    let carried: Vec<(usize, i128)> = laid
        .pagination
        .pages
        .iter()
        .enumerate()
        .filter_map(|(page, fragments)| {
            fragments
                .fragments
                .iter()
                .rev()
                .find_map(|fragment| match &fragment.kind {
                    FragmentKind::Totals { sums, .. } => Some((page, sums[2])),
                    _ => None,
                })
        })
        .filter(|&(page, _)| page + 1 < laid.page_count())
        .collect();
    assert!(!carried.is_empty());
    for (page, sum) in carried {
        let expected = visible
            .iter()
            .filter(|&&index| {
                laid.pages_with(row(index))
                    .first()
                    .is_some_and(|&first| first <= page)
            })
            .map(|&index| amount(index))
            .sum::<i128>();
        assert_eq!(sum, expected, "page {page}");
    }
}

#[test]
fn custom_cells_show_their_own_content_like_element_cells() {
    let spec = ledger(12);
    let (mut table, buffers) = spec.data();
    let custom = |row: usize| match row % 3 {
        0 => json!({ "t": "cell", "className": "italic", "children": [{
            "t": "view",
            "className": "flex justify-between",
            "children": [text_node("Lastschrift"), text_node(&format!("#{row}"))],
        }] }),
        // Without children: the column's text, with the cell's classes.
        1 => json!({ "t": "cell", "className": "text-[8pt]" }),
        _ => json!({ "t": "cell", "children": [text_node(&format!("Eigene Zelle {row}"))] }),
    };
    table["columns"][1]["cells"] = (0..12).map(custom).collect();
    let mut element = spec.element();
    for row in 0..12 {
        let cell = &mut element["children"][row + 1]["children"][1];
        let mut own = custom(row);
        own["className"] = json!(
            format!(
                "text-gray-700 {}",
                own["className"].as_str().unwrap_or_default()
            )
            .trim_end()
        );
        if own.get("children").is_none() {
            own["children"] = cell["children"].clone();
        }
        *cell = own;
    }
    let (data, element) = lay_out_pair((table, buffers), element, 200);
    same_layout(&data, &element).unwrap();
    invariants::check(&data).unwrap();
    let table = "pages[0].children[1]";
    let cell = data.node(&format!("{table}.columns[1].cells[0]"));
    assert_eq!(
        data.tree.node(cell).parent,
        Some(data.node(&format!("{table}.children[0]")))
    );
    data.node(&format!(
        "{table}.columns[1].cells[0].children[0].children[1]"
    ));
    data.node(&format!("{table}.columns[1].cells[2].children[0]"));
}

/// A change to the ledger table of a validation case.
type Change<'a> = Box<dyn FnOnce(&mut Value) + 'a>;

/// The error of laying out the ledger table changed by `change`.
fn data_error(change: impl FnOnce(&mut Value)) -> crate::Error {
    let (mut table, buffers) = ledger(3).data();
    change(&mut table);
    match try_lay_out_with_assets(&document(300, 0, table, true), buffers, &Limits::default()) {
        Ok(_) => panic!("laid out"),
        Err(error) => error,
    }
}

#[test]
fn element_rows_and_custom_cells_are_validated() {
    let row = |extra: Value| {
        let mut row = json!({ "t": "row", "children": [{ "t": "cell" }] });
        if let (Some(row), Some(extra)) = (row.as_object_mut(), extra.as_object()) {
            row.extend(extra.clone());
        }
        row
    };
    let cases: Vec<(Change<'_>, &str, &str)> = vec![
        (
            Box::new(|table| table["children"] = json!([row(json!({ "before": 4 }))])),
            "pages[0].children[0].children[0].before",
            "3 data rows",
        ),
        (
            Box::new(|table| {
                table["children"] = json!([row(json!({ "header": true, "before": 0 }))]);
            }),
            "pages[0].children[0].children[0].before",
            "body rows",
        ),
        (
            Box::new(|table| {
                table["children"] =
                    json!([{ "t": "row", "children": [{ "t": "cell", "rowSpan": 2 }] }]);
            }),
            "pages[0].children[0].children[0].children[0].rowSpan",
            "one row",
        ),
        (
            Box::new(|table| table["columns"][1]["cells"] = json!([{ "t": "cell" }])),
            "pages[0].children[0].columns[1].cells",
            "1 cells",
        ),
        (
            Box::new(|table| {
                table["columns"][0]["cells"] =
                    json!([{ "t": "cell" }, { "t": "cell", "value": 1 }, { "t": "cell" }]);
            }),
            "pages[0].children[0].columns[0].cells[1].value",
            "`value`",
        ),
    ];
    for (change, path, message) in cases {
        let error = data_error(change);
        assert_eq!(error.path(), Some(path), "{error}");
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn element_tables_reject_the_fields_of_data_tables() {
    let json = json!({
        "v": 1,
        "pages": [{ "children": [{
            "t": "table",
            "columns": [{ "cells": [] }, { "cells": [{ "t": "cell" }] }],
            "children": [{ "t": "row", "children": [{ "t": "cell" }] }],
        }] }],
    });
    let error = super::try_lay_out(&json.to_string(), &Limits::default()).err();
    let error = error.expect("cells on an element table");
    assert_eq!(error.path(), Some("pages[0].children[0].columns[1].cells"));
    let json = json!({
        "v": 1,
        "pages": [{ "children": [{
            "t": "table",
            "children": [{ "t": "row", "before": 0, "children": [{ "t": "cell" }] }],
        }] }],
    });
    let error = super::try_lay_out(&json.to_string(), &Limits::default()).err();
    let error = error.expect("before on an element table");
    assert_eq!(
        error.path(),
        Some("pages[0].children[0].children[0].before")
    );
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
const ROW_CLASSES: &[&str] = &[
    "",
    "odd:bg-[#eee]",
    "py-[2pt] border-b",
    "even:text-[11pt]",
    "divide-x-[2pt]",
    "odd:divide-x divide-red-500",
];
const TABLE_CLASSES: &[&str] = &[
    "divide-y-[2pt]",
    "divide-y divide-y-reverse divide-x-2",
    "border divide-y divide-dashed divide-red-500",
    "border-collapse border-[3pt] divide-x divide-y-[2pt]",
];
const COLUMN_CLASSES: &[&str] = &[
    "",
    "font-bold",
    "px-[3pt]",
    "text-[8pt]",
    "truncate",
    "line-clamp-2",
];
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
                (
                    prop::option::of(prop::sample::select(TABLE_CLASSES)),
                    prop::option::of(prop::sample::select(ROW_CLASSES)),
                ),
                any::<bool>(),
                any::<bool>(),
                any::<bool>(),
                prop::option::of(any::<bool>()),
            )
        })
        .prop_map(
            |(
                columns,
                rows,
                (class, row_class),
                totals_row,
                totals,
                repeat_header,
                repeat_footer,
            )| {
                let summed = columns.iter().any(|column| column.sum);
                DataSpec {
                    columns,
                    rows,
                    class,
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
