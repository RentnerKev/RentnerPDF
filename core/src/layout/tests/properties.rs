//! Property tests: random documents (nested views, flex rows and columns,
//! grids, boxes with `columns`, fixed-height boxes, paragraphs of 0–60 words (also justified,
//! hyphenated, pretty and balanced), keep and break
//! classes, tables with header and footer rows, row spans, row break
//! classes, hidden rows and running totals, small pages, headers and footers with page
//! numbers and running markers, first and last page variants, restarted
//! numbering) must satisfy every invariant in `invariants`, and appending
//! content must never reduce the page count (without `last` variants).
//!
//! CI runs 64 cases per property. Run more locally, preferably in release:
//!
//! ```text
//! PROPTEST_CASES=2000 cargo test --release --lib layout::tests::properties
//! ```

use proptest::prelude::*;
use proptest::test_runner::Config;

use super::{invariants, lay_out};
use crate::test_support::proptest_config;

const WORDS: &[&str] = &[
    "Rechnung",
    "Position",
    "Betrag",
    "net",
    "a",
    "Übertrag",
    "Lieferung",
    "invoice",
    "of",
    "Kundennummer",
    "tax",
    "total",
];

const TEXT_CLASSES: &[&str] = &[
    "",
    "",
    "text-[14pt]",
    "text-[8pt] leading-[normal]",
    "p-[3pt] border",
    "mt-[6pt] mb-[4pt]",
    "bg-[#eee] px-[4pt]",
    "font-bold",
    "text-justify hyphens-auto",
    "text-pretty text-justify hyphens-auto",
    "text-pretty",
    "text-balance text-center",
    "truncate",
    "line-clamp-3 text-justify hyphens-auto",
    "underline decoration-wavy underline-offset-[3pt]",
    "line-through decoration-double decoration-2 text-justify",
];

const VIEW_CLASSES: &[&str] = &[
    "",
    "p-[4pt]",
    "mt-[8pt]",
    "border-[2pt] p-[2pt]",
    "bg-[#eee] mb-[5pt]",
    "py-[10pt]",
    "line-clamp-2 p-[2pt]",
    "space-y-[6pt] space-x-[3pt]",
    "divide-y-[2pt] divide-x",
    "place-items-center",
    "place-items-end-safe place-content-center-safe",
];

const BREAK_CLASSES: &[&str] = &[
    "",
    "",
    "",
    "",
    "break-before-page",
    "break-after-page",
    "break-before-left",
    "break-after-right",
    "break-inside-avoid",
    "keep-with-next",
    "break-before-avoid",
    "break-before-column",
    "break-after-column",
    "widows-3 orphans-3",
    "widows-1 orphans-1",
];

const ROW_CLASSES: &[&str] = &["", "", "odd:bg-[#eee]", "py-[2pt] border-b"];

const ROW_BREAKS: &[&str] = &[
    "",
    "",
    "",
    "",
    "keep-with-next",
    "break-before-avoid",
    "break-before-page",
    "break-after-page",
    "break-before-right",
    "break-after-left",
];

const TABLE_CLASSES: &[&str] = &[
    "",
    "gap-y-[2pt] gap-x-[3pt]",
    "border p-[2pt]",
    "mt-[6pt]",
    "divide-y-[2pt]",
    "border-collapse border-[3pt] gap-y-[2pt] p-[2pt]",
    "border-collapse divide-y-[2pt]",
];

#[derive(Debug, Clone)]
struct RowSpec {
    /// Words per cell.
    cells: Vec<usize>,
    class: &'static str,
    breaks: &'static str,
    /// The first cell spans two rows.
    row_span: bool,
    /// `hidden`: the row takes no space and adds nothing to the totals.
    hidden: bool,
    /// Value of the last cell, in minor units.
    value: i32,
}

#[derive(Debug, Clone)]
struct TableSpec {
    columns: usize,
    header: Vec<RowSpec>,
    body: Vec<RowSpec>,
    footer: Vec<RowSpec>,
    repeat_header: bool,
    repeat_footer: bool,
    totals: bool,
    class: &'static str,
}

