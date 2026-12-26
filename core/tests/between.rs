//! `space-*` and `divide-*` render like margin and border classes written on
//! every child but the last, before the classes of the child itself: random
//! documents with either must have the same bytes.

mod common;

use std::sync::LazyLock;

use proptest::prelude::*;
use proptest::test_runner::Config;
use rentnerpdf::Engine;

use common::{count, engine, page_count};

static ENGINE: LazyLock<Engine> = LazyLock::new(engine);

/// The classes of a parent and what they set on a child.
type Rule = (&'static str, &'static str);

const NO_RULE: Rule = ("", "");
const SPACE: &[Rule] = &[
    NO_RULE,
    ("space-y-[6pt]", "mt-0 mb-[6pt]"),
    ("space-y-4 space-y-reverse", "mt-4 mb-0"),
    ("-space-y-px", "mt-0 -mb-px"),
    ("space-x-[5pt]", "ms-0 me-[5pt]"),
    ("space-x-reverse space-x-2", "ms-2 me-0"),
    ("space-x-[5%] space-y-1", "ms-0 me-[5%] mt-0 mb-1"),
];
const LINES: &[Rule] = &[
    NO_RULE,
    ("divide-y", "border-t-0 border-b"),
    (
        "divide-y-[2pt] divide-y-reverse",
        "border-t-[2pt] border-b-0",
    ),
    ("divide-x-4", "border-s-0 border-e-4"),
    ("divide-x divide-x-reverse", "border-s border-e-0"),
    (
        "divide-x divide-y-2",
        "border-s-0 border-e border-t-0 border-b-2",
    ),
];
const LINE_STYLES: &[Rule] = &[
    NO_RULE,
    ("divide-red-500", "border-red-500"),
    ("divide-dashed", "border-dashed"),
    (
        "divide-double divide-blue-500/50",
        "border-double border-blue-500/50",
    ),
    ("divide-none", "border-none"),
];
const LAYOUTS: &[&str] = &[
    "",
    "",
    "flex",
    "flex flex-col",
    "flex flex-wrap",
    "flex flex-row-reverse",
    "grid grid-cols-3 gap-[2pt]",
    "columns-2",
];
const OWN: &[&str] = &[
    "",
    "",
    "",
    "p-[3pt]",
    "mb-[9pt]",
    "my-0",
    "mx-auto w-[40pt]",
    "border",
    "border-b-green-500 border-b-[3pt]",
    "border-dotted",
    "odd:bg-[#eee]",
    "last:p-[2pt] first:mt-[4pt]",
    "hidden",
    "absolute",
    "break-inside-avoid",
    "break-before-page",
    "keep-with-next",
];

#[derive(Debug, Clone)]
enum Content {
    Text(usize),
    View(&'static str, Vec<Item>),
    /// Body rows with a number of cells, and whether a header row and a
    /// footer row follow them in the document.
    Table(Vec<Item>, [bool; 2]),
}

#[derive(Debug, Clone)]
struct Item {
    own: &'static str,
    rtl: bool,
    /// What it sets on its children.
    rules: [Rule; 3],
    content: Content,
}

fn rules() -> impl Strategy<Value = [Rule; 3]> {
    [
        prop::sample::select(SPACE),
        prop::sample::select(LINES),
        prop::sample::select(LINE_STYLES),
    ]
}

fn item(content: impl Strategy<Value = Content>) -> impl Strategy<Value = Item> {
    (
        prop::sample::select(OWN),
        prop::bool::weighted(0.15),
        rules(),
        content,
    )
        .prop_map(|(own, rtl, rules, content)| Item {
            own,
            rtl,
            rules,
            content,
        })
}

fn items() -> impl Strategy<Value = Vec<Item>> {
    let text = || (0_usize..30).prop_map(Content::Text);
    let cell = item(prop::collection::vec(item(text()), 0..3).prop_map(|c| Content::View("", c)));
    let row = item(prop::collection::vec(cell, 3).prop_map(|cells| Content::View("", cells)));
    let table = (prop::collection::vec(row, 1..6), any::<[bool; 2]>())
        .prop_map(|(rows, sections)| Content::Table(rows, sections));
    let leaf = prop_oneof![5 => item(text()).boxed(), 1 => item(table).boxed()];
    let tree = leaf.prop_recursive(3, 40, 5, |inner| {
        item(
            (
                prop::sample::select(LAYOUTS),
                prop::collection::vec(inner, 0..5),
            )
                .prop_map(|(layout, children)| Content::View(layout, children)),
        )
        .boxed()
    });
    prop::collection::vec(tree, 1..7)
}

/// Writes documents with the classes on the parents, or with their effect
/// written on the children.
struct Writer {
    explicit: bool,
}

impl Writer {
    /// The classes of a node with those that `parent` sets on it.
    fn classes(&self, item: &Item, layout: &str, parent: Option<&[Rule; 3]>) -> String {
        let mut classes = Vec::new();
        if self.explicit {
            classes.extend(parent.into_iter().flatten().map(|rule| rule.1));
        } else if !matches!(item.content, Content::Text(_)) {
            classes.extend(item.rules.iter().map(|rule| rule.0));
        }
        classes.extend([layout, item.own]);
        classes.join(" ")
    }

