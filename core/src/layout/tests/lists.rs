//! The markers of list items: where they are and what they share a line
//! with. The places are those that Chromium prints, which rounds the metrics
//! of fonts to pixels; the default text is 12 pt tall on 18 pt lines.

use super::paint::prepared;
use super::{lay_out, view};
use crate::display::{DisplayItem, DisplayList, DisplayPage, Fill, FilledPath, Segment};

const RED: &str = "marker:text-[#ff0000]";

fn document(children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":300,"height":300}},"children":[{children}]}}]}}"#
    )
}

/// A list with red markers.
fn list(class: &str, more: &str, items: &[String]) -> String {
    let items = items.join(",");
    format!(
        r#"{{"t":"view","role":"list","className":"{RED} {class}"{more},"children":[{items}]}}"#
    )
}

fn item(class: &str) -> String {
    format!(r#"{{"t":"text","role":"listitem","className":"{class}","text":"Text"}}"#)
}

fn item_with(class: &str, children: &str) -> String {
    format!(r#"{{"t":"view","role":"listitem","className":"{class}","children":[{children}]}}"#)
}

/// Something red: its characters or `disc`, `circle` and `square`, its left
/// edge, and its baseline or top.
#[derive(Debug, Clone, PartialEq)]
struct Marked(String, f32, f32);

fn is_red(fill: Fill) -> bool {
    fill.r > 0.9 && fill.g < 0.1
}

/// Left edge, top and size of a path as wide as tall.
fn bounds(segments: &[Segment]) -> (f32, f32, f32) {
    let ends = segments.iter().filter_map(|segment| match *segment {
        Segment::MoveTo(x, y) | Segment::LineTo(x, y) | Segment::CubicTo(_, _, _, _, x, y) => {
            Some((x, y))
        }
        Segment::QuadTo(..) | Segment::Close => None,
    });
    let (mut left, mut top, mut right) = (f32::MAX, f32::MAX, f32::MIN);
    for (x, y) in ends {
        (left, top, right) = (left.min(x), top.min(y), right.max(x));
    }
    (left, top, right - left)
}

fn marks_of(page: &DisplayPage) -> Vec<Marked> {
    let mut marks: Vec<Marked> = Vec::new();
    for item in &page.items {
        match item {
            DisplayItem::Glyphs(run) => {
                let run = page.glyphs.get(run);
                if is_red(run.fill) {
                    marks.push(Marked(run.text.to_owned(), run.x, run.baseline));
                }
            }
            DisplayItem::Path(path) if is_red(path.fill) => {
                let (left, top, _) = bounds(&path.path.segments);
                let is_round = path
                    .path
                    .segments
                    .iter()
                    .any(|segment| matches!(segment, Segment::CubicTo(..)));
                let name = if is_round { "disc" } else { "square" };
                marks.push(Marked(name.to_owned(), left, top));
            }
            DisplayItem::Stroke(stroke) if is_red(stroke.fill) => {
                let (left, top, _) = bounds(&stroke.path.segments);
                marks.push(Marked("circle".to_owned(), left, top));
            }
            _ => {}
        }
    }
    marks
}

/// Where the other texts start, and their baselines.
fn texts_of(page: &DisplayPage) -> Vec<(f32, f32)> {
    page.glyph_runs()
        .filter(|run| !is_red(run.fill) && !run.text.trim().is_empty())
        .map(|run| (run.x, run.baseline))
        .collect()
}

fn paint(children: &str) -> DisplayList {
    lay_out(&document(children)).display()
}

#[track_caller]
fn assert_marks(children: &str, expected: &[(&str, f32, f32)]) {
    let list = paint(children);
    let marks = marks_of(&list.pages[0]);
    let is_close = |mark: &Marked, expected: &(&str, f32, f32)| {
        mark.0 == expected.0
            && (mark.1 - expected.1).abs() < 0.45
            && (mark.2 - expected.2).abs() < 0.45
    };
    assert!(
        marks.len() == expected.len()
            && marks
                .iter()
                .zip(expected)
                .all(|(mark, expected)| is_close(mark, expected)),
        "{marks:?}\n{expected:?}"
    );
}

#[test]
fn numbers_end_in_front_of_the_item_on_its_baseline() {
    assert_marks(
        &list(
            "list-decimal pl-12",
            r#","start":9"#,
            &[item(""), item("text-[24px]"), item("p-4 border-4")],
        ),
        &[
            ("9. ", 22.79, 13.5),
            ("10. ", 5.89, 38.25),
            // Neither border nor padding moves the marker, but the line does.
            ("11. ", 15.94, 73.5),
        ],
    );
}

#[test]
fn symbols_follow_the_font_and_keep_their_distance() {
    for (class, name) in [
        ("list-disc", "disc"),
        ("list-[circle]", "circle"),
        ("list-[square]", "square"),
    ] {
        assert_marks(
            &list(
                &format!("{class} pl-6"),
                "",
                &[item(""), item("text-[24px]"), item("text-center")],
            ),
            &[(name, 4.35, 7.35), (name, -0.05, 28.7), (name, 4.35, 52.35)],
        );
    }
    let page = &paint(&list("list-disc pl-6", "", &[item("")])).pages[0];
    let discs: Vec<_> = page
        .items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Path(path) => Some(&**path),
            _ => None,
        })
        .map(|path: &FilledPath| bounds(&path.path.segments).2)
        .collect();
    assert_eq!(discs.len(), 1);
    assert!((discs[0] - 4.28).abs() < 0.01, "{discs:?}");
}

