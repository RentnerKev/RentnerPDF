//! Opacity: a box is painted as one group with everything in it, on every
//! page it is on. Pages are 200 pt wide.

use super::paint::prepared;
use super::{lay_out, view};
use crate::display::{ArtifactKind, DisplayItem, DisplayList, DisplayPage, Mark};

fn text(text: &str, class: &str) -> String {
    format!(r#"{{"t":"text","text":"{text}","className":"{class}"}}"#)
}

/// A tagged document with one page template 200 pt wide and `height` tall
/// that has more `properties`.
fn document(properties: &str, height: f32, children: &[String]) -> String {
    format!(
        r#"{{"v":1,"tagged":true,"meta":{{"lang":"en"}},"pages":[{{"size":{{"width":200,"height":{height}}},{properties}"children":[{}]}}]}}"#,
        children.join(",")
    )
}

fn paint_with(properties: &str, height: f32, children: &[String]) -> DisplayList {
    lay_out(&document(properties, height, children)).display()
}

fn paint(height: f32, children: &[String]) -> DisplayList {
    paint_with("", height, children)
}

/// What a page draws, one word per item: `(0.5` and `)` around a group,
/// `[` and `]` around a clip, `#` and the red channel for a shape, or the
/// text of a glyph run.
fn drawn(page: &DisplayPage) -> String {
    let red = |value: f32| format!("#{:02x}", (value * 255.0).round() as u8);
    let words: Vec<String> = page
        .items
        .iter()
        .map(|item| match item {
            DisplayItem::PushOpacity(opacity) => format!("({opacity}"),
            DisplayItem::PopOpacity => ")".to_owned(),
            DisplayItem::PushClip(_) => "[".to_owned(),
            DisplayItem::PopClip => "]".to_owned(),
            DisplayItem::Rect(rect) => red(rect.fill.r),
            DisplayItem::Path(path) => red(path.fill.r),
            DisplayItem::Glyphs(run) => page.glyphs.get(run).text.trim().to_owned(),
            _ => panic!("unexpected item"),
        })
        .collect();
    words.join(" ")
}

#[track_caller]
fn assert_drawn(children: &[String], expected: &str) {
    let list = paint(200.0, children);
    assert_eq!(list.pages.len(), 1);
    assert_eq!(drawn(&list.pages[0]), expected);
}

#[test]
fn a_group_holds_the_box_with_its_content_and_outline() {
    assert_drawn(
        &[
            view(
                "opacity-50 bg-[#100000] outline outline-[#200000]",
                &[
                    text("In", ""),
                    view("opacity-25 bg-[#300000]", &[text("Deep", "")]),
                    text("Last", "opacity-[0.35] underline decoration-[#400000]"),
                ],
            ),
            text("Out", ""),
        ],
        "(0.5 #10 In (0.25 #30 Deep ) (0.35 Last #40 ) #20 #20 #20 #20 ) Out",
    );
}

#[test]
fn an_opaque_box_and_an_empty_one_have_no_group() {
    assert_drawn(
        &[
            view("opacity-100 bg-[#100000]", &[text("A", "")]),
            view("opacity-50 h-4", &[view("opacity-25", &[])]),
            text("B", ""),
        ],
        "#10 A B",
    );
}

#[test]
fn an_invisible_box_keeps_its_items() {
    assert_drawn(&[text("Hidden", "opacity-0")], "(0 Hidden )");
}

#[test]
fn the_clip_of_a_box_is_inside_its_group() {
    let child = text("In", "");
    let class = "opacity-50 overflow-hidden bg-[#100000] outline outline-[#200000]";
    assert_drawn(
        &[view(class, std::slice::from_ref(&child))],
        "(0.5 #10 [ In ] #20 #20 #20 #20 )",
    );
    // Whole boxes, as in a flex row, are painted by another path.
    assert_drawn(
        &[view("flex", &[view(class, &[child])])],
        "(0.5 #10 [ In ] #20 #20 #20 #20 )",
    );
}

#[test]
fn a_box_has_a_group_on_every_page() {
    let line = |name: &str| text(name, "h-[60pt]");
    let list = paint(
        100.0,
        &[
            view("opacity-50 bg-[#100000]", &[line("A"), line("B")]),
            line("C"),
        ],
    );
    let pages: Vec<String> = list.pages.iter().map(drawn).collect();
    assert_eq!(pages, ["(0.5 #10 A )", "(0.5 #10 B )", "C"]);

    // The lines of one paragraph.
    let list = paint(
        40.0,
        &[text(
            "One\\nTwo\\nThree\\nFour",
            "opacity-50 text-[10pt] leading-[20pt] whitespace-pre-line",
        )],
    );
    let pages: Vec<String> = list.pages.iter().map(drawn).collect();
    assert_eq!(pages, ["(0.5 One Two )", "(0.5 Three Four )"]);
}

#[test]
fn a_positioned_box_takes_the_opacity_around_it_to_its_containing_block() {
    let positioned = || text("Over", "absolute top-0 opacity-50");
    // Its containing block is the group.
    assert_drawn(
        &[view("relative opacity-50", &[text("In", ""), positioned()])],
        "(0.5 In (0.5 Over ) )",
    );
    // The group is between the box and its containing block.
    let between = |outer: &str| {
        view(
            outer,
            &[
                view("opacity-50", &[text("In", ""), positioned()]),
                text("Next", ""),
            ],
        )
    };
    let expected = "(0.5 In ) Next (0.25 Over )";
    assert_drawn(&[between("relative")], expected);
    assert_drawn(&[view("flex", &[between("relative")])], expected);
    // The page is the containing block.
    assert_drawn(&[between("")], expected);
    assert_drawn(
        &[between("relative opacity-20")],
        &format!("(0.2 {expected} )"),
    );
}

/// A table whose second row has `class`; the first cell of the first row
/// spans `row_span` rows.
fn table(class: &str, row_span: u32) -> String {
    let second = if row_span == 1 {
        r#"{"t":"cell","children":[{"t":"text","text":"C"}]},"#
    } else {
        ""
    };
    format!(
        r##"{{"t":"table","children":[
            {{"t":"row","className":"bg-[#100000]","children":[
                {{"t":"cell","rowSpan":{row_span},"className":"bg-[#110000]","children":[{{"t":"text","text":"A"}}]}},
                {{"t":"cell","children":[{{"t":"text","text":"B"}}]}}]}},
            {{"t":"row","className":"bg-[#200000] {class}","children":[{second}
                {{"t":"cell","className":"bg-[#210000]","children":[{{"t":"text","text":"D"}}]}}]}},
            {{"t":"row","className":"bg-[#300000]","children":[
                {{"t":"cell","children":[{{"t":"text","text":"E"}}]}},
                {{"t":"cell","className":"opacity-25","children":[{{"t":"text","text":"F"}}]}}]}}]}}"##
    )
}

