//! Data-driven tables through the public API: the columnar channel's
//! buffers next to the JSON, decoding errors with their IR paths, limits
//! and warnings. Layout equivalence with element tables is tested in
//! `layout::tests::data_tables`.

mod common;

use common::{assert_error, default_engine, engine_options, fixture};
use rentnerpdf::{
    Engine, EngineOptions, Error, ErrorCode, Limits, RenderInput, WarningCode, WrapReason,
};
use serde_json::{Value, json};

/// Channel buffers built like the TypeScript encoder builds them.
#[derive(Default)]
struct Channel {
    text: String,
    ends: Vec<u8>,
    values: Vec<u8>,
    end: u32,
}

impl Channel {
    /// Appends text cells; returns their range.
    fn text(&mut self, cells: &[&str]) -> Value {
        let at = self.ends.len() / 4;
        for cell in cells {
            self.text.push_str(cell);
            self.end += u32::try_from(cell.encode_utf16().count()).expect("short cell");
            self.ends.extend_from_slice(&self.end.to_le_bytes());
        }
        json!({ "at": at, "len": cells.len() })
    }

    /// Appends number cells; returns their range.
    fn values(&mut self, cells: &[f64]) -> Value {
        let at = self.values.len() / 8;
        for cell in cells {
            self.values.extend_from_slice(&cell.to_le_bytes());
        }
        json!({ "at": at, "len": cells.len() })
    }

    fn buffers(self) -> Vec<Vec<u8>> {
        vec![self.text.into_bytes(), self.ends, self.values]
    }
}

/// A one-page document around `table` with the channel in assets 0–2.
fn document(table: Value) -> String {
    json!({
        "v": 1,
        "pages": [{ "className": "p-[20mm] text-[10pt]", "children": [
            { "t": "text", "text": "Kontoauszug" },
            table,
        ] }],
        "channel": { "text": 0, "ends": 1, "values": 2 },
    })
    .to_string()
}

/// A ledger with `rows` rows: date, text and amount (summed).
fn ledger(rows: usize) -> (Value, Vec<Vec<u8>>) {
    let mut channel = Channel::default();
    let table = ledger_in(&mut channel, rows);
    (table, channel.buffers())
}

/// The ledger table with its cells appended to `channel`.
fn ledger_in(channel: &mut Channel, rows: usize) -> Value {
    let dates: Vec<String> = (0..rows)
        .map(|row| format!("{:02}.12.2026", row % 28 + 1))
        .collect();
    let texts: Vec<&str> = (0..rows)
        .map(|row| {
            if row % 3 == 0 {
                "Überweisung"
            } else {
                "Lastschrift – Gebühr"
            }
        })
        .collect();
    #[allow(clippy::cast_precision_loss, reason = "small test values")]
    let amounts: Vec<f64> = (0..rows)
        .map(|row| (row as f64) * 1_250.0 - 9_999.0)
        .collect();
    let dates = channel.text(&dates.iter().map(String::as_str).collect::<Vec<_>>());
    let texts = channel.text(&texts);
    let amounts = channel.values(&amounts);
    json!({
        "t": "table",
        "rows": rows,
        "cellClassName": "px-2 py-1",
        "rowClassName": "odd:bg-gray-50",
        "headerClassName": "font-bold border-b",
        "columns": [
            { "key": "date", "header": "Datum", "width": "25mm", "text": dates },
            { "key": "text", "header": "Text", "width": "1fr", "text": texts },
            {
                "key": "amount",
                "header": "Betrag",
                "width": "30mm",
                "align": "right",
                "sum": true,
                "format": { "minorUnits": 2, "decimal": ",", "group": ".", "suffix": " €" },
                "values": amounts,
            },
        ],
        "runningTotals": { "carryForwardLabel": "Übertrag", "broughtForwardLabel": "Übertrag" },
        "totals": { "label": "Summe", "className": "font-bold border-t" },
    })
}

fn render(
    engine: &Engine,
    json: &str,
    buffers: Vec<Vec<u8>>,
) -> Result<rentnerpdf::RenderOutput, Error> {
    engine.render_detailed(RenderInput::new(json.as_bytes()).with_assets(buffers))
}

