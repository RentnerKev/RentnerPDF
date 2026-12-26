//! `invisible` boxes and texts keep their space, but nothing of them is
//! painted, clickable or a bookmark; `visible` shows what is in them again.

use proptest::prelude::*;

use super::paint::prepared;
use super::{lay_out, view};
use crate::display::{DisplayItem, DisplayList};

/// A page 200 pt wide with `properties` and `children`.
fn document(properties: &str, children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":400}},{properties}"children":[{children}]}}]}}"#
    )
}

fn text(text: &str, class: &str) -> String {
    format!(r#"{{"t":"text","text":"{text}","className":"{class}"}}"#)
}

/// The words on the first page and how many shapes and images it draws. What
/// only surrounds items, like a clip, draws nothing.
fn painted(list: &DisplayList) -> (Vec<&str>, usize) {
    let page = &list.pages[0];
    let words = page
        .glyph_runs()
        .flat_map(|run| run.text.split_whitespace())
        .collect();
    let is_drawn = |item: &&DisplayItem| {
        !matches!(
            item,
            DisplayItem::Glyphs(_)
                | DisplayItem::PushClip(_)
                | DisplayItem::PopClip
                | DisplayItem::PushOpacity(_)
                | DisplayItem::PopOpacity
                | DisplayItem::PushTransform(_)
                | DisplayItem::PopTransform
        )
    };
    (words, page.items.iter().filter(is_drawn).count())
}

/// Where the last glyph run on the first page starts, and its baseline.
fn last_run(children: &str) -> (f32, f32) {
    let list = lay_out(&document("", children)).display();
    let runs = list.pages[0].glyph_runs();
    runs.last().map(|run| (run.x, run.baseline)).expect("a run")
}

#[track_caller]
fn assert_painted(children: &str, words: &[&str], shapes: usize) {
    let list = lay_out(&document("", children)).display();
    assert_eq!(painted(&list), (words.to_vec(), shapes));
}

const DECORATED: &str = "h-[40pt] rounded-md border bg-sky-200 bg-linear-to-r from-red-500 to-blue-500 shadow-md inset-shadow-sm ring-2 outline-2 underline";

#[test]
fn an_invisible_box_paints_nothing_and_keeps_its_space() {
    let content = [
        text("Gone", ""),
        view("bg-red-500 h-4", &[]),
        view("overflow-hidden opacity-50 rotate-3", &[text("Gone", "")]),
        view("absolute top-0 bg-red-500 size-4", &[]),
    ];
    let children = |visibility: &str| {
        let first = view(&format!("relative {DECORATED} {visibility}"), &content);
        format!("{first},{}", text("After", ""))
    };
    assert_painted(&children("invisible"), &["After"], 0);
    let after = |visibility: &str| last_run(&children(visibility)).1;
    assert_eq!(after("invisible"), after("visible"));
}

#[test]
fn a_visible_child_shows_again() {
    let children = view(
        "invisible bg-red-500",
        &[
            text("Gone", ""),
            view("visible bg-sky-200", &[text("Shown", "")]),
            view("bg-red-500", &[text("Shown", "visible")]),
            view("visible", &[text("Gone", "invisible underline")]),
        ],
    );
    assert_painted(&children, &["Shown", "Shown"], 1);
}

#[test]
fn invisible_words_leave_a_gap_in_their_line() {
    let line = |visibility: &str| {
        format!(
            r#"{{"t":"text","text":["one ",{{"t":"span","className":"{visibility} bg-red-500 underline","text":["two ",{{"t":"span","className":"visible","text":"three"}}," four"]}}," five"]}}"#
        )
    };
    // The background belongs to the invisible span, the line to its text.
    assert_painted(&line("invisible"), &["one", "three", "five"], 1);
    assert_eq!(last_run(&line("invisible")), last_run(&line("visible")));
    // The other way round: only a word of a paragraph can be seen.
    assert_painted(
        r#"{"t":"text","className":"invisible underline","text":["one ",{"t":"span","className":"visible","text":"two"}," three"]}"#,
        &["two"],
        1,
    );
}

#[test]
fn tables_hide_rows_and_cells() {
    let row = |class: &str, cells: &[(&str, &str)]| {
        let cells: Vec<_> = cells
            .iter()
            .map(|(class, word)| {
                format!(
                    r#"{{"t":"cell","className":"bg-sky-200 {class}","children":[{}]}}"#,
                    text(word, "")
                )
            })
            .collect();
        format!(
            r#"{{"t":"row","className":"bg-gray-200 {class}","children":[{}]}}"#,
            cells.join(",")
        )
    };
    let table = |class: &str, rows: &[String]| {
        format!(
            r#"{{"t":"table","className":"border {class}","children":[{}]}}"#,
            rows.join(",")
        )
    };
    let rows = [
        row("", &[("", "a"), ("invisible", "b")]),
        row("invisible", &[("", "c"), ("visible", "d")]),
    ];
    // The four sides of the table's border, a row and two cells.
    assert_painted(&table("", &rows), &["a", "d"], 7);
    assert_painted(&table("invisible", &rows), &["d"], 1);
}

#[test]
fn invisible_rows_count_in_running_totals() {
    let row = |class: &str| {
        let cells = r#"{"t":"cell","children":[]},{"t":"cell","value":5,"children":[]}"#;
        format!(r#"{{"t":"row","className":"h-[30pt] {class}","children":[{cells}]}}"#)
    };
    let table = |class: &str| {
        let rows = [row(""), row(class), row(""), row("")].join(",");
        let json = format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":110}},"children":[{{"t":"table","columns":[{{}},{{"sum":true}}],"runningTotals":{{"carryForwardLabel":"Sum","broughtForwardLabel":"From"}},"children":[{rows}]}}]}}]}}"#
        );
        let list = prepared(&json);
        painted(&list).0.join(" ")
    };
    // Three rows and the sum fit on the first page.
    assert_eq!(table(""), "5 5 5 Sum 15");
    assert_eq!(table("invisible"), "5 5 Sum 15");
    assert_eq!(table("hidden"), "5 5 5", "the rest fits without the row");
}

#[test]
fn invisible_links_and_headings_lead_nowhere() {
    let list = lay_out(&document(
        "",
        r##"
        {"t":"view","href":"https://example.com/box","className":"invisible h-4"},
        {"t":"text","text":["See ",
            {"t":"span","href":"https://example.com/gone","className":"invisible","text":"this"}," or ",
            {"t":"span","href":"#target","text":["that ",{"t":"span","className":"invisible","text":"very"}," page"]}]},
        {"t":"text","role":"h1","className":"invisible","text":"Gone"},
        {"t":"text","role":"h1","text":["Chapter ",{"t":"span","className":"invisible","text":"draft "},"one"]},
        {"t":"text","role":"h1","className":"invisible","text":["Not ",{"t":"span","className":"visible","text":"but this"}]},
        {"t":"view","id":"target","className":"invisible h-4","bookmark":{"title":"Gone"}}"##,
    ))
    .display();
    // The part before the gap and the one after it.
    assert_eq!(list.pages[0].links.len(), 2);
    let titles: Vec<_> = list.outline.iter().map(|entry| &*entry.title).collect();
    assert_eq!(titles, ["Chapter one", "but this"]);
    // The place itself can still be reached.
    let anchors: Vec<_> = list.anchors.iter().map(|anchor| &*anchor.name).collect();
    assert_eq!(anchors, ["target"]);
}

#[test]
fn links_say_what_can_be_read_of_them() {
    let list = prepared(
        r#"{"v":1,"tagged":true,"meta":{"lang":"en"},"pages":[{"children":[
            {"t":"text","text":[{"t":"span","href":"https://example.com/a","text":["Read ",{"t":"span","className":"invisible","text":"not "},"this"]}]},
            {"t":"view","href":"https://example.com/b","children":[
                {"t":"text","className":"invisible","text":"Gone"},
                {"t":"text","text":["Shown ",{"t":"span","className":"invisible","text":"gone "},"too"]}]}
        ]}]}"#,
    );
    let labels: Vec<_> = list.pages[0]
        .links
        .iter()
        .filter_map(|link| link.alt.as_deref())
        .collect();
    assert_eq!(labels, ["Read this", "Read this", "Shown too"]);
}

