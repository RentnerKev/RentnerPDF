//! Padding, borders, margins, rounded corners and shadows of spans: what is
//! at the sides moves the text, what is above and below does not, and a box
//! on several lines is open where the lines end. Pages are 200 pt wide.

use super::lay_out;
use crate::display::{DisplayItem, DisplayList, DisplayPage, Segment, VectorPath};
use crate::geometry::Shape;

/// A label in red with its text in 10 pt.
const LABEL: &str = "bg-[#ff0000]";

fn paint_with(page: &str, children: &str) -> DisplayList {
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":200}}{page},"children":[{children}]}}]}}"#
    ))
    .display()
}

fn paint(children: &str) -> DisplayPage {
    let mut list = paint_with("", children);
    assert_eq!(list.pages.len(), 1);
    list.pages.remove(0)
}

fn text(class: &str, parts: &str) -> String {
    format!(r#"{{"t":"text","className":"text-[10pt] {class}","text":[{parts}]}}"#)
}

fn span(class: &str, text: &str) -> String {
    format!(r#"{{"t":"span","className":"{class}","text":"{text}"}}"#)
}

/// `One` and `two` around a label with these classes.
fn labelled(class: &str) -> DisplayPage {
    paint(&text(
        "",
        &format!(r#""One ",{}," two""#, span(class, "Label")),
    ))
}

/// The places of texts, without white space around them.
fn words(page: &DisplayPage) -> Vec<(String, f32, f32)> {
    page.glyph_runs()
        .filter(|run| !run.text.trim().is_empty())
        .map(|run| {
            // The first letter is moved by the space before it.
            let first = run.glyphs.first().map_or(0.0, |glyph| glyph.x_offset);
            (
                run.text.trim().to_owned(),
                run.x + first * run.size,
                run.baseline,
            )
        })
        .collect()
}

fn width(run: &str, class: &str) -> f32 {
    let page = paint(&text("", &span(class, run)));
    let runs: Vec<_> = page.glyph_runs().collect();
    runs.iter()
        .map(|run| {
            run.glyphs
                .iter()
                .map(|glyph| glyph.advance * run.size)
                .sum::<f32>()
        })
        .sum()
}

fn edges(path: &VectorPath) -> [f32; 4] {
    let area = crate::output::vector_path(path)
        .expect("a path")
        .bounding_box();
    [area.x0, area.y0, area.x1, area.y1].map(|value| value as f32)
}

/// The edges (left, top, right, bottom) of the red shapes, with the corners
/// that are round: those of top left, top right, bottom right, bottom left.
fn boxes(page: &DisplayPage) -> Vec<([f32; 4], String)> {
    page.items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Rect(rect) if (rect.fill.r, rect.fill.g) == (1.0, 0.0) => {
                let edges = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
                Some((edges, String::new()))
            }
            DisplayItem::Path(path) if (path.fill.r, path.fill.g) == (1.0, 0.0) => {
                let edges = edges(&path.path);
                Some((edges, round_corners(&path.path, edges)))
            }
            _ => None,
        })
        .collect()
}

/// Which corners of a shape are cut off, for example `tl br`.
fn round_corners(path: &VectorPath, [left, top, right, bottom]: [f32; 4]) -> String {
    let mut points = Vec::new();
    for segment in path.segments.iter() {
        match *segment {
            Segment::MoveTo(x, y) | Segment::LineTo(x, y) => points.push((x, y)),
            Segment::CubicTo(_, _, _, _, x, y) => points.push((x, y)),
            Segment::QuadTo(..) | Segment::Close => {}
        }
    }

    let is_round = |x: f32, y: f32| {
        !points
            .iter()
            .any(|point| (point.0 - x).abs() < 0.01 && (point.1 - y).abs() < 0.01)
    };
    let corners = [
        ("tl", left, top),
        ("tr", right, top),
        ("br", right, bottom),
        ("bl", left, bottom),
    ];
    let mut names = Vec::new();
    for (name, x, y) in corners {
        if is_round(x, y) {
            names.push(name);
        }
    }
    names.join(" ")
}

#[track_caller]
fn assert_near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.02,
        "{actual} is not {expected}"
    );
}

