mod common;

use common::check;
use pagination_spike::{
    Content, Document, FlexChild, FlexContent, PageSpec, Row, Table, TextStyle, paginate,
};
use proptest::prelude::*;

/// Generated shape without ids; ids are assigned afterwards in document order.
#[derive(Debug, Clone)]
enum Shape {
    Paragraph(usize),
    Heading(usize),
    Image(f32),
    PageBreak,
    Keep(Vec<Shape>),
    Block(Vec<Shape>),
    Flex(Vec<FlexShape>),
    Table {
        rows: Vec<(usize, i64)>,
        running: bool,
    },
}

#[derive(Debug, Clone)]
enum FlexShape {
    Text(usize),
    Image(f32),
}

fn words(count: usize, seed: usize) -> String {
    const WORDS: [&str; 8] = [
        "invoice",
        "amount",
        "Übertrag",
        "ledger",
        "a",
        "booking",
        "Rechnungsposition",
        "eur",
    ];
    (0..count)
        .map(|index| WORDS[(index * 7 + seed) % WORDS.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

fn leaf() -> impl Strategy<Value = Shape> {
    prop_oneof![
        6 => (0usize..400).prop_map(Shape::Paragraph),
        2 => (1usize..10).prop_map(Shape::Heading),
        2 => (10.0f32..1400.0).prop_map(Shape::Image),
        1 => Just(Shape::PageBreak),
        2 => prop::collection::vec(
            prop_oneof![(0usize..80).prop_map(FlexShape::Text), (10.0f32..300.0).prop_map(FlexShape::Image)],
            1..4,
        )
        .prop_map(Shape::Flex),
        2 => (prop::collection::vec((1usize..30, 0i64..100_000), 0..120), any::<bool>())
            .prop_map(|(rows, running)| Shape::Table { rows, running }),
    ]
}

fn shape() -> impl Strategy<Value = Shape> {
    leaf().prop_recursive(2, 24, 5, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 1..5).prop_map(Shape::Keep),
            prop::collection::vec(inner, 1..5).prop_map(Shape::Block),
        ]
    })
}

fn fresh(next_id: &mut u32) -> u32 {
    *next_id += 1;
    *next_id
}

fn build(shapes: &[Shape], next_id: &mut u32) -> Vec<Content> {
    shapes
        .iter()
        .map(|shape| match shape {
            Shape::Paragraph(count) => {
                let item = fresh(next_id);
                Content::Paragraph {
                    id: item,
                    text: words(*count, item as usize),
                    style: TextStyle::BODY,
                }
            }
            Shape::Heading(count) => {
                let item = fresh(next_id);
                Content::Heading {
                    id: item,
                    text: words(*count, item as usize),
                    style: TextStyle::HEADING,
                }
            }
            Shape::Image(height) => Content::Image {
                id: fresh(next_id),
                height: *height,
            },
            Shape::PageBreak => Content::PageBreak,
            Shape::Keep(children) => {
                let item = fresh(next_id);
                Content::Keep {
                    id: item,
                    children: build(children, next_id),
                }
            }
            Shape::Block(children) => {
                let item = fresh(next_id);
                Content::Block {
                    id: item,
                    children: build(children, next_id),
                }
            }
            Shape::Flex(children) => {
                let item = fresh(next_id);
                Content::FlexRow {
                    id: item,
                    gap: 8.0,
                    children: children
                        .iter()
                        .map(|child| FlexChild {
                            grow: 1.0,
                            basis: None,
                            content: match child {
                                FlexShape::Text(count) => {
                                    let text_id = fresh(next_id);
                                    FlexContent::Text {
                                        id: text_id,
                                        text: words(*count, text_id as usize),
                                        style: TextStyle::BODY,
                                    }
                                }
                                FlexShape::Image(height) => FlexContent::Image {
                                    id: fresh(next_id),
                                    height: *height,
                                },
                            },
                        })
                        .collect(),
                }
            }
            Shape::Table { rows, running } => {
                let item = fresh(next_id);
                Content::Table(Table {
                    id: item,
                    columns: vec![1.0, 3.0, 1.0],
                    header: vec!["Date".into(), "Text".into(), "Amount".into()],
                    rows: rows
                        .iter()
                        .map(|(count, cents)| {
                            let row = fresh(next_id);
                            Row {
                                id: row,
                                cells: vec![
                                    "01.11.2026".into(),
                                    words(*count, row as usize),
                                    cents.to_string(),
                                ],
                                amount_cents: *cents,
                            }
                        })
                        .collect(),
                    running_totals: *running,
                    style: TextStyle::SMALL,
                    padding: 3.0,
                })
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn pagination_terminates_and_keeps_every_invariant(shapes in prop::collection::vec(shape(), 0..25)) {
        let mut next_id = 0;
        let document = Document { page: PageSpec::A4, header_text: "Property".into(), body: build(&shapes, &mut next_id) };
        let layout = paginate(&document);
        prop_assert!(layout.is_ok(), "pagination failed: {:?}", layout.err());
        let layout = layout.unwrap();
        let checked = check(&document, &layout);
        prop_assert!(checked.is_ok(), "{}", checked.unwrap_err());
    }
}