#[test]
fn a_data_table_renders_across_pages() {
    let (table, buffers) = ledger(200);
    let output = render(&default_engine(), &document(table), buffers).expect("render");
    assert!(output.page_count >= 4, "{} pages", output.page_count);
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert!(output.pdf.starts_with(b"%PDF-"));
}

#[test]
fn rendering_is_deterministic_with_the_channel() {
    let (table, buffers) = ledger(80);
    let json = document(table);
    let engine = default_engine();
    let first = render(&engine, &json, buffers.clone()).expect("render").pdf;
    let second = render(&engine, &json, buffers).expect("render").pdf;
    assert_eq!(first, second);
}

#[test]
fn an_empty_data_table_has_its_header_and_totals() {
    let (table, buffers) = ledger(0);
    let output = render(&default_engine(), &document(table), buffers).expect("render");
    assert_eq!(output.page_count, 1);
}

fn data_error(table: Value, buffers: Vec<Vec<u8>>) -> Error {
    render(&default_engine(), &document(table), buffers).expect_err("invalid data table")
}

/// `ledger(3)` with `change` applied to its JSON.
fn changed(change: impl FnOnce(&mut Value)) -> Error {
    let (mut table, buffers) = ledger(3);
    change(&mut table);
    data_error(table, buffers)
}

