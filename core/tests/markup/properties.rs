//! Property tests on stable Rust, next to the cargo-fuzz targets in
//! `tools/fuzz`: random documents written as markup decode to the IR their
//! JSON describes, and mangled markup never panics.

use proptest::prelude::*;
use rentnerpdf::ErrorCode;
use rentnerpdf::ir::Document;
use serde_json::{Value, json};

use crate::support::{Noise, markup};

/// Characters on which JavaScript's and Rust's notions of white space
/// agree, with everything the markup must escape.
const CHARACTERS: [char; 15] = [
    'a', 'Z', '0', ' ', ' ', '&', '<', '>', '"', '\'', 'ä', '€', '😀', '\u{a0}', '\n',
];

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(CHARACTERS.to_vec()), 0..10)
        .prop_map(|characters| characters.into_iter().collect())
}

fn optional<T: std::fmt::Debug + Clone + 'static>(
    strategy: impl Strategy<Value = T> + 'static,
) -> impl Strategy<Value = Option<T>> {
    prop::option::weighted(0.4, strategy)
}

fn class_name() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "",
        "p-4",
        "flex gap-2",
        "text-sm odd:bg-gray-50",
        "w-[40mm] text-(--color-brand)",
    ])
    .prop_map(str::to_owned)
}

/// Inserts optional fields into a node object.
fn fields(object: &mut serde_json::Map<String, Value>, entries: Vec<(&str, Option<Value>)>) {
    for (key, value) in entries {
        if let Some(value) = value {
            object.insert(key.to_owned(), value);
        }
    }
}

fn placeholder() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(json!({ "t": "pageNumber" })),
        Just(json!({ "t": "pageNumber", "format": "upper-alpha" })),
        Just(json!({ "t": "totalPages", "scope": "section" })),
        text().prop_map(|name| json!({ "t": "marker", "name": name, "select": "start" })),
    ]
}

/// Text content as the factories normalize it: a string, or parts with at
/// least one placeholder and no empty or adjacent strings.
fn text_content() -> impl Strategy<Value = Value> {
    prop_oneof![
        text().prop_map(Value::String),
        prop::collection::vec((text(), placeholder()), 1..4).prop_map(|pairs| {
            let mut parts = Vec::new();
            for (string, field) in pairs {
                if !string.is_empty() {
                    parts.push(Value::String(string));
                }
                parts.push(field);
            }
            Value::Array(parts)
        }),
    ]
}

fn text_node() -> impl Strategy<Value = Value> {
    (
        text_content(),
        optional(class_name()),
        optional(Just("h2")),
        optional(text()),
        optional(prop::bool::ANY),
    )
        .prop_map(|(content, class, role, id, bookmark)| {
            let mut object = serde_json::Map::new();
            object.insert("t".to_owned(), json!("text"));
            object.insert("text".to_owned(), content);
            fields(
                &mut object,
                vec![
                    ("className", class.map(Value::String)),
                    ("role", role.map(Value::from)),
                    ("id", id.map(Value::String)),
                    (
                        "bookmark",
                        bookmark.map(|named| {
                            if named {
                                json!({ "title": "T" })
                            } else {
                                json!({ "level": 0 })
                            }
                        }),
                    ),
                ],
            );
            Value::Object(object)
        })
}

fn leaf() -> impl Strategy<Value = Value> {
    prop_oneof![
        3 => text_node(),
        1 => (0_u32..3, optional(text())).prop_map(|(asset, alt)| {
            let mut object = serde_json::Map::new();
            object.insert("t".to_owned(), json!("image"));
            object.insert("asset".to_owned(), json!(asset));
            fields(&mut object, vec![("alt", alt.map(Value::String))]);
            Value::Object(object)
        }),
        1 => (0_u32..3).prop_map(|asset| json!({ "t": "svg", "asset": asset, "className": "w-48" })),
        1 => optional(class_name()).prop_map(|class| match class {
            Some(class) => json!({ "t": "view", "className": class }),
            None => json!({ "t": "view" }),
        }),
    ]
}