#[test]
fn an_invisible_page_is_empty() {
    let list = lay_out(&document(
        r#""className":"invisible bg-sky-200 bg-linear-to-r from-red-500 to-blue-500","header":{"t":"text","text":"Gone"},"footer":{"t":"text","className":"visible","text":"Shown"},"#,
        &text("Gone", ""),
    ))
    .display();
    assert_eq!(painted(&list), (vec!["Shown"], 0));
}

#[test]
fn placeholders_can_be_invisible() {
    assert_painted(
        r#"{"t":"text","text":["Page ",{"t":"span","className":"invisible","text":[{"t":"pageNumber"}," of "]},{"t":"totalPages"}]}"#,
        &["Page", "1"],
        0,
    );
}

/// A box or, without children, a text, with its layout and its visibility.
#[derive(Debug, Clone)]
struct Item {
    layout: &'static str,
    visibility: &'static str,
    children: Vec<Item>,
}

fn items() -> impl Strategy<Value = Vec<Item>> {
    let visibility = || prop::sample::select(vec!["", "", "", "invisible", "visible"]);
    let leaf = (
        prop::sample::select(vec!["", "underline", "bg-red-500 p-[3pt]", "text-center"]),
        visibility(),
    )
        .prop_map(|(layout, visibility)| Item {
            layout,
            visibility,
            children: Vec::new(),
        });
    let tree = leaf.prop_recursive(3, 40, 5, move |inner| {
        let layouts = vec![
            "",
            "border p-[4pt]",
            "flex flex-wrap gap-[4pt]",
            "flex flex-col items-center-safe",
            "grid grid-cols-2 justify-items-end",
            "columns-2",
            "overflow-hidden opacity-50 rotate-3",
        ];
        (
            prop::sample::select(layouts),
            visibility(),
            prop::collection::vec(inner, 1..5),
        )
            .prop_map(|(layout, visibility, children)| Item {
                layout,
                visibility,
                children,
            })
    });
    prop::collection::vec(tree, 1..12)
}

