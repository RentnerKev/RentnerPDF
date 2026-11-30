//! Contract tests: the fixtures are written by the JavaScript encoders
//! (`bun run fixtures` in web/spikes/boundary-transfer).
#![cfg(all(
    feature = "json",
    feature = "columnar",
    feature = "binary",
    feature = "msgpack"
))]

use std::borrow::Cow;

use serde::Deserialize;
use transfer_ir::{
    Channel, ColumnValues, Document, Node, Style, Table, consume, decode_binary, decode_columnar,
    decode_json, decode_msgpack,
};

const JSON: &str = include_str!("fixtures/sample.json");
const COLUMNAR: &str = include_str!("fixtures/sample.columnar.json");
const BINARY: &[u8] = include_bytes!("fixtures/sample.bin");
const MSGPACK: &[u8] = include_bytes!("fixtures/sample.msgpack");

#[derive(Deserialize)]
struct ColumnarFixture {
    json: String,
    text: String,
    ends: Vec<u32>,
    numbers: Vec<f64>,
}

fn columnar_fixture() -> ColumnarFixture {
    serde_json::from_str(COLUMNAR).expect("columnar fixture is valid JSON")
}

fn first_table<'a, 'b>(document: &'b Document<'a>) -> &'b Table<'a> {
    let Some(Node::Page(page)) = document.pages.first() else {
        panic!("first node is a page");
    };
    page.children
        .iter()
        .find_map(|node| match node {
            Node::Table(table) => Some(table.as_ref()),
            _ => None,
        })
        .expect("fixture has a table")
}

/// Every string of a document, in document order.
fn strings<'d, 'a>(document: &'d Document<'a>) -> Vec<&'d Cow<'a, str>> {
    fn style<'d, 'a>(style: Option<&'d Style<'a>>, out: &mut Vec<&'d Cow<'a, str>>) {
        if let Some(style) = style {
            out.extend(style.color.iter().chain(style.background.iter()));
        }
    }
    fn walk<'d, 'a>(node: &'d Node<'a>, out: &mut Vec<&'d Cow<'a, str>>) {
        match node {
            Node::Page(element) | Node::View(element) => {
                out.extend(element.class_name.iter());
                style(element.style.as_deref(), out);
                for child in &element.children {
                    walk(child, out);
                }
            }
            Node::Text(text) => {
                out.extend(text.class_name.iter());
                style(text.style.as_deref(), out);
                out.push(&text.text);
            }
            Node::Table(table) => {
                out.extend(table.class_name.iter());
                style(table.style.as_deref(), out);
                for column in &table.columns {
                    out.push(&column.header);
                    if let ColumnValues::Text(values) = &column.values {
                        out.extend(values.iter());
                    }
                }
            }
        }
    }
    let mut out: Vec<&'d Cow<'a, str>> = document.title.iter().collect();
    for page in &document.pages {
        walk(page, &mut out);
    }
    out
}

#[test]
fn every_format_decodes_to_the_same_document() {
    let expected = decode_json(JSON).expect("json decodes");
    let fixture = columnar_fixture();
    let channel = Channel::new(fixture.text.as_bytes(), &fixture.ends, &fixture.numbers)
        .expect("channel is valid");
    assert_eq!(
        decode_columnar(&fixture.json, &channel).expect("columnar decodes"),
        expected
    );
    assert_eq!(decode_binary(BINARY).expect("binary decodes"), expected);
    assert_eq!(decode_msgpack(MSGPACK).expect("msgpack decodes"), expected);
}

#[test]
fn decodes_edge_case_strings_and_amounts() {
    let document = decode_json(JSON).expect("json decodes");
    assert_eq!(document.title.as_deref(), Some("Fixture “sample”"));
    assert_eq!(document.pages.len(), 2);
    let table = first_table(&document);
    assert_eq!(table.row_count(), 4);
    assert_eq!(
        table.columns[0].values,
        ColumnValues::Text(
            ["Größe M", "Emoji 📄", "", "€ Pauschale"]
                .map(Cow::Borrowed)
                .to_vec()
        )
    );
    assert_eq!(
        table.columns[1].values,
        ColumnValues::Text(
            [
                "plain",
                "\"quoted\" \\ back\\slash",
                "line\nbreak\ttab",
                "ASCII"
            ]
            .map(Cow::Borrowed)
            .to_vec()
        )
    );
    assert_eq!(
        table.columns[3].values,
        ColumnValues::Int(vec![129_900, -500, 9_007_199_254_740_991, 0])
    );
}