fn cell(content: BoxedStrategy<Value>) -> impl Strategy<Value = Value> {
    (
        optional(1_u16..3),
        optional(-1_000_000_i64..1_000_000),
        prop_oneof![
            text_content()
                .prop_filter("cell text the cell rule keeps", |text| {
                    !matches!(text, Value::String(string) if string.trim().is_empty())
                })
                .prop_map(|text| vec![json!({ "t": "text", "text": text })]),
            prop::collection::vec(content, 0..3),
        ],
    )
        .prop_map(|(span, value, children)| {
            let mut object = serde_json::Map::new();
            object.insert("t".to_owned(), json!("cell"));
            fields(
                &mut object,
                vec![
                    ("colSpan", span.map(Value::from)),
                    ("value", value.map(Value::from)),
                ],
            );
            if !children.is_empty() {
                object.insert("children".to_owned(), Value::Array(children));
            }
            Value::Object(object)
        })
}

fn node() -> impl Strategy<Value = Value> {
    leaf().prop_recursive(4, 40, 4, |inner| {
        let content = inner.clone().boxed();
        prop_oneof![
            (
                prop::collection::vec(inner, 1..4),
                optional(class_name()),
                optional(Just("https://example.com")),
                optional(text()),
            )
                .prop_map(|(children, class, href, marker)| {
                    let mut object = serde_json::Map::new();
                    object.insert("t".to_owned(), json!("view"));
                    object.insert("children".to_owned(), Value::Array(children));
                    fields(
                        &mut object,
                        vec![
                            ("className", class.map(Value::String)),
                            ("href", href.map(Value::from)),
                            (
                                "markers",
                                marker.map(|value| json!([{ "name": "m", "value": value }])),
                            ),
                        ],
                    );
                    Value::Object(object)
                }),
            (
                prop::collection::vec(
                    (
                        optional(prop::bool::ANY),
                        prop::collection::vec(cell(content), 0..3),
                    ),
                    0..3,
                ),
                optional(prop::bool::ANY),
            )
                .prop_map(|(rows, repeat_header)| {
                    let rows: Vec<Value> = rows
                        .into_iter()
                        .map(|(header, cells)| {
                            let mut row = serde_json::Map::new();
                            row.insert("t".to_owned(), json!("row"));
                            fields(&mut row, vec![("header", header.map(Value::from))]);
                            if !cells.is_empty() {
                                row.insert("children".to_owned(), Value::Array(cells));
                            }
                            Value::Object(row)
                        })
                        .collect();
                    let mut table = serde_json::Map::new();
                    table.insert("t".to_owned(), json!("table"));
                    table.insert("columns".to_owned(), json!([{ "width": "1fr" }]));
                    fields(
                        &mut table,
                        vec![("repeatHeader", repeat_header.map(Value::from))],
                    );
                    if !rows.is_empty() {
                        table.insert("children".to_owned(), Value::Array(rows));
                    }
                    Value::Object(table)
                }),
        ]
    })
}

fn region() -> impl Strategy<Value = Value> {
    prop_oneof![
        text_node(),
        prop::collection::vec(text_node(), 2..4)
            .prop_map(|children| json!({ "t": "view", "children": children })),
    ]
}

fn page() -> impl Strategy<Value = Value> {
    (
        prop::collection::vec(node(), 0..4),
        optional(region()),
        optional(region()),
        optional(prop_oneof![Just(Value::Null), region(),]),
        optional(prop::sample::select(vec!["A4", "Letter"])),
        optional(Just(json!({ "asset": 0, "page": 1 }))),
    )
        .prop_map(
            |(children, header, footer, first_header, size, letterhead)| {
                let mut object = serde_json::Map::new();
                fields(
                    &mut object,
                    vec![
                        ("size", size.map(Value::from)),
                        ("header", header),
                        ("footer", footer),
                        (
                            "first",
                            first_header.map(|header| match letterhead {
                                Some(letterhead) => {
                                    json!({ "header": header, "letterhead": letterhead })
                                }
                                None => json!({ "header": header }),
                            }),
                        ),
                    ],
                );
                if !children.is_empty() {
                    object.insert("children".to_owned(), Value::Array(children));
                }
                Value::Object(object)
            },
        )
}