/// Writes the items, with their visibility if `hides`, and collects the
/// words that can be seen. Every text is one word of its own.
fn write(
    items: &[Item],
    hides: bool,
    inherited: bool,
    count: &mut u32,
    seen: &mut Vec<String>,
) -> String {
    let nodes: Vec<_> = items
        .iter()
        .map(|item| {
            let is_visible = match item.visibility {
                "" => inherited,
                visibility => visibility == "visible",
            };
            let visibility = if hides { item.visibility } else { "" };
            let class = format!("{} {visibility}", item.layout);
            if item.children.is_empty() {
                *count += 1;
                let word = format!("w{count}");
                let node = text(&word, &class);
                if is_visible {
                    seen.push(word);
                }
                return node;
            }
            let children = write(&item.children, hides, is_visible, count, seen);
            format!(r#"{{"t":"view","className":"{class}","children":[{children}]}}"#)
        })
        .collect();
    nodes.join(",")
}

/// Page, place and word of every glyph run.
fn places(children: &str) -> Vec<(usize, f32, f32, String)> {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":120}},"children":[{children}]}}]}}"#
    );
    let list = lay_out(&json).display();
    let mut places = Vec::new();
    for (index, page) in list.pages.iter().enumerate() {
        places.extend(
            page.glyph_runs()
                .map(|run| (index, run.x, run.baseline, run.text.trim().to_owned())),
        );
    }
    places
}

proptest! {
    #[test]
    fn hiding_boxes_moves_nothing(items in items()) {
        let mut seen = Vec::new();
        let hidden = write(&items, true, true, &mut 0, &mut seen);
        let shown = write(&items, false, true, &mut 0, &mut Vec::new());
        let mut expected = places(&shown);
        expected.retain(|(.., word)| seen.contains(word));
        prop_assert_eq!(places(&hidden), expected);
    }
}