#[test]
fn invalid_data_tables_are_rejected_with_their_path() {
    let table = "pages[0].children[1]";
    let cases: Vec<(Error, &str, &str)> = vec![
        (
            changed(|table| table["children"] = json!([{ "t": "row", "before": 4 }])),
            "children[0].before",
            "3 data rows",
        ),
        (
            changed(|table| table["columns"][0]["values"] = json!({ "at": 0, "len": 3 })),
            "columns[0]",
            "not both",
        ),
        (
            changed(|table| table["columns"][1]["text"]["len"] = json!(2)),
            "columns[1].text",
            "2 cells, the table has 3 rows",
        ),
        (
            changed(|table| table["columns"][1]["text"]["at"] = json!(4)),
            "columns[1].text",
            "outside the channel",
        ),
        (
            changed(|table| table["columns"][0]["sum"] = json!(true)),
            "columns[0].sum",
            "needs number cells",
        ),
        (
            changed(|table| table["columns"][0]["format"] = json!({ "minorUnits": 2 })),
            "columns[0].format",
            "needs number cells",
        ),
        (
            changed(|table| {
                table["columns"][2]["sum"] = json!(false);
                table
                    .as_object_mut()
                    .expect("table")
                    .remove("runningTotals");
            }),
            "totals",
            "needs a column with `sum: true`",
        ),
    ];
    for (error, field, message) in cases {
        assert_error(
            &error,
            ErrorCode::InvalidDocument,
            &format!("{table}.{field}"),
        );
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn data_fields_belong_to_data_tables() {
    let element = |field: &str, value: Value, column: bool| {
        let mut table = json!({
            "t": "table",
            "columns": [{ "width": "1fr" }],
            "children": [{ "t": "row", "children": [{ "t": "cell" }] }],
        });
        if column {
            table["columns"][0][field] = value;
        } else {
            table[field] = value;
        }
        data_error(table, Channel::default().buffers())
    };
    for (field, value, column, path) in [
        (
            "rowClassName",
            json!("odd:bg-gray-50"),
            false,
            "rowClassName",
        ),
        ("totals", json!({ "label": "Summe" }), false, "totals"),
        ("header", json!("Datum"), true, "columns[0].header"),
        (
            "text",
            json!({ "at": 0, "len": 0 }),
            true,
            "columns[0].text",
        ),
    ] {
        let error = element(field, value, column);
        assert_error(
            &error,
            ErrorCode::InvalidDocument,
            &format!("pages[0].children[1].{path}"),
        );
        assert!(error.message().contains("data-driven tables"), "{error}");
    }
}

#[test]
fn malformed_channels_are_rejected() {
    let (table, buffers) = ledger(3);
    let json = document(table);
    let mut cases: Vec<(Vec<Vec<u8>>, &str, &str)> = Vec::new();
    let mut bad = buffers.clone();
    bad[0] = vec![0xc3];
    cases.push((bad, "channel.text", "not UTF-8"));
    let mut bad = buffers.clone();
    bad[1].pop();
    cases.push((bad, "channel.ends", "whole number of 4-byte entries"));
    let mut bad = buffers.clone();
    bad[1][4..8].copy_from_slice(&0_u32.to_le_bytes());
    cases.push((bad, "channel.ends", "before the previous"));
    let mut bad = buffers.clone();
    bad[2][..8].copy_from_slice(&0.5_f64.to_le_bytes());
    cases.push((bad, "channel.values", "not a safe integer"));
    let mut bad = buffers.clone();
    bad[2][8..16].copy_from_slice(&9_007_199_254_740_992.0_f64.to_le_bytes());
    cases.push((bad, "channel.values", "not a safe integer"));
    let mut bad = buffers;
    bad.truncate(2);
    cases.push((bad, "channel.values", "does not exist"));
    for (buffers, path, message) in cases {
        let error = render(&default_engine(), &json, buffers).expect_err("malformed channel");
        assert_error(&error, ErrorCode::InvalidDocument, path);
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn a_cell_boundary_inside_a_character_is_rejected() {
    // A lone high surrogate ending one cell and a lone low surrogate
    // starting the next merge into one character when the cells are
    // joined; the TypeScript encoder replaces malformed cells first.
    let text = "a😀b".as_bytes().to_vec();
    let ends = [2_u32, 4]
        .iter()
        .flat_map(|end| end.to_le_bytes())
        .collect();
    let table = json!({
        "t": "table",
        "rows": 2,
        "columns": [{ "text": { "at": 0, "len": 2 } }],
    });
    let error = data_error(table, vec![text, ends, Vec::new()]);
    assert_eq!(error.path(), Some("channel.ends"));
    assert!(error.message().contains("inside a character"), "{error}");
}

#[test]
fn custom_cells_load_their_images_and_svgs() {
    let (mut table, mut buffers) = ledger(2);
    let (png, svg) = (buffers.len(), buffers.len() + 1);
    buffers.push(fixture("images/rgb.png"));
    buffers.push(fixture("images/seal.svg"));
    table["columns"][1]["cells"] = json!([
        { "t": "cell", "children": [{ "t": "image", "asset": png, "className": "w-[20pt]" }] },
        { "t": "cell", "children": [{ "t": "svg", "asset": svg, "className": "w-[20pt]" }] },
    ]);
    let output = render(&default_engine(), &document(table.clone()), buffers.clone())
        .expect("images in custom cells render");
    assert_eq!(output.image_diagnostics.len(), 1);
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);

    // A broken image in a custom cell reports the cell's IR path.
    buffers[png] = b"not an image".to_vec();
    let error = render(&default_engine(), &document(table), buffers).expect_err("broken image");
    assert_error(
        &error,
        ErrorCode::UnsupportedImage,
        "pages[0].children[1].columns[1].cells[0].children[0]",
    );
}

#[test]
fn channel_buffers_are_not_images() {
    let (table, mut buffers) = ledger(2);
    buffers.push(Vec::new());
    let json = json!({
        "v": 1,
        "pages": [{ "children": [table, { "t": "image", "asset": 1 }] }],
        "channel": { "text": 0, "ends": 1, "values": 2 },
    })
    .to_string();
    let error = render(&default_engine(), &json, buffers).expect_err("shared buffer");
    assert_eq!(error.path(), Some("pages[0].children[1].asset"));
    assert!(error.message().contains("columnar channel"), "{error}");

    let json = json!({
        "v": 1,
        "pages": [{}],
        "channel": { "text": 0, "ends": 0 },
    })
    .to_string();
    let error = render(&default_engine(), &json, vec![Vec::new()]).expect_err("same buffer");
    assert_eq!(error.path(), Some("channel.ends"));
}

#[test]
fn rows_count_against_the_node_limit() {
    let engine = Engine::new(EngineOptions {
        limits: Limits {
            max_nodes: 100,
            ..Limits::default()
        },
        ..engine_options()
    })
    .expect("engine");
    // 30 rows of 3 cells are 120 nodes with the rows themselves.
    let (table, buffers) = ledger(30);
    let error = render(&engine, &document(table), buffers).expect_err("too many nodes");
    assert_error(
        &error,
        ErrorCode::LimitExceeded,
        "pages[0].children[1].rows",
    );

    // The channel counts against the asset limit.
    let engine = Engine::new(EngineOptions {
        limits: Limits {
            max_asset_bytes: 64,
            ..Limits::default()
        },
        ..engine_options()
    })
    .expect("engine");
    let (table, buffers) = ledger(30);
    let error = render(&engine, &document(table), buffers).expect_err("too many bytes");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
}

#[test]
fn class_warnings_name_the_column() {
    let (mut table, buffers) = ledger(20);
    table["columns"][1]["className"] = json!("text-gray-700 txt-red");
    let output = render(&default_engine(), &document(table), buffers).expect("render");
    let warning = output
        .warnings
        .iter()
        .find(|warning| warning.code() == WarningCode::UnknownClass)
        .expect("unknown class warning");
    assert_eq!(warning.path(), Some("pages[0].children[1].columns[1]"));
    assert_eq!(output.warnings.len(), 1, "reported once for 20 rows");
}

#[test]
fn sums_that_no_row_shows_warn_also_in_strict_mode() {
    let strict = Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine");
    let warnings = |table: Value, buffers: Vec<Vec<u8>>| {
        render(&strict, &document(table), buffers)
            .expect("NO_EFFECT is no strict error")
            .warnings
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    let without = |fields: &[&str]| {
        let (mut table, buffers) = ledger(3);
        let object = table.as_object_mut().expect("table");
        for field in fields {
            object.remove(*field);
        }
        warnings(table, buffers)
    };
    let expected = "NO_EFFECT: `sum` has no effect: set `runningTotals` on the table, or `totals` if the table has `data`";

    assert!(without(&[]).is_empty());
    assert!(without(&["totals"]).is_empty());
    assert!(without(&["runningTotals"]).is_empty());
    assert_eq!(
        without(&["totals", "runningTotals"]),
        [format!(
            "{expected} (at pages[0].children[1].columns[2].sum)"
        )]
    );

    // Element tables, which take no `totals`; once for equal tables.
    let elements = |sum: bool| {
        json!({
            "t": "table",
            "columns": [{}, { "sum": sum }],
            "children": [{ "t": "row", "children": [{ "t": "cell" }, { "t": "cell", "value": 5 }] }],
        })
    };
    let (_, buffers) = ledger(0);
    assert!(warnings(elements(false), buffers.clone()).is_empty());
    let twice = json!({ "t": "view", "children": [elements(true), elements(true)] });
    assert_eq!(
        warnings(twice, buffers),
        [format!(
            "{expected} (at pages[0].children[1].children[0].columns[1].sum)"
        )]
    );
}

#[test]
fn data_table_breaks_are_wrap_diagnostics() {
    let (table, buffers) = ledger(200);
    let output = render(&default_engine(), &document(table), buffers).expect("render");
    let breaks: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.reason() == WrapReason::DoesNotFit)
        .collect();
    // One per table break, at the first body row of the next page.
    assert_eq!(
        breaks.len(),
        output.page_count - 1,
        "{:?}",
        output.diagnostics
    );
    for (index, diagnostic) in breaks.iter().enumerate() {
        assert_eq!(diagnostic.page_index(), index);
        assert!(
            diagnostic
                .path()
                .starts_with("pages[0].children[1].children["),
            "{diagnostic}"
        );
    }
}

#[test]
fn data_tables_work_in_page_templates() {
    // A small data table in the header shares the channel with the body's.
    let mut channel = Channel::default();
    let lines = channel.text(&["Kontoauszug 12/2026", "Konto 4711"]);
    let table = ledger_in(&mut channel, 120);
    let json = json!({
        "v": 1,
        "pages": [{
            "className": "p-[20mm] text-[10pt]",
            "header": {
                "t": "table",
                "rows": 2,
                "className": "mb-2",
                "columns": [{ "key": "line", "text": lines }],
            },
            "footer": {
                "t": "text",
                "text": ["Seite ", { "t": "pageNumber" }, " von ", { "t": "totalPages" }],
            },
            "children": [{ "t": "text", "text": "Kontoauszug" }, table],
        }],
        "channel": { "text": 0, "ends": 1, "values": 2 },
    })
    .to_string();
    let output = render(&default_engine(), &json, channel.buffers()).expect("render");
    assert!(output.page_count >= 3, "{} pages", output.page_count);
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    // The header shows on every page; the table breaks below it.
    assert!(output.diagnostics.iter().all(|diagnostic| {
        diagnostic
            .path()
            .starts_with("pages[0].children[1].children[")
    }));
}