#[track_caller]
fn assert_moved(page: &DisplayPage, by: [f32; 3]) {
    let plain = words(&labelled(LABEL));
    let moved = words(page);
    assert_eq!(moved.len(), 3);
    for ((plain, moved), by) in plain.iter().zip(&moved).zip(by) {
        assert_eq!(plain.0, moved.0);
        assert_near(moved.1 - plain.1, by);
        assert_near(moved.2, plain.2);
    }
}

#[test]
fn space_at_the_sides_moves_the_text() {
    for (class, by) in [
        ("px-[4pt]", [0.0, 4.0, 8.0]),
        ("pl-[4pt]", [0.0, 4.0, 4.0]),
        ("pr-[4pt]", [0.0, 0.0, 4.0]),
        ("mx-[3pt]", [0.0, 3.0, 6.0]),
        ("ml-[-2pt]", [0.0, -2.0, -2.0]),
        ("border-[1pt]", [0.0, 1.0, 2.0]),
        ("border-l-[2pt] pl-[3pt] ml-[4pt]", [0.0, 9.0, 9.0]),
        ("px-[1em] text-[10pt]", [0.0, 10.0, 20.0]),
    ] {
        assert_moved(&labelled(&format!("{LABEL} {class}")), by);
    }
}

#[test]
fn space_above_and_below_moves_nothing() {
    for class in ["py-[4pt]", "border-y-[3pt]", "my-[9pt]", "rounded-[3pt]"] {
        assert_moved(&labelled(&format!("{LABEL} {class}")), [0.0; 3]);
    }
}

#[test]
fn a_box_is_around_its_text() {
    let page = labelled(&format!("{LABEL} px-[4pt] py-[2pt] mx-[3pt] rounded-[3pt]"));
    let (_, x, baseline) = words(&page)[1].clone();
    let [(found, corners)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[0], x - 4.0);
    assert_near(found[2], x + width("Label", "") + 4.0);
    // Noto Sans has an ascent of 1.069 and a descent of 0.293 em.
    assert_near(found[1], baseline - 10.69 - 2.0);
    assert_near(found[3], baseline + 2.93 + 2.0);
    assert_eq!(corners, "tl tr br bl");
}