#[test]
fn a_table_row_is_a_group_with_its_cells() {
    // Rows that go together, and a table painted whole.
    let spanning = "#10 #30 #11 A B (0.5 #20 #21 D ) E (0.25 F )";
    for wrap in [false, true] {
        let place = |table: String| {
            if wrap { view("flex", &[table]) } else { table }
        };
        let list = paint(200.0, &[place(table("opacity-50", 2))]);
        let expected = if wrap {
            spanning
        } else {
            // The third row is a block of its own.
            "#10 #11 A B (0.5 #20 #21 D ) #30 E (0.25 F )"
        };
        assert_eq!(drawn(&list.pages[0]), expected);
        let list = paint(200.0, &[place(table("", 2))]);
        assert!(!drawn(&list.pages[0]).contains("0.5"));
        let list = paint(200.0, &[place(table("opacity-50", 1))]);
        assert!(drawn(&list.pages[0]).contains("(0.5 #20 C #21 D )"));
    }
}

#[test]
fn a_repeated_header_row_has_its_opacity_on_every_page() {
    let rows: Vec<String> = ["A", "B"]
        .iter()
        .map(|name| {
            format!(
                r#"{{"t":"row","children":[{{"t":"cell","children":[{}]}}]}}"#,
                text(name, "h-[60pt]")
            )
        })
        .collect();
    let table = format!(
        r#"{{"t":"table","children":[{{"t":"row","header":true,"className":"opacity-50","children":[{{"t":"cell","children":[{}]}}]}},{}]}}"#,
        text("Head", "h-[20pt]"),
        rows.join(",")
    );
    let list = paint(100.0, &[table]);
    let pages: Vec<String> = list.pages.iter().map(drawn).collect();
    assert_eq!(pages, ["(0.5 Head ) A", "(0.5 Head ) B"]);
}

