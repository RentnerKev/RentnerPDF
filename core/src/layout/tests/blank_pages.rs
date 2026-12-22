//! Blank pages before content that has to start on a left (even) or right
//! (odd) page.

use super::super::tree::Break;
use super::{assert_close, lay_out, try_lay_out, view};
use crate::display::{DisplayItem, DisplayList};
use crate::error::ErrorCode;
use crate::limits::Limits;

fn text(value: &str, class: &str) -> String {
    format!(r#"{{"t":"text","text":"{value}","className":"{class}"}}"#)
}

/// A page template 200 pt wide and 100 pt tall; `extra` adds fields.
fn template(extra: &str, children: &[String]) -> String {
    format!(
        r#"{{"size":{{"width":200,"height":100}}{extra},"children":[{}]}}"#,
        children.join(",")
    )
}

fn document(templates: &[String]) -> String {
    format!(r#"{{"v":1,"pages":[{}]}}"#, templates.join(","))
}

/// The texts of each page, joined with `|`; a page without any is empty.
fn texts(json: &str) -> Vec<String> {
    texts_of(&lay_out(json).display())
}

fn texts_of(display: &DisplayList) -> Vec<String> {
    display
        .pages
        .iter()
        .map(|page| {
            let runs: Vec<_> = page.glyph_runs().map(|run| run.text.trim()).collect();
            runs.join("|")
        })
        .collect()
}

fn pages_of(children: &[String]) -> Vec<String> {
    texts(&document(&[template("", children)]))
}

const PAGE_X_OF_Y: &str = r#"{"t":"text","text":[{"t":"pageNumber"}," of ",{"t":"totalPages"}]}"#;

#[test]
fn the_side_wins_over_a_plain_break_and_the_later_side_over_the_earlier() {
    assert_eq!(Break::Page.join(Break::Left), Break::Left);
    assert_eq!(Break::Right.join(Break::Page), Break::Right);
    assert_eq!(Break::Left.join(Break::Right), Break::Right);
    assert_eq!(Break::Right.join(Break::Left), Break::Left);
    assert_eq!(Break::Left.join(Break::Avoid), Break::Left);
    assert_eq!(Break::Avoid.join(Break::Page), Break::Page);
    assert_eq!(Break::Auto.join(Break::Avoid), Break::Avoid);
}

#[test]
fn a_blank_page_comes_before_a_page_of_the_other_side() {
    for class in ["break-before-right", "break-before-left"] {
        let pages = pages_of(&[text("A", ""), text("B", class)]);
        let expected: &[&str] = if class == "break-before-right" {
            &["A", "", "B"]
        } else {
            &["A", "B"]
        };
        assert_eq!(pages, expected, "{class}");
    }
    let pages = pages_of(&[
        text("A", "break-after-right"),
        text("B", "break-after-left"),
        text("C", "break-after-left"),
        text("D", ""),
    ]);
    assert_eq!(pages, ["A", "", "B", "C", "", "D"]);
}

#[test]
fn breaks_that_meet_add_one_blank_page_at_most() {
    let pages = pages_of(&[
        text("A", "break-after-left"),
        text("B", "break-before-right"),
    ]);
    assert_eq!(pages, ["A", "", "B"]);
    // The first child's break is that of the box around it.
    let nested = format!(
        r#"{{"t":"view","className":"break-before-right","children":[{}]}}"#,
        text("B", "break-before-right")
    );
    let pages = pages_of(&[text("A", "break-after-right"), nested]);
    assert_eq!(pages, ["A", "", "B"]);
}

#[test]
fn nothing_comes_before_the_first_or_after_the_last_content() {
    for class in [
        "break-before-left",
        "break-before-right",
        "break-after-left",
        "break-after-right",
    ] {
        assert_eq!(pages_of(&[text("A", class)]), ["A"], "{class}");
    }
}

#[test]
fn blank_pages_count_and_look_like_the_pages_around_them() {
    let slot = |value: &str| text(value, "");
    let extra = format!(
        r#","className":"bg-[#eee]","header":{},"footer":{PAGE_X_OF_Y},"first":{{"header":{}}},"last":{{"header":{}}},"even":{{"header":{}}}"#,
        slot("H"),
        slot("First"),
        slot("Last"),
        slot("Even"),
    );
    let mut laid = lay_out(&document(&[template(
        &extra,
        &[
            text("A", ""),
            text("B", "break-before-right"),
            text("C", "break-before-right"),
        ],
    )]));
    let display = laid.display();
    assert_eq!(
        texts_of(&display),
        [
            "First|1 of 5|A",
            "Even|2 of 5",
            "H|3 of 5|B",
            "Even|4 of 5",
            "Last|5 of 5|C"
        ]
    );
    for page in &display.pages {
        let rects = page
            .items
            .iter()
            .filter(|item| matches!(item, DisplayItem::Rect(_)));
        assert_eq!(rects.count(), 1, "the page's background");
    }
}

#[test]
fn running_headers_keep_their_value_on_blank_pages() {
    let header = r#","header":{"t":"text","text":[{"t":"marker","name":"chapter"}]}"#;
    let chapter = |title: &str| {
        format!(
            r#"{{"t":"view","className":"break-before-right","markers":[{{"name":"chapter","value":"{title}"}}],"children":[{}]}}"#,
            text(title, "")
        )
    };
    let pages = texts(&document(&[template(
        header,
        &[chapter("One"), chapter("Two")],
    )]));
    assert_eq!(pages, ["One|One", "One", "Two|Two"]);
}

#[test]
fn page_templates_can_start_on_a_side() {
    let footer = format!(r#","footer":{PAGE_X_OF_Y}"#);
    let numbered = r#","className":"break-before-right","numbering":{"start":1}"#;
    let pages = texts(&document(&[
        template(&footer, &[text("A", "")]),
        template(&format!("{footer}{numbered}"), &[text("B", "")]),
    ]));
    // The blank page belongs to the first template, so the second starts
    // its own count with its content.
    assert_eq!(pages, ["1 of 3|A", "2 of 3", "1 of 3|B"]);

    let pages = texts(&document(&[
        template("", &[text("A", "break-after-right")]),
        template("", &[text("B", "")]),
        template("", &[text("C", "break-before-right")]),
    ]));
    assert_eq!(pages, ["A", "", "B", "", "C"]);
}

#[test]
fn a_last_page_variant_goes_to_the_page_with_the_last_content() {
    let extra = format!(r#","last":{{"footer":{}}}"#, text("End", ""));
    let pages = texts(&document(&[
        template(&extra, &[text("A", "")]),
        template("", &[text("B", "break-before-right")]),
    ]));
    assert_eq!(pages, ["End|A", "", "B"]);
}

#[test]
fn table_rows_and_split_paragraphs_start_on_a_side() {
    let row = |value: &str, attributes: &str| {
        format!(
            r#"{{"t":"row"{attributes},"children":[{{"t":"cell","children":[{}]}}]}}"#,
            text(value, "")
        )
    };
    let table = format!(
        r#"{{"t":"table","children":[{},{},{}]}}"#,
        row("Head", r#","header":true"#),
        row("1", ""),
        row("2", r#","className":"break-before-right""#),
    );
    assert_eq!(pages_of(&[table]), ["Head|1", "", "Head|2"]);

    // Five lines of 18 pt fill a page.
    let long = text(&["x"; 7].join("\\n"), "");
    let pages = pages_of(&[long, text("B", "break-before-left")]);
    assert_eq!(pages, ["x|x|x|x|x", "x|x", "", "B"]);
}

#[test]
fn the_cells_of_a_split_row_agree_on_one_break() {
    let cell = |name: &str, class: &str| {
        format!(
            r#"{{"t":"cell","children":[{},{}]}}"#,
            text(&format!("{name}1"), ""),
            text(&format!("{name}2"), class)
        )
    };
    // The plain break of the other cell comes later or earlier.
    for (a, b) in [
        ("break-before-right", "break-before-page"),
        ("break-before-page", "break-before-right"),
        ("break-before-left", "break-before-right"),
    ] {
        let table = format!(
            r#"{{"t":"table","splitRows":true,"children":[{{"t":"row","children":[{},{}]}}]}}"#,
            cell("A", a),
            cell("B", b)
        );
        let spacer = r#"{"t":"view","className":"h-[70pt]"}"#.to_owned();
        assert_eq!(
            pages_of(&[spacer, table]),
            ["A1|B1", "", "A2|B2"],
            "{a} {b}"
        );
    }
}

#[test]
fn mirrored_margins_apply_to_blank_pages() {
    let extra = format!(
        r#","mirrorMargins":true,"className":"pl-[40pt] pr-[10pt]","header":{}"#,
        text("H", "")
    );
    let laid = lay_out(&document(&[template(
        &extra,
        &[text("A", ""), text("B", "break-before-right")],
    )]));
    let shifts: Vec<f32> = laid
        .pagination
        .pages
        .iter()
        .map(|page| page.shift)
        .collect();
    assert_eq!(shifts.len(), 3);
    assert_close(shifts[0], 0.0);
    assert_close(shifts[1], -30.0);
    assert_close(shifts[2], 0.0);
}

#[test]
fn blank_pages_count_towards_the_page_limit() {
    let json = document(&[template(
        "",
        &[text("A", ""), text("B", "break-before-right")],
    )]);
    let limits = |max_pages| Limits {
        max_pages,
        ..Limits::default()
    };
    assert_eq!(
        try_lay_out(&json, &limits(2))
            .err()
            .map(|error| error.code()),
        Some(ErrorCode::LimitExceeded)
    );
    assert!(try_lay_out(&json, &limits(3)).is_ok());
}

/// Only the blank page shows the header and footer that leave no room for
/// content, and it has none.
#[test]
fn a_blank_page_needs_no_room_for_content() {
    let tall = |value: &str| view("h-[60pt]", &[text(value, "")]);
    let first = template(
        &format!(
            r#","header":{},"footer":{},"first":{{"header":null,"footer":null}}"#,
            tall("Head"),
            tall("Foot")
        ),
        &[text("A", "break-after-right")],
    );
    let second = template("", &[text("B", "")]);
    assert_eq!(
        texts(&document(&[first.clone(), second])),
        ["A", "Head|Foot", "B"]
    );
    // A page with content still needs the room.
    let more = first.replace("break-after-right", "break-after-page");
    let more = more.replace(r#""children":[{"t":"text","text":"A""#, r#""children":[{"t":"text","text":"0","className":"break-after-page"},{"t":"text","text":"A""#);
    let error = try_lay_out(&document(&[more]), &Limits::default()).err();
    assert_eq!(
        error.map(|error| error.code()),
        Some(ErrorCode::InvalidDocument)
    );
}
