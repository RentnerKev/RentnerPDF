//! Property tests: random documents (nested views, flex rows and columns,
//! grids, fixed-height boxes, paragraphs of 0–60 words, keep and break
//! classes, small pages) must satisfy every invariant in `invariants`, and
//! appending content must never reduce the page count.
//!
//! CI runs 64 cases per property. Run more locally, preferably in release:
//!
//! ```text
//! PROPTEST_CASES=2000 cargo test --release -p rentnerpdf --lib layout::tests::properties
//! ```

use proptest::prelude::*;
use proptest::test_runner::Config;

use super::{invariants, lay_out};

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
];

const VIEW_CLASSES: &[&str] = &[
    "",
    "p-[4pt]",
    "mt-[8pt]",
    "border-[2pt] p-[2pt]",
    "bg-[#eee] mb-[5pt]",
    "py-[10pt]",
];

const BREAK_CLASSES: &[&str] = &[
    "",
    "",
    "",
    "",
    "break-before-page",
    "break-after-page",
    "break-inside-avoid",
    "keep-with-next",
    "break-before-avoid",
    "widows-3 orphans-3",
    "widows-1 orphans-1",
];

#[derive(Debug, Clone, Copy)]
enum Layout {
    Block,
    FlexColumn,
    FlexRow,
    FlexWrap,
    Grid,
    /// A box with an explicit height: atomic.
    Fixed,
}

#[derive(Debug, Clone)]
enum Item {
    Text {
        words: usize,
        class: &'static str,
        breaks: &'static str,
    },
    View {
        layout: Layout,
        class: &'static str,
        breaks: &'static str,
        children: Vec<Item>,
    },
}

#[derive(Debug, Clone)]
struct Template {
    width: u16,
    height: u16,
    padding: u8,
    flex_column: bool,
    items: Vec<Item>,
}

fn text() -> impl Strategy<Value = Item> {
    (
        0..60usize,
        prop::sample::select(TEXT_CLASSES),
        prop::sample::select(BREAK_CLASSES),
    )
        .prop_map(|(words, class, breaks)| Item::Text {
            words,
            class,
            breaks,
        })
}

fn item() -> impl Strategy<Value = Item> {
    text().prop_recursive(3, 40, 6, |inner| {
        (
            prop_oneof![
                4 => Just(Layout::Block),
                2 => Just(Layout::FlexColumn),
                2 => Just(Layout::FlexRow),
                1 => Just(Layout::FlexWrap),
                2 => Just(Layout::Grid),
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
        prop::collection::vec(item(), 1..12),
    )
        .prop_map(|(width, height, padding, flex_column, items)| Template {
            width,
            height,
            padding,
            flex_column,
            items,
        })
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
        } => {
            let breaks = if breaks_apply { breaks } else { "" };
            out.push_str(&format!(
                r#"{{"t":"text","text":"{}","className":"{class} {breaks}"}}"#,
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
    }
}

fn document_json(templates: &[Template]) -> String {
    let mut out = String::from(r#"{"v":0,"pages":["#);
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
            r#"{{"size":{{"width":{},"height":{}}},"className":"p-[{}pt] text-[10pt] {flex}","children":["#,
            template.width, template.height, template.padding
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

fn config() -> Config {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(64);
    Config {
        cases,
        ..Config::default()
    }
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

    #[test]
    fn appending_content_never_reduces_the_page_count(
        template in template(),
        extra in item(),
    ) {
        let before = lay_out(&document_json(std::slice::from_ref(&template))).page_count();
        let mut longer = template;
        longer.items.push(extra);
        let after = lay_out(&document_json(&[longer])).page_count();
        prop_assert!(after >= before, "{after} pages after appending, {before} before");
    }
}