#[test]
fn a_page_groups_its_background_header_and_content() {
    let list = paint_with(
        &format!(
            r##""className":"opacity-50 bg-[#100000]","header":{},"##,
            text("Head", "")
        ),
        200.0,
        &[text("Body", "")],
    );
    assert_eq!(drawn(&list.pages[0]), "(0.5 #10 Head Body )");
}

#[test]
fn a_header_has_its_own_opacity() {
    for (class, expected) in [("opacity-50", "(0.5 Head ) Body"), ("", "Head Body")] {
        let header = format!(r#""header":{},"#, text("Head", class));
        let list = paint_with(&header, 200.0, &[text("Body", "")]);
        assert_eq!(drawn(&list.pages[0]), expected);
    }
}

/// A paragraph with `parts`, as JSON.
fn paragraph(class: &str, parts: &str) -> String {
    format!(r#"{{"t":"text","className":"{class}","text":[{parts}]}}"#)
}

fn span(class: &str, content: &str) -> String {
    format!(r#"{{"t":"span","className":"{class}","text":{content}}}"#)
}

#[test]
fn an_inline_span_is_a_group_with_its_background_and_lines() {
    let parts = format!(
        r#""a ",{}," c""#,
        span(
            "opacity-50 bg-[#200000] line-through decoration-[#300000]",
            r#""b""#
        )
    );
    assert_drawn(
        &[paragraph("underline decoration-[#100000]", &parts)],
        // The paragraph's line continues under the span, inside its group.
        "a (0.5 #20 b #10 #30 ) c #10 #10",
    );
}

#[test]
fn nested_spans_nest_their_groups() {
    let inner = span("opacity-25 bg-[#300000]", r#""in""#);
    let outer = span(
        "opacity-50 bg-[#200000]",
        &format!(r#"["x ",{inner}," y"]"#),
    );
    let around = span("bg-[#100000]", &format!(r#"["o ",{outer}]"#));
    assert_drawn(
        &[paragraph("", &format!(r#"{around}," end""#))],
        // Each span's background is behind its own pieces: those of `around`
        // are not in a group.
        "#10 #10 #10 #10 o (0.5 #20 #20 #20 x (0.25 #30 in ) y ) end",
    );
}

#[test]
fn a_span_has_a_group_on_every_line() {
    let parts = format!(r#""a ",{}"#, span("opacity-50", r#""b\nc""#));
    assert_drawn(
        &[paragraph("whitespace-pre-line", &parts)],
        "a (0.5 b ) (0.5 c )",
    );
}

#[test]
fn groups_keep_the_marks_of_their_items() {
    let list = prepared(&document(
        "",
        200.0,
        &[
            view("opacity-50", &[view("opacity-25", &[])]),
            view("opacity-50 bg-[#100000]", &[text("In", "")]),
            text("Out", ""),
        ],
    ));
    let page = &list.pages[0];
    let mark_of = |index: usize| {
        page.marks
            .iter()
            .rev()
            .find(|span| span.start <= index)
            .map(|span| span.mark)
    };
    let mut content = Vec::new();
    for (index, item) in page.items.iter().enumerate() {
        match item {
            DisplayItem::Glyphs(_) => content.push(mark_of(index)),
            DisplayItem::Rect(_) => {
                assert_eq!(mark_of(index), Some(Mark::Artifact(ArtifactKind::Layout)))
            }
            _ => {}
        }
    }
    assert!(matches!(
        content.as_slice(),
        [Some(Mark::Content(a)), Some(Mark::Content(b))] if a != b
    ));
    assert!(
        page.marks
            .windows(2)
            .all(|pair| pair[0].start < pair[1].start)
    );
}