#[test]
fn a_box_on_two_lines_is_open_where_the_lines_end() {
    let label = span(
        &format!("{LABEL} px-[4pt] rounded-[3pt]"),
        "Partly delivered",
    );
    let page = paint(&text("w-[80pt]", &format!(r#""Status ",{label}"#)));
    let words = words(&page);
    assert_eq!(words.len(), 3, "{words:?}");
    let found = boxes(&page);
    let [(first, first_corners), (second, second_corners)] = &found[..] else {
        panic!("two parts: {found:?}")
    };
    assert_near(first[0], words[1].1 - 4.0);
    // The space where the line ends is outside, as in browsers.
    assert_near(first[2], words[1].1 + width("Partly", ""));
    assert_near(second[0], 0.0);
    assert_near(words[2].1, 0.0);
    assert_near(second[2], width("delivered", "") + 4.0);
    assert_eq!((&**first_corners, &**second_corners), ("tl bl", "tr br"));
}

#[test]
fn a_border_on_two_lines_has_no_side_where_the_lines_end() {
    let label = span("border-[2pt] border-[#ff0000]", "Partly delivered");
    let page = paint(&text("w-[60pt]", &label));
    let sides: Vec<_> = boxes(&page).into_iter().map(|(edges, _)| edges).collect();
    let words = words(&page);
    // Upright sides are as wide as the border.
    let upright: Vec<_> = sides
        .iter()
        .filter(|edges| (edges[2] - edges[0] - 2.0).abs() < 0.01)
        .collect();
    assert_eq!(upright.len(), 2, "{sides:?}");
    assert_near(upright[0][0], 0.0);
    assert_near(upright[1][0], width("delivered", ""));
    assert_near(words[1].1, 0.0);
}

#[test]
fn boxes_inside_of_each_other_add_up() {
    let inner = r#"{"t":"span","className":"px-[2pt] bg-[#ff0000]","text":"in"}"#;
    let outer = format!(
        r#"{{"t":"span","className":"px-[5pt] mx-[1pt] bg-[#ff0000]","text":[{inner}," side"]}}"#
    );
    let page = paint(&text("", &format!(r#""One",{outer},"two""#)));
    let words = words(&page);
    let start = width("One", "");
    assert_near(words[1].1, start + 1.0 + 5.0 + 2.0);
    let found = boxes(&page);
    // The outer box first, which is below.
    let [(outer, _), (inner, _)] = &found[..] else {
        panic!("two boxes: {found:?}")
    };
    assert_near(outer[0], start + 1.0);
    assert_near(inner[0], start + 6.0);
    assert_near(inner[2], start + 6.0 + 4.0 + width("in", ""));
    assert_near(
        outer[2],
        inner[2] + width("in side", "") - width("in", "") + 5.0,
    );
    assert_near(words[3].1, outer[2] + 1.0);
}

#[test]
fn a_box_in_text_from_right_to_left_has_its_sides_there() {
    let hebrew = "\u{5d0}\u{5d1}\u{5d2}";
    let label = span(&format!("{LABEL} pl-[6pt] pr-[2pt]"), hebrew);
    let page = paint(&format!(
        r#"{{"t":"text","dir":"rtl","className":"text-[10pt]","text":["{hebrew} ",{label}]}}"#
    ));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    let plain = paint(&format!(
        r#"{{"t":"text","dir":"rtl","className":"text-[10pt]","text":["{hebrew} ",{}]}}"#,
        span(LABEL, hebrew)
    ));
    let [(before, _)] = &boxes(&plain)[..] else {
        panic!("one box")
    };
    // It grows to the left, and its text moves by the space at the right.
    assert_near(found[2], before[2]);
    assert_near(found[0], before[0] - 8.0);
    let left = |page: &DisplayPage| {
        words(page)
            .iter()
            .map(|word| word.1)
            .fold(f32::INFINITY, f32::min)
    };
    assert_near(left(&page), left(&plain) - 2.0);
}

#[test]
fn a_box_around_text_of_both_directions_has_its_sides_where_they_are() {
    // The number is at the right, then a space, and the words at the left.
    let label = span(&format!("{LABEL} pl-[6pt] pr-[2pt]"), "1.200,00 due now");
    let page = paint(&format!(
        r#"{{"t":"text","dir":"rtl","className":"text-[10pt]","text":[{label}]}}"#
    ));
    let words = words(&page);
    let place = |text: &str| words.iter().find(|word| word.0 == text).expect("a word").1;
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[2], 200.0);
    assert_near(place("1.200,00"), 200.0 - 2.0 - width("1.200,00", ""));
    assert_near(place("due now"), found[0] + 6.0);
}

#[test]
fn justified_lines_keep_the_space_of_boxes() {
    let label = span(&format!("{LABEL} px-[5pt]"), "in the");
    let parts = format!(r#""Words ",{label}," middle of a text that has several lines""#);
    let page = paint(&text("w-[120pt] text-justify", &parts));
    let words = words(&page);
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box: {words:?}")
    };
    assert_near(found[0], words[1].1 - 5.0);
    let first_line: Vec<_> = page
        .glyph_runs()
        .filter(|run| (run.baseline - words[0].2).abs() < 0.01)
        .collect();
    let last = first_line.last().expect("a run");
    let trimmed = last.glyphs.iter().map(|glyph| glyph.advance * last.size);
    assert!(last.x + trimmed.sum::<f32>() >= 119.9);
}

#[test]
fn a_box_has_room_in_what_shrinks_to_its_text() {
    // Also where the label is the only word, which has no other place.
    let label = span(&format!("{LABEL} px-[10pt]"), "Label");
    let page = paint(&format!(
        r#"{{"t":"view","className":"flex flex-row","children":[{},{}]}}"#,
        text("", &label),
        text("", r#""next""#)
    ));
    let words = words(&page);
    assert_eq!(words.len(), 2);
    assert_near(words[0].1, 10.0);
    assert_near(words[1].1, 20.0 + width("Label", ""));
    let narrow = paint(&text("w-min", &format!(r#""a ",{label}"#)));
    assert_eq!(boxes(&narrow).len(), 1);
}

#[test]
fn underlines_leave_out_the_space_of_boxes() {
    let label = span("px-[6pt]", "Label");
    let page = paint(&text("underline", &label));
    let line = page.items.iter().find_map(|item| match item {
        DisplayItem::Rect(rect) => Some(rect),
        _ => None,
    });
    let line = line.expect("a line");
    assert_near(line.x, 6.0);
    assert_near(line.width, width("Label", ""));
}

#[test]
fn a_link_is_as_large_as_its_box() {
    let link = r##"{"t":"span","href":"https://example.com","className":"px-[6pt] mx-[3pt] py-[4pt] bg-[#ff0000]","text":"Label"}"##;
    let page = paint(&text("mt-[20pt]", &format!(r#""One ",{link}"#)));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    let [link] = &page.links[..] else {
        panic!("one link")
    };
    assert_near(link.x, found[0]);
    assert_near(link.width, found[2] - found[0]);
    assert_near(link.y, found[1]);
    assert_near(link.height, found[3] - found[1]);
}

#[test]
fn a_link_is_as_large_as_the_boxes_in_it() {
    let label = span(&format!("{LABEL} px-[6pt] py-[8pt]"), "Label");
    let link =
        format!(r#"{{"t":"span","href":"https://example.com","text":["All ",{label}," of it"]}}"#);
    let page = paint(&text("mt-[20pt]", &format!(r#""One ",{link}"#)));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    let [link] = &page.links[..] else {
        panic!("one link")
    };
    assert_near(link.x, width("One ", "whitespace-pre"));
    assert!(link.x + link.width > found[2] + 10.0);
    assert_near(link.y, found[1]);
    assert_near(link.height, found[3] - found[1]);
    // A box around a link is not a part of it.
    let link = r#"{"t":"span","href":"https://example.com","text":"Label"}"#;
    let page = paint(&text(
        "mt-[20pt]",
        &format!(r#"{{"t":"span","className":"{LABEL} py-[8pt]","text":[{link}]}}"#),
    ));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert!(page.links[0].height + 10.0 < found[3] - found[1]);
}

#[test]
fn a_box_cut_off_by_an_ellipsis_is_open_there() {
    let label = span(
        &format!("{LABEL} px-[5pt] rounded-[3pt]"),
        "A label that is too long",
    );
    let page = paint(&text("truncate w-[60pt]", &label));
    let [(found, corners)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[0], 0.0);
    assert!(found[2] > 45.0 && found[2] <= 60.01, "{found:?}");
    assert_eq!(corners, "tl bl");
}

#[test]
fn white_space_at_the_ends_is_outside_of_a_box() {
    let label = span(&format!("{LABEL} px-[4pt]"), " Label ");
    let page = paint(&text("", &format!(r#""One",{label},"two""#)));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[2] - found[0], width("Label", "") + 8.0);
    let space = width("One two", "") - width("One", "") - width("two", "");
    assert_near(found[0], width("One", "") + space);
    // Only white space: it has a box of its own.
    let page = paint(&text(
        "whitespace-pre",
        &format!(r#""a",{},"b""#, span(&format!("{LABEL} px-[4pt]"), "  ")),
    ));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[2] - found[0], 8.0 + 2.0 * space);
}

#[test]
fn hidden_and_empty_boxes_paint_nothing() {
    let hidden = labelled(&format!("{LABEL} px-[4pt] invisible"));
    assert!(boxes(&hidden).is_empty());
    let empty = labelled("px-[4pt]");
    assert!(boxes(&empty).is_empty());
    let page = paint(&text(
        "",
        &format!(r#""One",{}"#, span(&format!("{LABEL} px-[4pt]"), "")),
    ));
    assert!(boxes(&page).is_empty());
}

#[test]
fn shadows_are_below_and_borders_above_the_background() {
    let page = labelled(&format!(
        "{LABEL} px-[4pt] rounded-[2pt] shadow-md border-[1pt] border-[#0000ff]"
    ));
    let kinds: Vec<&str> = page
        .items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Shadow(_) => Some("shadow"),
            DisplayItem::Path(path) if path.fill.r > 0.9 => Some("background"),
            DisplayItem::Path(path) if path.fill.b > 0.9 => Some("border"),
            DisplayItem::Glyphs(_) => Some("text"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds[..3], ["shadow", "shadow", "background"], "{kinds:?}");
    assert_eq!(kinds[3], "border");
    assert!(kinds[4..].iter().all(|kind| *kind == "text"));
}

#[test]
fn a_box_on_two_pages_goes_on() {
    let label = span(&format!("{LABEL} px-[4pt]"), &"word ".repeat(200));
    let list = paint_with("", &text("", &label));
    assert!(list.pages.len() > 1);
    let last = list.pages.len() - 1;
    let first = &boxes(&list.pages[0])[0].0;
    assert_near(first[0], 0.0);
    assert_near(words(&list.pages[0])[0].1, 4.0);
    let next = &boxes(&list.pages[1])[0].0;
    assert_near(next[0], words(&list.pages[1])[0].1);
    assert!(!boxes(&list.pages[last]).is_empty());
}

#[test]
fn an_automatic_hyphen_does_not_leave_the_box() {
    let first_line = |class: &str| -> Vec<String> {
        let label = span(&format!("{LABEL} {class}"), "Donau");
        let page = paint(&format!(
            r#"{{"t":"text","lang":"de","className":"text-[10pt] hyphens-auto w-[45pt]","text":[{label},"dampfschifffahrt"]}}"#
        ));
        let words = words(&page);
        let first = words.iter().filter(|word| word.2 == words[0].2);
        first.map(|word| word.0.clone()).collect()
    };
    assert_eq!(first_line(""), ["Donau\u{ad}"]);
    assert_eq!(first_line("rounded"), ["Donau\u{ad}"]);
    // The line ends at another place.
    assert_eq!(first_line("px-[4pt]"), ["Do\u{ad}"]);
}

#[test]
fn a_soft_hyphen_at_the_end_is_in_the_box() {
    let label = span(&format!("{LABEL} px-[4pt]"), r"Donau\u00ad");
    let page = paint(&text("w-[50pt]", &format!(r#"{label},"dampf""#)));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[2], width("Donau-", "") + 8.0);
}

#[test]
fn a_negative_margin_wider_than_the_text_keeps_the_link() {
    let link = r##"{"t":"span","href":"https://example.com","className":"-ml-[20pt]","text":"1"}"##;
    let page = paint(&text("", &format!(r#""Many words",{link}"#)));
    let [link] = &page.links[..] else {
        panic!("one link")
    };
    assert_near(link.x, width("Many words", "") - 20.0);
    assert_near(link.width, width("1", ""));
}

#[test]
fn a_negative_margin_does_not_wrap_what_shrinks_to_its_text() {
    let label = span("-ml-[40pt]", "x");
    let row = |parts: &str| {
        format!(
            r#"{{"t":"view","className":"flex flex-row","children":[{}]}}"#,
            text("", parts)
        )
    };
    let page = paint(&row(&format!(r#""Grand total sum ",{label}"#)));
    let words = words(&page);
    assert_eq!(words.len(), 2, "{words:?}");
    assert_eq!(words[0].2, words[1].2);
}

#[test]
fn a_box_over_the_text_before_it_is_one_piece() {
    let label = format!(
        r#"{{"t":"span","className":"{LABEL} -ml-[25pt] border","text":[{},"yz"]}}"#,
        span("font-bold", "x")
    );
    let page = paint(&text("", &format!(r#""One A",{label}"#)));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[0], width("One A", "") - 25.0);
}

#[test]
fn a_link_with_white_space_around_it_has_one_area() {
    let link = |text: &str| {
        format!(
            r#"{{"t":"span","href":"https://example.com","className":"{LABEL} mx-[6pt]","text":"{text}"}}"#
        )
    };
    let page = paint(&text("", &format!(r#""One",{},"two""#, link(" Label "))));
    let [area] = &page.links[..] else {
        panic!("one link")
    };
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(area.x, found[0]);
    assert_near(area.width, found[2] - found[0]);
    // Every line has its part of the link.
    let page = paint(&text("w-[40pt]", &link(" Label label ")));
    assert_eq!(page.links.len(), 2);
}

#[test]
fn a_label_against_the_direction_of_its_paragraph_is_closed_where_it_is_read() {
    let label = span(&format!("{LABEL} pl-[6pt] pr-[2pt]"), "Label label");
    let direction = |width: &str| {
        let page = paint(&format!(
            r#"{{"t":"text","dir":"rtl","className":"text-[10pt] {width}","text":[{label}]}}"#
        ));
        boxes(&page)
    };
    // On one line, the left is at the left.
    let [(found, _)] = &direction("")[..] else {
        panic!("one box")
    };
    assert_near(found[2] - found[0], width("Label label", "") + 8.0);
    // On two lines, the first one has the start of the text.
    let [(first, _), (second, _)] = &direction("w-[40pt]")[..] else {
        panic!("two boxes")
    };
    assert_near(first[2] - first[0], width("Label", "") + 6.0);
    assert_near(second[2] - second[0], width("label", "") + 2.0);
}

#[test]
fn a_box_in_a_group_or_a_column_is_at_its_place() {
    let label = span(&format!("{LABEL} px-[4pt] opacity-50"), "Label");
    let page = paint(&text("", &format!(r#""One ",{label}"#)));
    let [(found, _)] = &boxes(&page)[..] else {
        panic!("one box")
    };
    assert_near(found[0], width("One x", "") - width("x", ""));
    assert_near(found[2] - found[0], width("Label", "") + 8.0);
    let label = span(&format!("{LABEL} px-[4pt]"), "Label");
    let column = |text_before: &str| text("", &format!(r#""{text_before} ",{label}"#));
    let page = paint(&format!(
        r#"{{"t":"view","className":"columns-2 gap-[20pt]","children":[{},{}]}}"#,
        column("One"),
        column("One")
    ));
    let found = boxes(&page);
    assert_eq!(found.len(), 2);
    assert_near(found[1].0[0] - found[0].0[0], 110.0);
}

#[test]
fn a_ligature_next_to_a_box_keeps_its_place() {
    for (before, inside, after) in [("of", "fi", "ce"), ("a", "ffi", "x")] {
        let label = span(&format!("{LABEL} px-[4pt]"), inside);
        let page = paint(&text("", &format!(r#""{before}",{label},"{after}""#)));
        let [(found, _)] = &boxes(&page)[..] else {
            panic!("one box")
        };
        assert_near(found[0], width(before, ""));
        assert_near(found[2] - found[0], width(inside, "") + 8.0);
        let words = words(&page);
        assert_near(words[1].1, found[0] + 4.0);
        assert_near(words[2].1, found[2]);
    }
}

#[test]
fn a_run_of_glyphs_is_as_wide_as_its_text() {
    let run = |class: &str, text_before: &str, label: &str| -> Vec<(String, f32, f32)> {
        let page = paint(&text(
            "",
            &format!(r#""{text_before}",{}"#, span(class, label)),
        ));
        let runs = page.glyph_runs().map(|run| {
            let width: f32 = run.glyphs.iter().map(|glyph| glyph.advance).sum();
            (run.text.to_owned(), run.x, width * run.size)
        });
        runs.collect()
    };
    let plain = run("", "a", "Label");
    let boxed = run("pl-[6pt] pr-[4pt] mr-[1pt]", "a", "Label");
    assert_eq!(boxed[1].0, "Label");
    assert_near(boxed[1].1, plain[1].1 + 6.0);
    assert_near(boxed[1].2, plain[1].2);
    // The words of a text from right to left have a run each.
    let words = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}";
    let plain = run("", "", words);
    let boxed = run("pl-[6pt] pr-[4pt]", "", words);
    assert_eq!(boxed.len(), 3);
    for (index, (boxed, plain)) in boxed.iter().zip(&plain).enumerate() {
        assert_near(boxed.2, plain.2);
        assert!(boxed.1 >= 6.0 || index < 2, "{boxed:?}");
    }
}
