//! Boxes that meet at their first baselines: `items-baseline` and
//! `self-baseline`. The rules are those of Chromium.

use super::paint::prepared_with;
use super::{FONTS, assert_close, lay_out, view};
use crate::engine::FontSet;
use crate::layout::placements::painted_children;
use crate::test_support::font_registry;

/// A text of 10 pt on lines of 12 pt, unless `class` says otherwise.
fn text(class: &str) -> String {
    format!(r#"{{"t":"text","className":"{class}","text":"Hx"}}"#)
}

/// The first baseline of a text in Noto Sans from its top.
fn text_baseline(size: f32, leading: f32) -> f32 {
    let (ascent, descent) = (1.069 * size, 0.293 * size);
    (leading - ascent - descent) / 2.0 + ascent
}

fn page(content: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":400,"height":400}},"className":"text-[10pt] leading-[12pt]","children":[{content}]}}]}}"#
    )
}

/// The height of the first box and the tops of the boxes in it.
fn tops(content: &str) -> (f32, Vec<f32>) {
    let laid = lay_out(&page(content));
    let tree = &laid.tree;
    let container = tree.node(tree.templates[0].root).children[0];
    let mut tops = Vec::new();
    painted_children(tree, container, 0.0, 0.0, |_, _, y| tops.push(y));
    (tree.node(container).layout.size.height, tops)
}

/// Where `item` has its baseline, from its top: next to a box without text,
/// which has it at its bottom edge.
#[track_caller]
fn assert_baseline(item: &str, expected: f32) {
    for container in ["flex", "grid grid-cols-2"] {
        let probe = view("h-[100pt]", &[]);
        let container = format!("{container} items-baseline");
        let (_, tops) = tops(&view(&container, &[probe, item.to_owned()]));
        assert!(
            (100.0 - tops[1] - expected).abs() < 0.01,
            "{container}, {item}: {} instead of {expected}",
            100.0 - tops[1]
        );
    }
}

#[test]
fn a_line_in_the_middle_of_a_field_has_its_baseline_there() {
    let field = |class: &str, multiline: bool| {
        format!(
            r#"{{"t":"view","className":"{class}","field":{{"type":"text","name":"a","label":"A","multiline":{multiline}}}}}"#
        )
    };
    let line = text_baseline(10.0, 12.0);
    for (class, top, middle) in [
        ("border-0 p-0", 0.0, 0.0),
        ("border-0 p-0 h-[30pt]", 0.0, 9.0),
        ("border-0 p-0 h-[90pt]", 0.0, 39.0),
        ("border-0 p-0 pt-[10pt] h-[30pt]", 10.0, 14.0),
        ("border-0 p-0 h-[6pt]", 0.0, -3.0),
    ] {
        assert_baseline(&field(class, false), middle + line);
        assert_baseline(&field(class, true), top + line);
    }
}

#[test]
fn a_box_to_tick_is_in_the_middle_of_the_line_beside_it() {
    let line = text_baseline(10.0, 12.0);
    for (class, side) in [("size-[12pt]", 12.0), ("size-[8pt]", 8.0), ("", 10.5)] {
        for field in [r#""type":"checkbox""#, r#""type":"radio","value":"b""#] {
            let node = format!(
                r#"{{"t":"view","className":"{class}","field":{{{field},"name":"a","label":"A"}}}}"#
            );
            assert_baseline(&node, side / 2.0 + line - 6.0);
        }
    }
}

/// The baselines of the texts of every page.
fn text_baselines(content: &str, fonts: &FontSet) -> Vec<Vec<f32>> {
    let pages = prepared_with(&page(content), fonts).pages;
    pages
        .iter()
        .map(|page| page.glyph_runs().map(|run| run.baseline).collect())
        .collect()
}