#[derive(Debug, Clone, Copy)]
enum Layout {
    Block,
    FlexColumn,
    FlexRow,
    FlexWrap,
    Grid,
    /// `columns-2`.
    Columns,
    /// A box with an explicit height: atomic.
    Fixed,
}

#[derive(Debug, Clone)]
enum Item {
    Text {
        words: usize,
        class: &'static str,
        breaks: &'static str,
        /// Sets the running marker `m`.
        marker: bool,
    },
    View {
        layout: Layout,
        class: &'static str,
        breaks: &'static str,
        children: Vec<Item>,
    },
    Table(TableSpec),
}

/// Headers and footers of a template; only on pages at least 200 pt tall,
/// so they always leave room for content.
#[derive(Debug, Clone)]
struct Regions {
    /// "Page x of y" and the marker, with a bottom border.
    header: bool,
    /// The page number and the template's page count.
    footer: bool,
    /// The first page has no header.
    first_without_header: bool,
    /// Lines of the last page's own footer (0: no `last` variant).
    last_footer: u8,
    /// `numbering.start` of the template.
    start: Option<u8>,
}

#[derive(Debug, Clone)]
struct Template {
    width: u16,
    height: u16,
    padding: u8,
    flex_column: bool,
    regions: Regions,
    items: Vec<Item>,
}

fn text() -> impl Strategy<Value = Item> {
    (
        0..60usize,
        prop::sample::select(TEXT_CLASSES),
        prop::sample::select(BREAK_CLASSES),
        prop::bool::weighted(0.15),
    )
        .prop_map(|(words, class, breaks, marker)| Item::Text {
            words,
            class,
            breaks,
            marker,
        })
}

fn regions() -> impl Strategy<Value = Regions> {
    (
        prop::bool::weighted(0.4),
        prop::bool::weighted(0.4),
        prop::bool::weighted(0.2),
        prop_oneof![3 => Just(0u8), 1 => 1..4u8],
        prop::option::weighted(0.2, 1..20u8),
    )
        .prop_map(
            |(header, footer, first_without_header, last_footer, start)| Regions {
                header,
                footer,
                first_without_header,
                last_footer,
                start,
            },
        )
}

fn row_spec(columns: usize, spans: bool) -> impl Strategy<Value = RowSpec> {
    (
        prop::collection::vec(0..14usize, columns),
        prop::sample::select(ROW_CLASSES),
        prop::sample::select(ROW_BREAKS),
        prop::bool::weighted(if spans { 0.15 } else { 0.0 }),
        prop::bool::weighted(0.1),
        -500..5000i32,
    )
        .prop_map(|(cells, class, breaks, row_span, hidden, value)| RowSpec {
            cells,
            class,
            breaks,
            row_span,
            hidden,
            value,
        })
}

fn table() -> impl Strategy<Value = Item> {
    (1..4usize).prop_flat_map(|columns| {
        (
            prop::collection::vec(row_spec(columns, false), 0..3),
            prop::collection::vec(row_spec(columns, true), 0..40),
            prop::collection::vec(row_spec(columns, false), 0..2),
            any::<bool>(),
            prop::bool::weighted(0.8),
            prop::bool::weighted(0.5),
            prop::sample::select(TABLE_CLASSES),
        )
            .prop_map(
                move |(header, body, footer, repeat_header, repeat_footer, totals, class)| {
                    Item::Table(TableSpec {
                        columns,
                        header,
                        body,
                        footer,
                        repeat_header,
                        repeat_footer,
                        totals,
                        class,
                    })
                },
            )
    })
}

fn leaf() -> impl Strategy<Value = Item> {
    prop_oneof![6 => text(), 1 => table()]
}

