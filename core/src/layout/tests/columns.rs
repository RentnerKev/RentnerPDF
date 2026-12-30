//! Boxes with `columns`. Pages are 210 pt wide without padding, so two
//! columns with a gap of 10 pt are 100 pt wide each, and three with 15 pt
//! 60 pt.

use super::{Laid, invariants, lay_out, view};
use crate::layout::paginate::{FragmentKind, WrapReason};

const TWO: &str = "columns-2 gap-[10pt]";
const THREE: &str = "columns-3 gap-[15pt]";

fn page(height: f32, children: &[String]) -> Laid {
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":210,"height":{height}}},"className":"text-[10pt] leading-[10pt] orphans-1 widows-1","children":[{}]}}]}}"#,
        children.join(",")
    ))
}

/// Boxes that never break, with these heights in points.
fn boxes(heights: &[u16]) -> Vec<String> {
    heights
        .iter()
        .map(|height| view(&format!("h-[{height}pt]"), &[]))
        .collect()
}

/// A paragraph with `lines` lines of 10 pt.
fn lines(classes: &str, lines: usize) -> String {
    let text = vec!["line"; lines].join("\\n");
    format!(r#"{{"t":"text","className":"{classes}","text":"{text}"}}"#)
}

/// Every line range and whole box: `page: x,y height`.
fn units(laid: &Laid) -> Vec<String> {
    laid.units()
        .iter()
        .map(|unit| {
            let fragment = unit.fragment;
            format!(
                "{}: {},{} {}",
                unit.page,
                rounded(fragment.x),
                rounded(fragment.y),
                rounded(fragment.height)
            )
        })
        .collect()
}

fn rounded(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

/// The height of every fragment of the box with columns, the first child of
/// the page.
fn heights(laid: &Laid) -> Vec<f32> {
    let id = laid.node("pages[0].children[0]");
    laid.pagination
        .pages
        .iter()
        .flat_map(|page| &page.fragments)
        .filter(|fragment| fragment.node == id && matches!(fragment.kind, FragmentKind::Box { .. }))
        .map(|fragment| rounded(fragment.height))
        .collect()
}

#[test]
fn balances_boxes() {
    let laid = page(
        500.0,
        &[view(TWO, &boxes(&[20, 20, 20])), view("h-[5pt]", &[])],
    );
    assert_eq!(
        units(&laid),
        ["0: 0,0 20", "0: 0,20 20", "0: 110,0 20", "0: 0,40 5"]
    );
    assert_eq!(heights(&laid), [40.0]);
}

#[test]
fn balances_lines() {
    let laid = page(500.0, &[view(THREE, &[lines("", 8)]), view("h-[5pt]", &[])]);
    assert_eq!(
        units(&laid),
        ["0: 0,0 30", "0: 75,0 30", "0: 150,0 20", "0: 0,30 5"]
    );
}

#[test]
fn goes_on_in_the_first_column_of_the_next_page() {
    let laid = page(50.0, &[view(TWO, &[lines("", 13)])]);
    assert_eq!(
        units(&laid),
        ["0: 0,0 50", "0: 110,0 50", "1: 0,0 20", "1: 110,0 10"]
    );
    assert_eq!(heights(&laid), [50.0, 20.0]);
}

#[test]
fn text_with_columns() {
    let laid = page(500.0, &[lines(TWO, 5)]);
    assert_eq!(units(&laid), ["0: 0,0 30", "0: 110,0 20"]);
    assert_eq!(laid.pagination.diagnostics, []);
}

#[test]
fn starts_on_the_next_page_if_nothing_fits() {
    let laid = page(50.0, &[view("h-[45pt]", &[]), view(TWO, &[lines("", 4)])]);
    assert_eq!(units(&laid), ["0: 0,0 45", "1: 0,0 20", "1: 110,0 20"]);
    let paragraph = laid.node("pages[0].children[1].children[0]");
    assert!(laid.has_diagnostic(paragraph, WrapReason::DoesNotFit));
}

#[test]
fn column_breaks() {
    let classes = |classes: &str, height: u16| view(&format!("{classes} h-[{height}pt]"), &[]);
    let after = [
        classes("break-after-column", 10),
        classes("", 20),
        classes("", 5),
    ];
    let laid = page(500.0, &[view(THREE, &after)]);
    assert_eq!(units(&laid), ["0: 0,0 10", "0: 75,0 20", "0: 150,0 5"]);
    // More breaks than columns go on on the next page.
    let before = || classes("break-before-column", 10);
    let laid = page(500.0, &[view(TWO, &[before(), before(), before()])]);
    assert_eq!(units(&laid), ["0: 0,0 10", "0: 110,0 10", "1: 0,0 10"]);
    // Outside of columns, they do nothing.
    let laid = page(500.0, &[before(), before()]);
    assert_eq!(units(&laid), ["0: 0,0 10", "0: 0,10 10"]);
}

#[test]
fn a_page_break_ends_the_columns_of_the_page() {
    let laid = page(
        500.0,
        &[view(TWO, &[lines("", 4), lines("break-before-page", 2)])],
    );
    assert_eq!(
        units(&laid),
        ["0: 0,0 20", "0: 110,0 20", "1: 0,0 10", "1: 110,0 10"]
    );
}

#[test]
fn breaks_that_are_avoided() {
    // The height of a page has no room for the second box in the first column.
    let together = view("break-inside-avoid", &[lines("", 3)]);
    let laid = page(50.0, &[view(TWO, &[lines("", 3), together])]);
    assert_eq!(units(&laid), ["0: 0,0 30", "0: 110,0 30"]);
    assert_eq!(laid.pagination.diagnostics, []);
    let heading = lines("keep-with-next", 1);
    let laid = page(50.0, &[view(TWO, &[lines("", 4), heading, lines("", 4)])]);
    assert_eq!(units(&laid), ["0: 0,0 40", "0: 110,0 10", "0: 110,10 40"]);
    // Four lines cannot be split into one and three.
    let paragraph = lines("orphans-2 widows-2", 4);
    let laid = page(40.0, &[view(TWO, &[lines("", 3), paragraph])]);
    assert_eq!(units(&laid), ["0: 0,0 30", "0: 110,0 40"]);
}

#[test]
fn space_between_boxes_is_dropped_at_the_top_of_a_column() {
    let children = [lines("mb-[6pt]", 2), lines("mt-[4pt]", 2)];
    let laid = page(500.0, &[view(TWO, &children), view("h-[5pt]", &[])]);
    assert_eq!(units(&laid), ["0: 0,0 20", "0: 110,0 20", "0: 0,20 5"]);
    // A break that is asked for keeps the space below it.
    let children = [
        lines("mb-[6pt]", 2),
        lines("mt-[4pt] break-before-column", 2),
    ];
    let laid = page(500.0, &[view(TWO, &children)]);
    assert_eq!(units(&laid), ["0: 0,0 20", "0: 110,4 20"]);
}

#[test]
fn a_box_is_split_over_columns_and_pages() {
    let card = view("p-[5pt]", &[lines("", 10)]);
    let laid = page(50.0, &[view(TWO, &[card])]);
    // Padding is only at the start and the end of the box.
    assert_eq!(units(&laid), ["0: 5,5 40", "0: 115,0 50", "1: 5,0 10"]);
    let card = laid.node("pages[0].children[0].children[0]");
    let parts: Vec<(usize, f32, f32)> = laid
        .pagination
        .pages
        .iter()
        .enumerate()
        .flat_map(|(page, content)| content.fragments.iter().map(move |part| (page, part)))
        .filter(|(_, part)| part.node == card)
        .map(|(page, part)| (page, rounded(part.x), rounded(part.height)))
        .collect();
    assert_eq!(parts, [(0, 0.0, 50.0), (0, 110.0, 50.0), (1, 0.0, 15.0)]);
}

#[test]
fn the_first_column_is_on_the_right_in_right_to_left_boxes() {
    let json = view(THREE, &[lines("", 5)]).replacen('{', r#"{"dir":"rtl","#, 1);
    let laid = page(20.0, &[json]);
    assert_eq!(units(&laid), ["0: 150,0 20", "0: 75,0 20", "0: 0,0 10"]);
}

#[test]
fn widths_and_gaps() {
    let columns = |classes: &str| {
        let laid = page(500.0, &[view(classes, &[lines("", 12)])]);
        let id = laid.node("pages[0].children[0]");
        let columns = laid.tree.node(id).columns();
        columns.map(|columns| (columns.count, rounded(columns.width), rounded(columns.gap)))
    };
    // 1em without a gap.
    assert_eq!(columns("columns-2"), Some((2, 100.0, 10.0)));
    assert_eq!(columns("columns-2 gap-0"), Some((2, 105.0, 0.0)));
    assert_eq!(
        columns("columns-2 gap-y-8 gap-x-[30pt]"),
        Some((2, 90.0, 30.0))
    );
    // As many as fit, and as wide as there is room.
    assert_eq!(
        columns("columns-[60pt]"),
        Some((3, rounded(190.0 / 3.0), 10.0))
    );
    assert_eq!(columns("columns-[2_60pt]"), Some((2, 100.0, 10.0)));
    // A single column is an ordinary box.
    assert_eq!(columns("columns-1"), None);
    assert_eq!(columns("columns-xs"), None);
    assert_eq!(columns("flex columns-2"), None);
}

#[test]
fn rows_go_on_in_the_next_column_below_the_repeated_header() {
    let row = |classes: &str| {
        format!(
            r#"{{"t":"row"{classes},"children":[{{"t":"cell","children":[{{"t":"text","text":"line"}}]}}]}}"#
        )
    };
    let mut rows = vec![row(r#","header":true"#)];
    rows.extend(std::iter::repeat_with(|| row("")).take(5));
    let table = format!(
        r#"{{"t":"table","columns":[{{"width":100}}],"children":[{}]}}"#,
        rows.join(",")
    );
    let laid = page(500.0, &[view(TWO, &[table])]);
    let lines: Vec<String> = units(&laid);
    assert_eq!(
        lines,
        [
            "0: 0,0 10",
            "0: 0,10 10",
            "0: 0,20 10",
            "0: 0,30 10",
            "0: 110,0 10",
            "0: 110,10 10",
            "0: 110,20 10",
        ]
    );
}

#[test]
fn a_fixed_height_does_not_change_the_columns() {
    for (classes, height) in [("h-[10pt]", 10.0), ("h-[80pt]", 80.0)] {
        let laid = page(500.0, &[view(&format!("{TWO} {classes}"), &[lines("", 5)])]);
        let id = laid.node("pages[0].children[0]");
        let node = laid.tree.node(id);
        assert_eq!(rounded(node.layout.size.height), height);
        assert_eq!(
            node.columns().map(|columns| rounded(columns.height)),
            Some(30.0)
        );
    }
}

#[test]
fn columns_of_a_page() {
    let json = r#"{"v":1,"pages":[{"size":{"width":210,"height":50},"className":"columns-2 gap-[10pt] text-[10pt] leading-[10pt] orphans-1 widows-1",
        "footer":{"t":"text","text":"footer"},"children":[CONTENT]}]}"#;
    let laid = lay_out(&json.replace("CONTENT", &lines("", 11)));
    assert_eq!(
        units(&laid),
        ["0: 0,0 40", "0: 110,0 40", "1: 0,0 20", "1: 110,0 10"]
    );
}

/// The lines of the paragraph in a box with columns that is painted whole.
#[test]
fn boxes_that_never_break_have_columns() {
    let columns = |around: &str| {
        let laid = page(500.0, &[view(around, &[view(TWO, &[lines("", 5)])])]);
        let id = laid.node("pages[0].children[0].children[0]");
        assert_eq!(rounded(laid.tree.node(id).layout.size.height), 30.0);
        let parts = laid.tree.whole_columns(id, 0, 0.0, 0.0).unwrap_or_default();
        parts
            .iter()
            .filter(|part| matches!(part.kind, FragmentKind::Lines { .. }))
            .map(|part| (rounded(part.x), rounded(part.height)))
            .collect::<Vec<_>>()
    };
    for around in ["grid", "h-[80pt]"] {
        assert_eq!(columns(around), [(0.0, 30.0), (110.0, 20.0)], "{around}");
    }
}

#[test]
fn the_last_lines_of_a_page_break_rules_where_no_column_holds_them_all() {
    // The rest of three lines needs the first column and the padding below
    // it, which together are taller than the page.
    let laid = page(
        32.0,
        &[view(
            &format!("{TWO} pb-[4pt] orphans-3 widows-3"),
            &[lines("", 9)],
        )],
    );
    assert_eq!(
        units(&laid),
        ["0: 0,0 30", "0: 110,0 30", "1: 0,0 20", "1: 110,0 10"]
    );
    invariants::check(&laid).unwrap();
}