#[test]
fn markers_are_on_the_other_side_from_right_to_left() {
    // The item ends at 264 pt. The first character is the last one there.
    let rtl = r#","dir":"rtl""#;
    assert_marks(
        &list("list-decimal pr-12", rtl, &[item("")]),
        &[
            ("1", 270.34, 13.66),
            (".", 267.12, 13.66),
            (" ", 264.0, 13.66),
        ],
    );
    assert_marks(
        &list("list-disc pr-12", rtl, &[item("")]),
        &[("disc", 273.53, 7.35)],
    );
    let inside = paint(&list("list-disc list-inside", rtl, &[item("")]));
    let page = &inside.pages[0];
    let (mark, text) = (&marks_of(page)[0], texts_of(page)[0]);
    assert!((mark.1 - (300.0 - 4.28)).abs() < 0.01, "{mark:?}");
    // 12 pt and one pixel between them.
    assert!((text.0 - 259.9).abs() < 0.4, "{text:?}");
}

#[test]
fn inside_markers_start_the_first_line() {
    let long = "word ".repeat(40);
    let items = [
        item(""),
        item("text-center"),
        item("indent-4"),
        format!(r#"{{"t":"text","role":"listitem","text":"{long}"}}"#),
    ];
    let decimal = paint(&list("list-decimal list-inside", "", &items));
    let page = &decimal.pages[0];
    let starts: Vec<_> = marks_of(page).iter().map(|mark| mark.1.round()).collect();
    assert_eq!(starts, [0.0, 132.0, 12.0, 0.0]);
    let texts = texts_of(page);
    let starts: Vec<_> = texts.iter().map(|text| text.0.round()).collect();
    // Only the first line of the long text is behind its marker.
    assert_eq!(starts[..5], [13.0, 145.0, 25.0, 13.0, 0.0]);

    let disc = paint(&list("list-disc list-inside", "", &items[..2]));
    let page = &disc.pages[0];
    assert_marks(
        &list("list-disc list-inside", "", &items[..2]),
        &[("disc", 0.0, 7.35), ("disc", 129.9, 25.35)],
    );
    assert!((texts_of(page)[0].0 - 17.1).abs() < 0.2);
}

#[test]
fn the_marker_is_on_the_first_line_of_text_in_the_item() {
    let picture = r#"{"t":"view","className":"h-10"}"#;
    let text = r#"{"t":"text","className":"pl-4 pt-2","text":"Text"}"#;
    let row = r#"{"t":"view","className":"flex items-center","children":[{"t":"view","className":"size-10"},{"t":"text","text":"Text"}]}"#;
    assert_marks(
        &list(
            "list-decimal pl-6",
            "",
            &[
                item_with("", &format!("{picture},{text}")),
                item_with("", row),
                // Hidden texts and those out of the flow have no line here.
                item_with(
                    "",
                    &format!(
                        r#"{{"t":"text","className":"hidden","text":"No"}},{{"t":"text","className":"absolute top-20","text":"No"}},{text}"#
                    ),
                ),
            ],
        ),
        &[
            ("1. ", 4.79, 49.66),
            ("2. ", 4.79, 73.66),
            ("3. ", 4.79, 103.66),
        ],
    );
}

#[test]
fn an_item_without_text_has_a_line_for_its_marker() {
    let items = [
        item_with("p-2", ""),
        item(""),
        item_with("", r#"{"t":"view","className":"h-10"}"#),
        item_with("h-2", ""),
        item(""),
    ];
    assert_marks(
        &list("list-decimal pl-6", "", &items),
        &[
            ("1. ", 4.79, 19.5),
            ("2. ", 4.79, 43.5),
            ("3. ", 4.79, 61.5),
            ("4. ", 4.79, 91.5),
            // A height of its own is that of an empty item.
            ("5. ", 4.79, 97.5),
        ],
    );
    let low = [
        item_with("max-h-2", ""),
        item(""),
        item_with("h-2", r#"{"t":"view","className":"h-1"}"#),
        item(""),
    ];
    assert_marks(
        &list("list-decimal pl-6", "", &low),
        &[
            ("1. ", 4.79, 13.5),
            ("2. ", 4.79, 19.5),
            ("3. ", 4.79, 37.5),
            ("4. ", 4.79, 55.5),
        ],
    );
    // A share of a height that nobody knows does not take the line away.
    for class in ["h-full", "min-h-full", "max-h-full"] {
        let items = [item_with(class, ""), item("")];
        assert_marks(
            &list("list-decimal pl-6", "", &items),
            &[("1. ", 4.79, 13.5), ("2. ", 4.79, 31.5)],
        );
    }
    // Without a marker, nothing keeps it open.
    let list = paint(&list("list-none", "", &[item_with("", ""), item("")]));
    assert!((texts_of(&list.pages[0])[0].1 - 13.66).abs() < 0.01);
}

#[test]
fn nested_items_share_the_first_line() {
    let inner = list(
        "list-disc pl-6",
        "",
        &[item(""), item_with("", ""), item("")],
    );
    let empty = list("list-disc pl-6", "", &[item_with("", ""), item("")]);
    assert_marks(
        &list(
            "list-decimal pl-6",
            "",
            &[item_with("", &inner), item_with("", &empty)],
        ),
        &[
            ("1. ", 4.79, 13.5),
            ("disc", 22.35, 7.35),
            ("disc", 22.35, 25.35),
            ("disc", 22.35, 43.35),
            // The marker of an empty item is a line like any other.
            ("2. ", 4.79, 67.5),
            ("disc", 22.35, 61.35),
            ("disc", 22.35, 79.35),
        ],
    );
    // An empty text is an empty item, too.
    let empty = r#"{"t":"text","role":"listitem","text":""}"#.to_owned();
    let inner = list("list-disc pl-6", "", &[empty, item("")]);
    assert_marks(
        &list("list-decimal pl-6", "", &[item_with("", &inner)]),
        &[
            ("1. ", 4.79, 13.5),
            ("disc", 22.35, 7.35),
            ("disc", 22.35, 25.35),
        ],
    );
    // Inside, one comes after the other.
    let inner = list("list-decimal list-inside", "", &[item("")]);
    let both = paint(&list(
        "list-[upper-roman] list-inside",
        "",
        &[item_with("", &inner)],
    ));
    let marks = marks_of(&both.pages[0]);
    assert_eq!(marks[0].0, "I. ");
    assert_eq!(marks[1].0, "1. ");
    assert!(marks[0].1.abs() < 0.01 && marks[1].1 > marks[0].1 + 5.0);
    assert!(texts_of(&both.pages[0])[0].0 > marks[1].1 + 10.0);
}

#[test]
fn markers_inside_of_items_without_text_have_a_line_above() {
    let block = r#"{"t":"view","className":"h-10"}"#;
    let field = r#"{"t":"view","field":{"type":"text","name":"name","label":"Name"}}"#;
    assert_marks(
        &list(
            "list-decimal list-inside",
            "",
            &[
                item_with("p-2", ""),
                item_with("p-2", block),
                item(""),
                item_with("", field),
            ],
        ),
        &[
            ("1. ", 6.0, 19.5),
            ("2. ", 6.0, 49.5),
            ("3. ", 0.0, 103.5),
            ("4. ", 0.0, 121.5),
        ],
    );
    // The marker of a list inside follows on the same line.
    let inner = list("list-decimal list-inside", "", &[item_with("", block)]);
    for rtl in ["", r#","dir":"rtl""#] {
        let both = paint(&list(
            "list-[upper-roman] list-inside",
            rtl,
            &[item_with("", &inner), item("")],
        ));
        let page = &both.pages[0];
        let marks = marks_of(page);
        let lines: Vec<_> = marks.iter().map(|mark| mark.2.round()).collect();
        // From right to left, each character is one of its own.
        let (one, all) = if rtl.is_empty() { (1, 3) } else { (3, 9) };
        assert_eq!(marks.len(), all, "{marks:?}");
        assert!(
            lines[..one * 2].iter().all(|line| *line == 14.0),
            "{marks:?}"
        );
        assert!((marks[all - 1].2 - 61.5).abs() < 0.45, "{marks:?}");
        let (outer, inner) = (&marks[one - 1], &marks[one]);
        assert_eq!(outer.1 < inner.1, rtl.is_empty(), "{marks:?}");
        assert!((outer.1 - inner.1).abs() > 3.0, "{marks:?}");
    }
}

#[test]
fn a_word_that_does_not_fit_beside_a_marker_inside_is_below_it() {
    let baselines = |class: &str, item_class: &str, text: &str| {
        let item = format!(
            r#"{{"t":"text","role":"listitem","className":"{item_class}","text":"{text}"}}"#
        );
        let list = paint(&list(
            &format!("list-decimal list-inside {class}"),
            "",
            &[item],
        ));
        let page = &list.pages[0];
        assert_eq!(marks_of(page)[0].2.round(), 14.0);
        texts_of(page)
            .iter()
            .map(|(x, baseline)| (x.round(), baseline.round()))
            .collect::<Vec<_>>()
    };
    // The word is 78 pt wide and the marker 13 pt.
    let word = "Wwwwwwww";
    let below = [(0.0, 32.0)];
    assert_eq!(baselines("w-[95pt]", "", word), [(13.0, 14.0)]);
    assert_eq!(baselines("w-[85pt]", "", word), below);
    for class in ["wrap-break-word", "text-pretty", "text-balance"] {
        assert_eq!(baselines("w-[85pt]", class, word), below, "{class}");
    }
    let more = format!("{word} {word}");
    assert_eq!(baselines("w-[85pt]", "", &more), [(0.0, 32.0), (0.0, 50.0)]);
    // Without a wrap, all is on one line.
    assert_eq!(
        baselines("w-[85pt]", "whitespace-nowrap", word),
        [(13.0, 14.0)]
    );
    // The narrowest box has space for the word, but not for both.
    assert_eq!(baselines("w-min", "", word), below);
    assert_eq!(baselines("w-max", "", word), [(13.0, 14.0)]);
}

#[test]
fn a_word_below_its_marker_breaks_like_one_without() {
    // A break inside a ligature stays only where all of its lines fit.
    let text = |role: &str, width: u32| {
        format!(
            r#"{{"t":"text",{role}"lang":"en","className":"w-[{width}pt] hyphens-auto wrap-break-word","text":"traffic"}}"#
        )
    };
    let lines = |children: &str| -> Vec<_> {
        let list = paint(children);
        let runs = list.pages[0].glyph_runs().filter(|run| !is_red(run.fill));
        runs.map(|run| (run.text.to_owned(), run.baseline.round()))
            .collect()
    };
    for (width, breaks) in [(20, "tra|ffic"), (24, "traf|fic"), (32, "traf|fic")] {
        let plain = lines(&text("", width));
        let parts: Vec<_> = plain
            .iter()
            .map(|(part, _)| part.trim_end_matches('\u{AD}'))
            .collect();
        assert_eq!(parts.join("|"), breaks, "{width}");
        let item = text(r#""role":"listitem","#, width);
        let marked = lines(&list("list-decimal list-inside", "", &[item]));
        let moved: Vec<_> = plain
            .into_iter()
            .map(|(part, y)| (part, y + 18.0))
            .collect();
        assert_eq!(marked, moved, "{width}");
    }
}

#[test]
fn what_is_only_around_the_line_leaves_the_marker_alone() {
    let numbers = |item_class: &str, class: &str| {
        let inner = format!(r#"{{"t":"text","className":"{class}","text":"Text"}}"#);
        let laid = paint(&list(
            "list-decimal pl-6",
            "",
            &[item_with(item_class, &inner), item("")],
        ));
        let page = &laid.pages[0];
        let mut depth = 0_i32;
        let mut depths = Vec::new();
        for item in &page.items {
            match item {
                DisplayItem::PushClip(..)
                | DisplayItem::PushOpacity(_)
                | DisplayItem::PushTransform(_) => depth += 1,
                DisplayItem::PopClip | DisplayItem::PopOpacity | DisplayItem::PopTransform => {
                    depth -= 1;
                }
                DisplayItem::Glyphs(run) if is_red(page.glyphs.get(run).fill) => depths.push(depth),
                _ => {}
            }
        }
        assert_eq!(depth, 0);
        let marks = marks_of(page);
        assert_eq!(marks.len(), 2, "{item_class} {class}: {marks:?}");
        assert!((marks[0].1 - 4.79).abs() < 0.45, "{class}: {marks:?}");
        assert!((marks[0].2 - 13.5).abs() < 0.45, "{class}: {marks:?}");
        depths[0]
    };
    for class in [
        "truncate",
        "line-clamp-1",
        "overflow-hidden",
        "opacity-50",
        "rotate-45",
        "relative top-2 left-3",
        "overflow-hidden opacity-50 rotate-45 relative top-2",
    ] {
        assert_eq!(numbers("", class), 0, "{class}");
    }
    // What the item has is for its marker too.
    assert_eq!(numbers("overflow-hidden", "truncate"), 1);
    assert_eq!(numbers("opacity-50", "overflow-hidden"), 1);
}

#[test]
fn a_table_in_an_item_repeats_its_header_without_the_marker() {
    let cell = |children: &str| {
        format!(r#"{{"t":"row","children":[{{"t":"cell","children":[{children}]}}]}}"#)
    };
    let text = r#"{"t":"text","text":"Text"}"#;
    let rows = vec![cell(r#"{"t":"view","className":"h-[100pt]"}"#); 6].join(",");
    let header =
        |children: &str| cell(children).replacen(r#""t":"row""#, r#""t":"row","header":true"#, 1);
    let table = |children: &str| {
        format!(
            r#"{{"t":"table","columns":[{{"width":"100pt"}}],"children":[{},{rows}]}}"#,
            header(children)
        )
    };
    let counts = |children: &str| {
        let laid = paint(children);
        assert!(laid.pages.len() > 2);
        laid.pages
            .iter()
            .map(|page| (marks_of(page).len(), texts_of(page).len()))
            .collect::<Vec<_>>()
    };
    let found = counts(&list(
        "list-decimal pl-6",
        "",
        &[item_with("", &table(text))],
    ));
    assert_eq!(found[0], (1, 1));
    assert!(found[1..].iter().all(|page| *page == (0, 1)), "{found:?}");
    // The live preview paints some of the pages.
    let items = [item_with("", &table(text))];
    let mut laid = lay_out(&document(&list("list-decimal pl-6", "", &items)));
    let preview = laid.display_pages(&(1..2));
    assert_eq!(preview.pages.len(), 1);
    assert_eq!(marks_of(&preview.pages[0]), []);
    // A list in the header is repeated with it.
    let found = counts(&table(&list("list-decimal pl-6", "", &[item("")])));
    assert!(found.iter().all(|page| *page == (1, 1)), "{found:?}");
}

#[test]
fn a_taller_marker_moves_the_text_down() {
    let baselines = |class: &str, items: &[String]| {
        let list = paint(&list(class, "", items));
        let baselines: Vec<_> = texts_of(&list.pages[0]).iter().map(|text| text.1).collect();
        baselines
    };
    let close = |found: &[f32], expected: &[f32]| {
        let is_close = found
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.45);
        assert!(
            found.len() == expected.len() && is_close,
            "{found:?} {expected:?}"
        );
    };
    let tall = "marker:text-[30px]";
    // Outside, the line keeps its height below the text.
    close(
        &baselines("list-decimal pl-12", &[item(""), item(tall), item("")]),
        &[13.5, 43.5, 61.5],
    );
    // Inside, the marker is part of the line.
    close(
        &baselines("list-decimal list-inside", &[item(tall), item("")]),
        &[25.5, 47.25],
    );
    // The space below is in the first line, not below all of them.
    let two = r#"{"t":"text","role":"listitem","className":"marker:text-[30px] whitespace-pre-line","text":"One\nTwo"}"#;
    close(
        &baselines("list-decimal list-inside", &[two.to_owned(), item("")]),
        &[25.5, 47.25, 65.25],
    );
    // Several on one line need the space below once.
    let nested = |inner: String| list("list-decimal list-inside", "", &[item_with("", &inner)]);
    close(
        &baselines(
            "list-decimal list-inside",
            &[
                item_with(
                    tall,
                    &nested(nested(list("list-decimal list-inside", "", &[item("")]))),
                ),
                item(""),
            ],
        ),
        &[25.5, 47.25],
    );
    // The text inside is smaller than the marker of the item.
    let small = r#"{"t":"text","className":"text-[12px]","text":"Text"}"#;
    let block = r#"{"t":"view","className":"h-4"}"#;
    close(
        &baselines(
            "list-disc pl-6",
            &[
                item_with("", small),
                item_with("pt-2", small),
                item_with("", &format!("{block},{small}")),
                // A place in the middle of a row leaves enough of it.
                item_with(
                    "",
                    &format!(
                        r#"{{"t":"view","className":"flex items-center h-10","children":[{small}]}}"#
                    ),
                ),
            ],
        ),
        &[13.5, 36.6, 65.5, 87.2],
    );
}

#[test]
fn a_marker_is_painted_once_with_the_start_of_its_item() {
    let long = "word ".repeat(400);
    let long = format!(r#"{{"t":"text","role":"listitem","text":"{long}"}}"#);
    let deep = item_with(
        "",
        r#"{"t":"view","className":"h-[200pt]"},{"t":"text","text":"Text"}"#,
    );
    let mut laid = lay_out(&document(&list(
        "list-decimal pl-12",
        r#","start":4"#,
        &[item(""), long, item(""), deep],
    )));
    assert!(laid.page_count() > 2);
    let list = laid.display();
    let found: Vec<_> = list
        .pages
        .iter()
        .enumerate()
        .flat_map(|(page, display)| {
            marks_of(display)
                .into_iter()
                .map(move |mark| (page, mark.0.trim().to_owned()))
        })
        .collect();
    let numbers: Vec<_> = found.iter().map(|(_, number)| number.as_str()).collect();
    assert_eq!(numbers, ["4.", "5.", "6.", "7."], "{found:?}");
    assert_eq!(found[1].0, 0);
    assert!(found[2].0 >= 2, "{found:?}");
}

#[test]
fn headers_repeat_their_markers() {
    let header = list("list-disc pl-6", "", &[item("")]);
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":300,"height":300}},"header":{header},"children":[{{"t":"view","className":"h-[200pt]"}},{{"t":"view","className":"h-[200pt]"}}]}}]}}"#
    );
    let list = lay_out(&json).display();
    assert_eq!(list.pages.len(), 2);
    for page in &list.pages {
        assert_eq!(marks_of(page).len(), 1);
    }
}

#[test]
fn markers_work_in_tables_columns_and_rows() {
    let items = list("list-decimal pl-6", "", &[item(""), item("")]);
    let numbers = |children: &str| -> Vec<_> {
        let list = paint(children);
        marks_of(&list.pages[0])
            .into_iter()
            .map(|mark| (mark.0.trim().to_owned(), mark.1.round(), mark.2.round()))
            .collect()
    };
    let expected = |x: f32, y: f32| [("1.".to_owned(), x, y), ("2.".to_owned(), x, y + 18.0)];
    let table = format!(
        r#"{{"t":"table","columns":[{{"width":"100pt"}},{{"width":"100pt"}}],"children":[{{"t":"row","children":[{{"t":"cell","children":[]}},{{"t":"cell","className":"p-2","children":[{items}]}}]}}]}}"#
    );
    assert_eq!(numbers(&table), expected(111.0, 20.0));
    let row = view("flex", &[view("w-20", &[]), items.clone()]);
    assert_eq!(numbers(&row), expected(65.0, 14.0));
    // The second item starts the second column of 150 pt.
    let columns = view("columns-2 gap-0", &[items]);
    assert_eq!(
        numbers(&columns),
        [("1.".to_owned(), 5.0, 14.0), ("2.".to_owned(), 155.0, 14.0)]
    );
    // A text in columns is its own item: the marker is in front of all.
    let long = "word ".repeat(60);
    let text =
        format!(r#"{{"t":"text","role":"listitem","className":"columns-2","text":"{long}"}}"#);
    assert_eq!(
        numbers(&list("list-decimal pl-6", "", &[text])),
        [("1.".to_owned(), 5.0, 14.0)]
    );
}

#[test]
fn hidden_and_clipped_items_show_no_marker() {
    let list = paint(&list(
        "list-decimal pl-6",
        "",
        &[
            item("invisible"),
            item("hidden"),
            item("opacity-50"),
            item(""),
        ],
    ));
    let numbers: Vec<_> = marks_of(&list.pages[0])
        .into_iter()
        .map(|mark| mark.0)
        .collect();
    assert_eq!(numbers, ["2. ", "3. "]);
}

#[test]
fn the_marker_of_a_field_is_beside_its_text() {
    let field = |class: &str| {
        item_with(
            "",
            &format!(
                r#"{{"t":"view","className":"{class}","field":{{"type":"text","name":"{class}","label":"Name"}}}}"#
            ),
        )
    };
    let children = list(
        "list-decimal pl-6",
        "",
        &[field("p-0"), field("p-0 h-20"), field("p-0 pt-4 h-20")],
    );
    let list = prepared(&document(&children));
    let marks = marks_of(&list.pages[0]);
    let first = marks[0].2;
    let height = marks[1].2 - first;
    // The first field is 19.5 pt tall. In one of 60 pt, the text is in the
    // middle.
    assert!((height - (19.5 + 20.25)).abs() < 0.1, "{marks:?}");
    assert!((marks[2].2 - marks[1].2 - 66.0).abs() < 0.1, "{marks:?}");
}

#[test]
fn a_field_that_is_an_item_is_beside_its_marker() {
    let field = |attributes: &str| {
        format!(
            r#"{{"t":"view","role":"listitem"{attributes},"field":{{"type":"text","name":"name","label":"Name"}}}}"#
        )
    };
    let place = |json: &str| {
        let list = prepared(&document(json));
        let page = &list.pages[0];
        let marks = marks_of(page);
        let area = page.fields.first().expect("a field");
        let rect = area.rect;
        (marks, [rect.x, rect.x + rect.width])
    };
    let (marks, widget) = place(&list("list-decimal list-inside", "", &[field("")]));
    assert!(marks[0].1.abs() < 0.01, "{marks:?}");
    assert!(widget[0] > 10.0 && widget[1] < 300.1, "{widget:?}");
    let alone = widget[0];
    // An item around it has its marker there too.
    let inner = list("list-decimal list-inside", "", &[field("")]);
    let outer = list("list-decimal list-inside", "", &[item_with("", &inner)]);
    let (marks, widget) = place(&outer);
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(marks[1].1 > marks[0].1 + 10.0, "{marks:?}");
    let distance = widget[0] - marks[1].1;
    assert!((distance - alone).abs() < 0.01, "{marks:?} {widget:?}");
    // From right to left, the marker is on the other side.
    let (marks, widget) = place(&list(
        "list-decimal list-inside",
        r#","dir":"rtl""#,
        &[field("")],
    ));
    assert!(widget[0] < 2.0 && widget[1] < 290.0, "{widget:?}");
    assert!(marks[0].1 >= widget[1] - 0.01, "{marks:?} {widget:?}");
}

#[test]
fn text_that_is_empty_on_one_page_keeps_the_line_of_its_marker() {
    // The header shows the title that a page goes on with, so the first page
    // has none.
    let running = r#"{"t":"text","className":"CLASS","role":"listitem","text":[{"t":"marker","name":"title","select":"first-except"}]}"#;
    let content = r#"{"t":"view","className":"h-[50pt]","markers":[{"name":"title","value":"Title"}]},{"t":"view","className":"break-before-page h-[50pt]"}"#;
    for (class, line) in [("", 18.0), ("leading-10", 30.0)] {
        for place in ["list-outside", "list-inside"] {
            let running = running.replace("CLASS", class);
            let text = running.replace(r#""role":"listitem","#, "");
            for running in [running, item_with("", &text)] {
                let list = list(
                    &format!("list-decimal {place} pl-6"),
                    "",
                    &[running, item("")],
                );
                let json = format!(
                    r#"{{"v":1,"pages":[{{"size":{{"width":300,"height":250}},"header":{list},"children":[{content}]}}]}}"#
                );
                let list = prepared(&json);
                assert_eq!(list.pages.len(), 2, "{class} {place}");
                let marks: Vec<_> = list.pages.iter().map(marks_of).collect();
                // Both pages have both markers in the same places.
                assert_eq!(marks[0], marks[1], "{class} {place}");
                assert_eq!(marks[0].len(), 2, "{class} {place}");
                let down = marks[0][1].2 - marks[0][0].2;
                assert!((down - line).abs() < 6.1, "{class} {place}: {down}");
                let texts = texts_of(&list.pages[1]);
                assert!((texts[0].1 - marks[1][0].2).abs() < 0.01, "{texts:?}");
                if place == "list-inside" {
                    assert!(texts[0].0 > marks[1][0].1 + 5.0, "{texts:?}");
                }
            }
        }
    }
}

#[test]
fn fields_and_page_numbers_have_markers() {
    let field = r#"{"t":"view","field":{"type":"text","name":"name","label":"Name"}}"#;
    let children = list(
        "list-decimal pl-6",
        "",
        &[
            item_with("", field),
            r#"{"t":"text","role":"listitem","text":"{page} of {pages}"}"#.to_owned(),
        ],
    );
    let list = prepared(&document(&children));
    let marks = marks_of(&list.pages[0]);
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(
        marks[0].2 > 8.0 && marks[1].2 > marks[0].2 + 10.0,
        "{marks:?}"
    );
}