fn item() -> impl Strategy<Value = Item> {
    leaf().prop_recursive(3, 40, 6, |inner| {
        (
            prop_oneof![
                4 => Just(Layout::Block),
                2 => Just(Layout::FlexColumn),
                2 => Just(Layout::FlexRow),
                1 => Just(Layout::FlexWrap),
                2 => Just(Layout::Grid),
                2 => Just(Layout::Columns),
                1 => Just(Layout::Fixed),
            ],
            prop::sample::select(VIEW_CLASSES),
            prop::sample::select(BREAK_CLASSES),
            prop::collection::vec(inner, 0..6),
        )
            .prop_map(|(layout, class, breaks, children)| Item::View {
                layout,
                class,
                breaks,
                children,
            })
    })
}

fn template() -> impl Strategy<Value = Template> {
    (
        150..400u16,
        120..500u16,
        0..30u8,
        prop::bool::weighted(0.2),
        regions(),
        prop::collection::vec(item(), 1..12),
    )
        .prop_map(
            |(width, height, padding, flex_column, regions, items)| Template {
                width,
                height,
                padding,
                flex_column,
                regions,
                items,
            },
        )
}

fn words(count: usize) -> String {
    (0..count)
        .map(|index| WORDS[index * 7 % WORDS.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

/// IR JSON for an item; break classes only where breaks apply (in block
/// flows and flex columns, outside atomic boxes).
fn item_json(item: &Item, breaks_apply: bool, out: &mut String) {
    match item {
        Item::Text {
            words: count,
            class,
            breaks,
            marker,
        } => {
            let breaks = if breaks_apply { breaks } else { "" };
            let marker = if *marker {
                format!(r#","markers":[{{"name":"m","value":"K{count}"}}]"#)
            } else {
                String::new()
            };
            out.push_str(&format!(
                r#"{{"t":"text","text":"{}","className":"{class} {breaks}"{marker}}}"#,
                words(*count)
            ));
        }
        Item::View {
            layout,
            class,
            breaks,
            children,
        } => {
            let breaks = if breaks_apply { breaks } else { "" };
            let (layout_class, children_break) = match layout {
                Layout::Block => ("", breaks_apply),
                Layout::FlexColumn => ("flex flex-col gap-[3pt]", breaks_apply),
                Layout::FlexRow => ("flex gap-[4pt]", false),
                Layout::FlexWrap => ("flex flex-wrap gap-[2pt]", false),
                Layout::Grid => ("grid grid-cols-3 gap-[3pt]", false),
                Layout::Columns => ("columns-2 gap-[6pt]", breaks_apply),
                Layout::Fixed => ("h-[60pt]", false),
            };
            out.push_str(&format!(
                r#"{{"t":"view","className":"{layout_class} {class} {breaks}","children":["#
            ));
            for (index, child) in children.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                item_json(child, children_break, out);
            }
            out.push_str("]}");
        }
        Item::Table(table) => table_json(table, breaks_apply, out),
    }
}

/// A table whose last column is summed when it has running totals.
fn table_json(table: &TableSpec, breaks_apply: bool, out: &mut String) {
    let mut columns = Vec::new();
    for col in 0..table.columns {
        if col + 1 == table.columns {
            columns.push(
                r#"{"width":"auto","sum":true,"align":"right","format":{"minorUnits":2,"decimal":",","group":"."}}"#
                    .to_owned(),
            );
        } else {
            columns.push(r#"{"width":"1fr"}"#.to_owned());
        }
    }
    let totals = if table.totals {
        r#","runningTotals":{"carryForwardLabel":"Übertrag","broughtForwardLabel":"Übertrag","className":"font-bold"}"#
    } else {
        ""
    };
    out.push_str(&format!(
        r#"{{"t":"table","className":"{}","cellClassName":"px-[2pt]","repeatHeader":{},"repeatFooter":{},"columns":[{}]{totals},"children":["#,
        table.class,
        table.repeat_header,
        table.repeat_footer,
        columns.join(",")
    ));
    let sections = [
        (&table.header, r#","header":true"#),
        (&table.body, ""),
        (&table.footer, r#","footer":true"#),
    ];
    let mut first = true;
    for (rows, section) in sections {
        for row in rows {
            if !first {
                out.push(',');
            }
            first = false;
            let breaks = if breaks_apply { row.breaks } else { "" };
            let hidden = if row.hidden { "hidden" } else { "" };
            out.push_str(&format!(
                r#"{{"t":"row"{section},"className":"{} {breaks} {hidden}","children":["#,
                row.class
            ));
            for (index, count) in row.cells.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let span = if index == 0 && row.row_span {
                    r#","rowSpan":2"#
                } else {
                    ""
                };
                if index + 1 == row.cells.len() && index > 0 {
                    out.push_str(&format!(r#"{{"t":"cell"{span},"value":{}}}"#, row.value));
                } else {
                    out.push_str(&format!(
                        r#"{{"t":"cell"{span},"children":[{{"t":"text","text":"{}"}}]}}"#,
                        words(*count)
                    ));
                }
            }
            out.push_str("]}");
        }
    }
    out.push_str("]}");
}

/// The header, footer, variants and numbering of a template, as fields
/// that follow `className`.
fn regions_json(template: &Template) -> String {
    let regions = &template.regions;
    if template.height < 200 {
        return String::new();
    }
    let mut out = String::new();
    if regions.header {
        out.push_str(
            r#","header":{"t":"view","className":"pb-[2pt] mb-[2pt] border-b","children":[{"t":"text","text":["Page ",{"t":"pageNumber"}," of ",{"t":"totalPages"}," ",{"t":"marker","name":"m"}]}]}"#,
        );
    }
    if regions.footer {
        out.push_str(
            r#","footer":{"t":"text","className":"text-right","text":[{"t":"pageNumber","format":"lower-roman"},"/",{"t":"totalPages","scope":"section"}]}"#,
        );
    }
    if regions.first_without_header {
        out.push_str(r#","first":{"header":null}"#);
    }
    if regions.last_footer > 0 {
        let lines = vec!["Thank you"; usize::from(regions.last_footer)].join("\\n");
        out.push_str(&format!(
            r#","last":{{"footer":{{"t":"text","text":["{lines} ",{{"t":"pageNumber"}}]}}}}"#
        ));
    }
    if let Some(start) = regions.start {
        out.push_str(&format!(r#","numbering":{{"start":{start}}}"#));
    }
    out
}

fn document_json(templates: &[Template]) -> String {
    // German, so `hyphens-auto` hyphenates the words.
    let mut out = String::from(r#"{"v":1,"meta":{"lang":"de"},"pages":["#);
    for (index, template) in templates.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let flex = if template.flex_column {
            "flex flex-col gap-[2pt]"
        } else {
            ""
        };
        out.push_str(&format!(
            r#"{{"size":{{"width":{},"height":{}}},"className":"p-[{}pt] text-[10pt] {flex}"{},"children":["#,
            template.width,
            template.height,
            template.padding,
            regions_json(template)
        ));
        for (child_index, item) in template.items.iter().enumerate() {
            if child_index > 0 {
                out.push(',');
            }
            item_json(item, true, &mut out);
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    out
}

/// 64 cases per layout property, or `PROPTEST_CASES`.
pub(super) fn config() -> Config {
    proptest_config(64)
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn random_documents_satisfy_the_pagination_invariants(
        templates in prop::collection::vec(template(), 1..3)
    ) {
        let json = document_json(&templates);
        let laid = lay_out(&json);
        if let Err(message) = invariants::check(&laid) {
            return Err(TestCaseError::fail(format!("{message}\n{json}")));
        }
    }

    // Without a `last` variant: a last page that needs more room than the
    // others moves content to a new last page, and appending content can
    // make that unnecessary.
    #[test]
    fn appending_content_never_reduces_the_page_count(
        mut template in template(),
        extra in item(),
    ) {
        template.regions.last_footer = 0;
        let before = lay_out(&document_json(std::slice::from_ref(&template))).page_count();
        let mut longer = template;
        longer.items.push(extra);
        let after = lay_out(&document_json(&[longer])).page_count();
        prop_assert!(after >= before, "{after} pages after appending, {before} before");
    }
}