#[test]
fn texts_share_their_baseline() {
    let fonts = FontSet::new(
        0,
        0,
        font_registry([
            "web/src/fonts/NotoSans-Regular.ttf",
            "fixtures/fonts/OpenSans-Variable-Subset.ttf",
        ]),
    );
    let sans = |class: &str| format!(r#"{{"t":"text","className":"{class}","text":"Sans"}}"#);
    for container in [
        "flex",
        "flex flex-row-reverse",
        "flex flex-wrap",
        "flex flex-wrap-reverse",
        "flex h-[200pt]",
        "grid grid-cols-2",
        "grid grid-cols-2 h-[200pt]",
    ] {
        for [first, second] in [
            ["text-xs", "text-lg"],
            ["text-xs", "text-lg leading-none"],
            ["text-lg", "text-lg font-['Open_Sans']"],
            ["text-xs p-2 border-4", "text-lg mt-3 mb-5"],
        ] {
            for dir in ["ltr", "rtl"] {
                let baselines = |alignment: &str| {
                    let row = format!(
                        r#"{{"t":"view","dir":"{dir}","className":"{container} {alignment}","children":[{},{}]}}"#,
                        sans(first),
                        sans(second)
                    );
                    text_baselines(&row, &fonts).remove(0)
                };
                let aligned = baselines("items-baseline");
                assert_eq!(aligned.len(), 2);
                assert_close(aligned[0], aligned[1]);
                let others = baselines("items-start");
                assert!(others[0] != others[1], "{container}: {first}, {second}");
            }
        }
    }
}

#[test]
fn boxes_have_the_baseline_of_their_first_line() {
    let line = text_baseline(10.0, 12.0);
    let large = text_baseline(20.0, 24.0);
    let big = || text("text-[20pt] leading-[24pt]");
    let flat = |height: &str| view(height, &[]);
    for (item, expected) in [
        (text(""), line),
        (text("p-[4pt] border-[1pt] mt-[7pt]"), line + 5.0),
        (view("", &[text(""), big()]), line),
        (view("pt-[3pt]", &[view("mt-[2pt]", &[big()])]), large + 5.0),
        // Boxes without text do not count.
        (view("", &[flat("h-[5pt]"), text("")]), line + 5.0),
        (view("", &[view("hidden", &[big()]), text("")]), line),
        (
            view("relative", &[view("absolute", &[big()]), text("")]),
            line,
        ),
        // Without any text, it is the bottom edge.
        (flat("h-[20pt] mb-[9pt]"), 20.0),
        (view("p-[3pt]", &[flat("h-[20pt]")]), 26.0),
        // Lines below the bottom edge count unless they are cut off.
        (view("h-[4pt]", &[text("")]), line),
        (view("h-[4pt] overflow-hidden", &[text("")]), 4.0),
    ] {
        assert_baseline(&item, expected);
    }
}

#[test]
fn containers_pass_on_the_baseline_of_their_first_row() {
    let line = text_baseline(10.0, 12.0);
    let large = text_baseline(20.0, 24.0);
    let big = || text("text-[20pt] leading-[24pt]");
    let box_of = |height: &str| view(height, &[]);
    for (class, children, expected) in [
        // That of the first box.
        ("flex", vec![text(""), big()], line),
        ("flex items-end", vec![text(""), big()], line + 12.0),
        ("flex h-[42pt] items-center", vec![text("")], line + 15.0),
        ("grid grid-cols-2", vec![big(), text("")], large),
        ("flex", vec![box_of("h-[30pt] w-[5pt]"), text("")], 30.0),
        // Or the one that boxes of the first row share.
        ("flex items-baseline", vec![text(""), big()], large),
        (
            "grid grid-cols-2 items-baseline",
            vec![text(""), big()],
            large,
        ),
        (
            "flex",
            vec![
                text(""),
                text("self-baseline mt-[6pt]"),
                text("self-baseline"),
            ],
            line + 6.0,
        ),
        // Of the first of several rows.
        ("flex flex-col", vec![text(""), big()], line),
        ("grid", vec![big(), text("")], large),
        (
            "flex flex-wrap w-[20pt] items-baseline",
            vec![text(""), text("w-[15pt]")],
            line,
        ),
        // At the top, also where the first one is at the bottom.
        ("flex flex-col-reverse", vec![text(""), big()], large),
        (
            "flex flex-wrap-reverse w-[40pt]",
            vec![text("w-[30pt]"), text("w-[30pt] pt-[2pt]")],
            line + 2.0,
        ),
        ("columns-2", vec![text(""), text("")], line),
    ] {
        assert_baseline(&view(class, &children), expected);
    }
    // Cells are aligned in the middle: where their content can end.
    let cells = r#"{"t":"cell","className":"p-[3pt]","children":[{"t":"text","text":"a"}]},{"t":"cell","className":"p-[1pt]","children":[{"t":"text","text":"b"}]}"#;
    let row = format!(r#"{{"t":"row","children":[{cells}]}}"#);
    let table = format!(r#"{{"t":"table","columns":[{{}},{{}}],"children":[{row},{row}]}}"#);
    assert_baseline(&view("w-[60pt]", &[table]), 17.0);
}

#[test]
fn rows_grow_with_the_boxes_that_move() {
    // 18.88 pt above the baseline and 11.12 below it, and 19.76 and 4.24.
    let low = text("leading-[30pt]");
    let high = text("text-[20pt] leading-[24pt]");
    let above = text_baseline(20.0, 24.0);
    let below = 30.0 - text_baseline(10.0, 30.0);
    for container in ["flex", "flex flex-wrap", "grid grid-cols-2"] {
        let container = format!("{container} items-baseline");
        let (height, own) = tops(&view(&container, &[low.clone(), high.clone()]));
        assert_close(height, above + below);
        assert_close(own[0], above + below - 30.0);
        assert_close(own[1], 0.0);
        // Margins are part of the boxes.
        let margins = text("text-[20pt] leading-[24pt] mt-[5pt] mb-[9pt]");
        let (height, own) = tops(&view(&container, &[low.clone(), margins]));
        assert_close(height, above + 5.0 + (24.0 - above + 9.0));
        assert_close(own[1], 5.0);
    }
}

#[test]
fn every_row_has_its_own_baseline() {
    let small = text("w-[50pt]");
    let large = text("w-[50pt] text-[20pt] leading-[24pt]");
    let shift = text_baseline(20.0, 24.0) - text_baseline(10.0, 12.0);
    let items = [small.clone(), large.clone(), large, small];
    for (container, expected) in [
        ("flex flex-wrap", [shift, 0.0, 24.0, 24.0 + shift]),
        ("flex flex-wrap-reverse", [24.0 + shift, 24.0, 0.0, shift]),
        ("grid grid-cols-2", [shift, 0.0, 24.0, 24.0 + shift]),
    ] {
        let container = format!("{container} w-[100pt] items-baseline");
        let (height, tops) = tops(&view(&container, &items));
        assert_close(height, 48.0);
        for (actual, expected) in tops.into_iter().zip(expected) {
            assert_close(actual, expected);
        }
    }
}

#[test]
fn only_boxes_in_rows_without_automatic_margins_meet() {
    let large = text("text-[20pt] leading-[24pt]");
    let shift = text_baseline(20.0, 24.0) - text_baseline(10.0, 12.0);
    for (container, class, expected) in [
        ("flex items-baseline", "", shift),
        ("grid grid-cols-2 items-baseline", "", shift),
        ("flex items-baseline", "self-end", 12.0),
        ("flex items-baseline", "my-auto", 6.0),
        ("grid grid-cols-2 items-baseline", "mt-auto", 12.0),
        // Alone, a box stays at the top of the row.
        ("flex", "self-baseline", 0.0),
        ("grid grid-cols-2", "self-baseline", 0.0),
        ("flex flex-col items-baseline", "", 24.0),
    ] {
        let (_, tops) = tops(&view(container, &[large.clone(), text(class)]));
        assert_close(tops[1], expected);
    }
}

#[test]
fn pictures_stand_on_the_baseline() {
    let line = text_baseline(20.0, 24.0);
    let svg = r#"{"t":"svg","asset":0,"className":"h-[8pt] w-[8pt] mb-[1pt]"}"#;
    let laid = super::try_lay_out_with_assets(
        &page(&view(
            "flex items-baseline",
            &[text("text-[20pt] leading-[24pt]"), svg.to_owned()],
        )),
        vec![br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#.to_vec()],
        &crate::limits::Limits::default(),
    )
    .expect("layout");
    let layout = |path: &str| laid.tree.node(laid.node(path)).layout;
    let picture = layout("pages[0].children[0].children[1]");
    assert_close(picture.location.y + picture.size.height, line);
}

#[test]
fn rows_keep_their_baseline_on_the_next_page() {
    let row = |container: &str| {
        let texts = [text(""), text("text-[20pt] leading-[24pt]")];
        view(&format!("{container} items-baseline"), &texts)
    };
    for container in ["flex", "grid grid-cols-2"] {
        let content = [view("h-[390pt]", &[]), row(container)];
        let pages = text_baselines(&content.join(","), &FONTS);
        assert_eq!(pages.iter().map(Vec::len).collect::<Vec<_>>(), [0, 2]);
        assert_close(pages[1][0], text_baseline(20.0, 24.0));
        assert_close(pages[1][0], pages[1][1]);
    }
}