    fn node(&self, kind: &str, item: &Item, parent: Option<&[Rule; 3]>) -> String {
        let layout = match item.content {
            Content::View(layout, _) => layout,
            _ => "",
        };
        let classes = self.classes(item, layout, parent);
        // Rows take the direction of their table.
        let dir = if item.rtl && kind != "row" {
            r#","dir":"rtl""#
        } else {
            ""
        };
        let content = match &item.content {
            Content::Text(words) => format!(r#""text":"{}""#, vec!["word"; *words].join(" ")),
            Content::View(_, children) => {
                let kind = match kind {
                    "row" => "cell",
                    _ => "",
                };
                format!(
                    r#""children":[{}]"#,
                    self.children(kind, children, &item.rules)
                )
            }
            Content::Table(rows, sections) => {
                format!(
                    r#""children":[{}]"#,
                    self.rows(rows, *sections, &item.rules)
                )
            }
        };
        format!(r#"{{"t":"{kind}","className":"{classes}"{dir},{content}}}"#)
    }

    /// Children of the kind `kind`, or of their own kinds if it is empty.
    fn children(&self, kind: &str, children: &[Item], rules: &[Rule; 3]) -> String {
        let last = children.len().saturating_sub(1);
        children
            .iter()
            .enumerate()
            .map(|(index, child)| {
                let own = match child.content {
                    Content::Text(_) => "text",
                    Content::View(..) => "view",
                    Content::Table(..) => "table",
                };
                let kind = if kind.is_empty() { own } else { kind };
                self.node(kind, child, (index < last).then_some(rules))
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn rows(&self, rows: &[Item], [header, footer]: [bool; 2], rules: &[Rule; 3]) -> String {
        let last = rows.len() - 1;
        let mut json: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.node("row", row, (index < last || footer).then_some(rules)))
            .collect();
        // Both stand behind the body in the document, but not on the page.
        for (is_present, section, is_last) in [(footer, "footer", true), (header, "header", false)]
        {
            if is_present {
                let row = self.node("row", &rows[0], (!is_last).then_some(rules));
                json.push(row.replacen('{', &format!(r#"{{"{section}":true,"#), 1));
            }
        }
        json.join(",")
    }

    fn document(&self, height: u16, page: &[Rule; 3], items: &[Item]) -> String {
        let classes = if self.explicit {
            String::new()
        } else {
            page.map(|rule| rule.0).join(" ")
        };
        format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":300,"height":{height}}},"className":"p-[10pt] text-[9pt] leading-[11pt] {classes}","children":[{}]}}]}}"#,
            self.children("", items, page)
        )
    }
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
    fn classes_between_children_render_like_classes_on_them(
        items in items(),
        page in rules(),
        height in 120_u16..500,
    ) {
        let short = Writer { explicit: false }.document(height, &page, &items);
        let explicit = Writer { explicit: true }.document(height, &page, &items);
        let render = |json: &str| {
            ENGINE
                .render(json)
                .map_err(|error| TestCaseError::fail(format!("{error}\n{json}")))
        };
        let same = render(&short)? == render(&explicit)?;
        prop_assert!(same, "{short}\n{explicit}");
    }
}

#[test]
fn lines_and_space_go_on_across_pages() {
    let item = r#"{"t":"text","text":"line"}"#;
    let list = [item; 40].join(",");
    let document = |classes: &str| {
        format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":200}},"className":"text-[10pt] leading-[10pt]","children":[{{"t":"view","className":"{classes}","children":[{list}]}}]}}]}}"#
        )
    };
    let render = |classes: &str| ENGINE.render(&document(classes)).expect("renders");
    // 40 lines of 10 pt, then 39 gaps of 10 pt: two and four pages.
    assert_eq!(page_count(&render("")), 2);
    assert_eq!(page_count(&render("space-y-[10pt]")), 4);
    let lines = render("divide-y-[1pt] divide-[#ff0000]");
    let red: usize = common::page_contents(&lines)
        .iter()
        .map(|page| count(page.as_bytes(), "1 0 0 rg"))
        .sum();
    assert!(red >= 1, "no red line");
}