fn document() -> impl Strategy<Value = Value> {
    (prop::collection::vec(page(), 1..3), optional(text())).prop_map(|(pages, title)| match title {
        Some(title) => json!({ "v": 1, "meta": { "title": title }, "pages": pages }),
        None => json!({ "v": 1, "pages": pages }),
    })
}

/// A change to markup bytes.
#[derive(Debug, Clone)]
enum Mutation {
    Truncate(usize),
    Remove(usize, usize),
    Insert(usize, Vec<u8>),
    Replace(usize, u8),
}

fn mutation() -> impl Strategy<Value = Mutation> {
    let snippet = prop::sample::select(vec![
        b"<".to_vec(),
        b">".to_vec(),
        b"\"".to_vec(),
        b"&".to_vec(),
        b"&#x0;".to_vec(),
        b"<!--".to_vec(),
        b"-->".to_vec(),
        b"<!--$?-->".to_vec(),
        b"</rpdf-view>".to_vec(),
        b"<rpdf-text>".to_vec(),
        b"<rpdf-cell>".to_vec(),
        b"<rpdf-slot name=\"header\">".to_vec(),
        b"<rpdf-page-number>".to_vec(),
        b" class=\"x\"".to_vec(),
        vec![0xff],
        vec![0xe2, 0x82],
    ]);
    prop_oneof![
        any::<usize>().prop_map(Mutation::Truncate),
        (any::<usize>(), 0_usize..20).prop_map(|(at, length)| Mutation::Remove(at, length)),
        (any::<usize>(), snippet).prop_map(|(at, bytes)| Mutation::Insert(at, bytes)),
        (any::<usize>(), any::<u8>()).prop_map(|(at, byte)| Mutation::Replace(at, byte)),
    ]
}

fn apply(bytes: &mut Vec<u8>, mutation: &Mutation) {
    let position = |at: usize, bytes: &Vec<u8>| at % (bytes.len() + 1);
    match mutation {
        Mutation::Truncate(at) => bytes.truncate(position(*at, bytes)),
        Mutation::Remove(at, length) => {
            let start = position(*at, bytes);
            let end = (start + length).min(bytes.len());
            bytes.drain(start..end);
        }
        Mutation::Insert(at, snippet) => {
            let at = position(*at, bytes);
            bytes.splice(at..at, snippet.iter().copied());
        }
        Mutation::Replace(at, byte) => {
            if !bytes.is_empty() {
                let at = *at % bytes.len();
                bytes[at] = *byte;
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn random_documents_decode_like_their_json(document in document(), seed in any::<u64>()) {
        let input = serde_json::to_vec(&document).expect("serialize generated IR");
        let expected = Document::from_json(&input).expect("generated IR");
        let mut noise = if seed % 4 == 0 { Noise::quiet() } else { Noise::seeded(seed) };
        let markup = markup(&document, &mut noise);
        let decoded = crate::support::decode(&markup)
            .map_err(|error| TestCaseError::fail(format!("{error}\n{markup}")))?;
        prop_assert_eq!(decoded, expected, "{}", markup);
    }

    #[test]
    fn mangled_markup_never_panics(
        document in document(),
        mutations in prop::collection::vec(mutation(), 1..6),
    ) {
        let mut bytes = markup(&document, &mut Noise::seeded(9)).into_bytes();
        for mutation in &mutations {
            apply(&mut bytes, mutation);
        }
        let limits = rentnerpdf::Limits::default();
        if let Err(error) = rentnerpdf::markup::to_document(&bytes, &limits) {
            prop_assert!(
                matches!(
                    error.code(),
                    ErrorCode::InvalidDocument | ErrorCode::IncompleteRender | ErrorCode::LimitExceeded
                ),
                "{}",
                error
            );
        }
        // Debug paths read the same markup without failing.
        let _ = rentnerpdf::markup::debug_paths(&bytes, &limits);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        if let Err(error) = rentnerpdf::markup::to_document(&bytes, &rentnerpdf::Limits::default()) {
            prop_assert!(matches!(
                error.code(),
                ErrorCode::InvalidDocument | ErrorCode::IncompleteRender | ErrorCode::LimitExceeded
            ));
        }
    }
}