#[test]
fn binary_borrows_every_string() {
    let document = decode_binary(BINARY).expect("binary decodes");
    assert!(
        strings(&document)
            .iter()
            .all(|value| matches!(value, Cow::Borrowed(_)))
    );
}

#[test]
fn json_copies_only_escaped_strings() {
    let document = decode_json(JSON).expect("json decodes");
    let owned: Vec<&str> = strings(&document)
        .into_iter()
        .filter(|value| matches!(value, Cow::Owned(_)))
        .map(AsRef::as_ref)
        .collect();
    assert_eq!(
        owned,
        [
            "Tab\tand \"quotes\"",
            "\"quoted\" \\ back\\slash",
            "line\nbreak\ttab"
        ]
    );
}

#[test]
fn columnar_borrows_every_table_cell() {
    let fixture = columnar_fixture();
    let channel = Channel::new(fixture.text.as_bytes(), &fixture.ends, &fixture.numbers)
        .expect("channel is valid");
    let document = decode_columnar(&fixture.json, &channel).expect("columnar decodes");
    for column in &first_table(&document).columns {
        if let ColumnValues::Text(values) = &column.values {
            assert!(values.iter().all(|value| matches!(value, Cow::Borrowed(_))));
        }
    }
}

#[test]
fn node_type_must_come_first() {
    let error = decode_json(r#"{"v":1,"pages":[{"cls":"p-4","t":"page"}]}"#)
        .expect_err("`t` after other fields is rejected");
    assert!(error.to_string().contains("must be the first field"));
}

#[test]
fn rejects_other_versions_and_non_page_roots() {
    assert!(decode_json(r#"{"v":2,"pages":[]}"#).is_err());
    assert!(decode_json(r#"{"v":1,"pages":[{"t":"view"}]}"#).is_err());
    assert!(decode_json(r#"{"pages":[]}"#).is_err());
}

#[test]
fn rejects_ragged_tables() {
    let json = r#"{"v":1,"pages":[{"t":"page","c":[
        {"t":"table","cols":[{"h":"A","s":["x","y"]},{"h":"B","i":[1]}]}
    ]}]}"#;
    assert!(decode_json(json).is_err());
}

const ONE_INT_COLUMN: &str = r#"{"v":1,"pages":[{"t":"page","c":[
    {"t":"table","cols":[{"h":"A","i":{"at":0,"len":1}}]}
]}]}"#;

#[test]
fn rejects_unsafe_amounts_in_the_channel() {
    for number in [1.5, 9_007_199_254_740_992.0, f64::NAN, f64::INFINITY] {
        let numbers = [number];
        let channel = Channel::new(b"", &[], &numbers).expect("channel is valid");
        assert!(decode_columnar(ONE_INT_COLUMN, &channel).is_err());
    }
}

#[test]
fn rejects_channel_references_out_of_range() {
    let channel = Channel::new(b"", &[], &[]).expect("channel is valid");
    assert!(decode_columnar(ONE_INT_COLUMN, &channel).is_err());
    assert!(
        decode_json(ONE_INT_COLUMN).is_err(),
        "plain JSON has no channel"
    );
}

#[test]
fn rejects_offsets_that_split_a_surrogate_pair() {
    // "📄" is one character: 4 UTF-8 bytes, 2 UTF-16 code units.
    assert!(Channel::new("📄".as_bytes(), &[1, 2], &[]).is_err());
    assert!(Channel::new("📄".as_bytes(), &[2], &[]).is_ok());
    assert!(Channel::new("ab".as_bytes(), &[2, 1], &[]).is_err());
}

#[test]
fn rejects_truncated_binary_payloads() {
    for len in 0..BINARY.len() {
        assert!(
            decode_binary(&BINARY[..len]).is_err(),
            "prefix of {len} bytes"
        );
    }
}

#[test]
fn corrupted_binary_payloads_never_panic() {
    for index in 0..BINARY.len() {
        for mask in [0x01, 0x80, 0xff] {
            let mut bytes = BINARY.to_vec();
            bytes[index] ^= mask;
            // Either a valid (different) document or an error, never a panic.
            let _ = decode_binary(&bytes);
        }
    }
}

#[test]
fn consumer_walks_every_value() {
    let summary = consume(&decode_json(JSON).expect("json decodes"));
    assert_eq!(summary.nodes, 7);
    assert_eq!(summary.rows, 4);
    assert_eq!(
        summary.amount_total,
        (2 + 1 + 3) + 129_900 - 500 + 9_007_199_254_740_991
    );
}
