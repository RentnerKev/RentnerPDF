//! Sample documents for the demo, benchmarks and tests. Synthetic data only.

use crate::document::{Content, Document, FlexChild, FlexContent, PageSpec, Row, Table, TextStyle};

const LOREM: &str = "Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua Ut enim ad minim veniam quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat";

/// Deterministic filler text of roughly `words` words.
pub fn filler(words: usize, seed: usize) -> String {
    LOREM
        .split_whitespace()
        .cycle()
        .skip(seed % 37)
        .take(words)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn booking_table(id: u32, rows: usize, first_row_id: u32) -> Table {
    Table {
        id,
        columns: vec![1.0, 3.0, 1.2],
        header: vec!["Date".into(), "Booking".into(), "Amount".into()],
        rows: (0..rows)
            .map(|index| {
                let cents = ((index * 7_919) % 250_000) as i64 + 100;
                Row {
                    id: first_row_id + index as u32,
                    cells: vec![
                        format!("{:02}.11.2026", index % 28 + 1),
                        if index % 17 == 0 {
                            format!("Booking {index}: {}", filler(18, index))
                        } else {
                            format!("Booking {index} example customer")
                        },
                        crate::format_euro(cents),
                    ],
                    amount_cents: cents,
                }
            })
            .collect(),
        running_totals: true,
        style: TextStyle::SMALL,
        padding: 3.0,
    }
}

/// An account statement exercising every paging rule of the spike.
pub fn account_statement() -> Document {
    Document {
        page: PageSpec::A4,
        header_text: "Example Seller GmbH – Account statement".into(),
        body: vec![
            Content::Heading {
                id: 1,
                text: "Account statement 2026".into(),
                style: TextStyle::HEADING,
            },
            Content::FlexRow {
                id: 2,
                gap: 16.0,
                children: vec![
                    FlexChild {
                        grow: 1.0,
                        basis: None,
                        content: FlexContent::Text {
                            id: 3,
                            text: "Example Buyer AG Beispielweg 2 54321 Beispielstadt Germany"
                                .into(),
                            style: TextStyle::BODY,
                        },
                    },
                    FlexChild {
                        grow: 2.0,
                        basis: None,
                        content: FlexContent::Text {
                            id: 4,
                            text: filler(60, 3),
                            style: TextStyle::BODY,
                        },
                    },
                    FlexChild {
                        grow: 0.0,
                        basis: Some(80.0),
                        content: FlexContent::Image {
                            id: 5,
                            height: 40.0,
                        },
                    },
                ],
            },
            Content::Paragraph {
                id: 6,
                text: filler(260, 5),
                style: TextStyle::BODY,
            },
            Content::Heading {
                id: 7,
                text: "Bookings".into(),
                style: TextStyle::HEADING,
            },
            Content::Table(booking_table(8, 260, 10_000)),
            Content::Heading {
                id: 9,
                text: "Notes".into(),
                style: TextStyle::HEADING,
            },
            Content::Keep {
                id: 10,
                children: vec![
                    Content::Paragraph {
                        id: 11,
                        text: filler(80, 11),
                        style: TextStyle::BODY,
                    },
                    Content::Image {
                        id: 12,
                        height: 120.0,
                    },
                ],
            },
            Content::Image {
                id: 13,
                height: 900.0,
            },
            Content::PageBreak,
            Content::Block {
                id: 14,
                children: (0..12)
                    .map(|index| Content::Paragraph {
                        id: 100 + index,
                        text: filler(90 + index as usize * 7, index as usize),
                        style: TextStyle::BODY,
                    })
                    .collect(),
            },
        ],
    }
}

/// A long text document of roughly `pages` pages.
pub fn long_report(pages: usize) -> Document {
    Document {
        page: PageSpec::A4,
        header_text: "Example Seller GmbH – Report".into(),
        body: (0..pages * 4)
            .map(|index| Content::Paragraph {
                id: index as u32 + 1,
                text: filler(130, index),
                style: TextStyle::BODY,
            })
            .collect(),
    }
}

/// A single large ledger table.
pub fn large_table(rows: usize) -> Document {
    Document {
        page: PageSpec::A4,
        header_text: "Example Seller GmbH – Ledger".into(),
        body: vec![Content::Table(booking_table(1, rows, 1_000))],
    }
}
