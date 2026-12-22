//! Outlines: around the border box, over the content, without a part in
//! the layout. Pages are 200 pt wide.

use super::{lay_out, view};
use crate::display::{ArtifactKind, DisplayItem, DisplayList, DisplayPage, Mark, Segment};

fn text(text: &str, class: &str) -> String {
    format!(r#"{{"t":"text","text":"{text}","className":"{class}"}}"#)
}

fn paint(height: f32, children: &[String]) -> DisplayList {
    lay_out(&format!(
        r#"{{"v":1,"tagged":true,"meta":{{"lang":"en"}},"pages":[{{"size":{{"width":200,"height":{height}}},"children":[{}]}}]}}"#,
        children.join(",")
    ))
    .display()
}

/// What a page draws: boxes as left, top, right and bottom edges with the
/// red channel of their color, texts and clips.
#[derive(Debug, PartialEq)]
enum Drawn {
    Rect([f32; 4], u8),
    Ring([f32; 4], u8),
    Stroke,
    Text(String),
    Clip,
    PopClip,
}

fn drawn(page: &DisplayPage) -> Vec<Drawn> {
    let red = |value: f32| (value * 255.0).round() as u8;
    page.items
        .iter()
        .map(|item| match item {
            DisplayItem::Rect(rect) => Drawn::Rect(
                [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height],
                red(rect.fill.r),
            ),
            DisplayItem::Path(path) => Drawn::Ring(edges(&path.path.segments), red(path.fill.r)),
            DisplayItem::Stroke(_) => Drawn::Stroke,
            DisplayItem::Glyphs(run) => Drawn::Text(page.glyphs.get(run).text.to_owned()),
            DisplayItem::PushClip(_) => Drawn::Clip,
            DisplayItem::PopClip => Drawn::PopClip,
            _ => panic!("unexpected item"),
        })
        .collect()
}

fn edges(segments: &[Segment]) -> [f32; 4] {
    let mut edges = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for segment in segments {
        if let Segment::MoveTo(x, y) | Segment::LineTo(x, y) | Segment::CubicTo(.., x, y) = *segment
        {
            edges = [
                edges[0].min(x),
                edges[1].min(y),
                edges[2].max(x),
                edges[3].max(y),
            ];
        }
    }
    edges
}

/// The rectangle around everything drawn in the outline color `#ff0000`.
fn outline_edges(page: &DisplayPage) -> Option<[f32; 4]> {
    drawn(page)
        .into_iter()
        .filter_map(|item| match item {
            Drawn::Rect(edges, 255) | Drawn::Ring(edges, 255) => Some(edges),
            _ => None,
        })
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

const RED: &str = "outline-[#ff0000]";

#[track_caller]
fn assert_outline(class: &str, expected: Option<[f32; 4]>) {
    let boxed = view(&format!("m-[50pt] h-[40pt] w-[60pt] {RED} {class}"), &[]);
    let list = paint(200.0, &[boxed]);
    assert_eq!(outline_edges(&list.pages[0]), expected, "{class}");
}

#[test]
fn width_and_offset_extend_the_line_around_the_box() {
    // The box spans 50 to 110 and 50 to 90.
    assert_outline("outline", Some([49.25, 49.25, 110.75, 90.75]));
    assert_outline("outline-[2pt]", Some([48.0, 48.0, 112.0, 92.0]));
    assert_outline(
        "outline-[2pt] outline-offset-[3pt]",
        Some([45.0, 45.0, 115.0, 95.0]),
    );
    assert_outline(
        "outline-[2pt] -outline-offset-[5pt]",
        Some([53.0, 53.0, 107.0, 87.0]),
    );
    // So far inside, two lines meet in the middle of the box.
    assert_outline(
        "outline-[2pt] outline-offset-[-100pt]",
        Some([78.0, 68.0, 82.0, 72.0]),
    );
    // A style alone has CSS's width `medium`.
    assert_outline("outline-solid", Some([47.75, 47.75, 112.25, 92.25]));
}

#[test]
fn nothing_is_drawn_without_a_width_or_a_visible_style() {
    for class in [
        "",
        "outline-offset-4",
        "outline-0",
        "outline-none outline-2",
        "outline-2 outline-none",
        "outline-hidden outline-2",
        "outline-2 outline-transparent",
    ] {
        assert_outline(class, None);
    }
}

#[test]
fn the_line_follows_rounded_corners_and_line_styles() {
    let page = |class: &str| {
        let boxed = view(
            &format!("m-[50pt] h-[40pt] {RED} outline-[3pt] {class}"),
            &[],
        );
        let list = paint(200.0, &[boxed]);
        drawn(&list.pages[0])
    };
    assert!(matches!(page("rounded-[6pt]")[..], [Drawn::Ring(..)]));
    assert!(matches!(page("")[..], [Drawn::Rect(..), ..]));
    assert_eq!(page("outline-double").len(), 2);
    for class in ["outline-dashed", "outline-dotted"] {
        assert_eq!(
            page(class),
            [Drawn::Stroke, Drawn::Stroke, Drawn::Stroke, Drawn::Stroke]
        );
    }
}

#[test]
fn outlines_do_not_move_anything() {
    let plain = [view("p-2", &[text("A", "")]), text("B", "")];
    let outlined = [
        view("p-2 outline-8 outline-offset-8", &[text("A", "outline-4")]),
        text("B", ""),
    ];
    let lines = |children: &[String]| -> Vec<(String, f32, f32)> {
        paint(200.0, children).pages[0]
            .glyph_runs()
            .map(|run| (run.text.to_owned(), run.x, run.baseline))
            .collect()
    };
    assert_eq!(lines(&plain), lines(&outlined));
}

#[test]
fn outlines_are_above_later_boxes_and_below_positioned_ones() {
    let green = "bg-[#00ff00]";
    let children = [
        view(
            &format!("relative h-[20pt] {RED} outline-[2pt] rounded"),
            &[
                view(&format!("absolute h-[5pt] {green}"), &[text("Badge", "")]),
                text("First", ""),
            ],
        ),
        view(&format!("h-[20pt] {RED} outline-[2pt] rounded"), &[]),
        view(green, &[text("Second", "")]),
    ];
    let list = paint(200.0, &children);
    let order: Vec<String> = drawn(&list.pages[0])
        .iter()
        .map(|item| match item {
            Drawn::Text(text) => text.clone(),
            Drawn::Ring(..) => "outline".to_owned(),
            Drawn::Rect(..) => "background".to_owned(),
            item => panic!("{item:?}"),
        })
        .collect();
    assert_eq!(
        order,
        [
            "First",
            "outline",
            "background",
            "Badge",
            "background",
            "Second",
            "outline"
        ]
    );
}

#[test]
fn positioned_content_is_above_the_outline_of_a_box_that_hides_overflow() {
    let children = [
        view("absolute inset-0 bg-[#00ff00]", &[]),
        view(&format!("h-[10pt] {RED} outline-[1pt] rounded"), &[]),
        view("absolute inset-0 bg-[#0000ff]", &[]),
    ];
    let class = format!("relative overflow-hidden {RED} outline-[2pt] outline-offset-[-2pt]");
    // The box is one fragment, or its content goes over two pages.
    for height in ["h-[20pt] rounded", "rounded"] {
        let mut children = children.to_vec();
        if height == "rounded" {
            children.push(text(&["x"; 8].join("\\n"), ""));
        }
        let list = paint(100.0, &[view(&format!("{class} {height}"), &children)]);
        let page = drawn(&list.pages[0]);
        let own = page
            .iter()
            .position(|item| matches!(item, Drawn::Ring([left, ..], 255) if *left == 0.0))
            .expect("the outline of the box");
        let kinds: Vec<_> = page[own - 1..own + 4]
            .iter()
            .map(|item| match item {
                Drawn::PopClip => "end",
                Drawn::Clip => "clip",
                Drawn::Ring(..) => "outline",
                Drawn::Rect(..) => "background",
                item => panic!("{item:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            ["end", "outline", "clip", "background", "background"],
            "{height}"
        );
    }
}

#[test]
fn corners_fit_a_line_inside_the_box() {
    for (offset, inset) in [(42, 40.0), (25, 23.0), (2, 0.0)] {
        let class = format!(
            "h-[100pt] w-[100pt] rounded-tr-[100pt] {RED} outline-[2pt] outline-offset-[-{offset}pt]"
        );
        let end = 100.0 - inset;
        let list = paint(200.0, &[view(&class, &[])]);
        let edges = outline_edges(&list.pages[0]);
        assert_eq!(edges, Some([inset, inset, end, end]), "{offset}");
    }
}

#[test]
fn hidden_overflow_clips_the_outlines_inside_but_not_its_own() {
    let inner = view(&format!("h-[10pt] {RED} outline-[2pt] rounded"), &[]);
    let class = format!("overflow-hidden h-[20pt] {RED} outline-[2pt] rounded");
    let list = paint(200.0, &[view(&class, &[inner]), text("After", "")]);
    let page = drawn(&list.pages[0]);
    assert!(
        matches!(
            &page[..],
            [
                Drawn::Clip,
                Drawn::Ring(..),
                Drawn::PopClip,
                Drawn::Text(_),
                Drawn::Ring(..)
            ]
        ),
        "{page:?}"
    );
}

#[test]
fn a_split_box_continues_its_outline_on_the_next_page() {
    let lines = ["Line"; 9].join("\\n");
    let class = format!("ml-[10pt] w-[50pt] {RED} outline-[2pt]");
    let list = paint(60.0, &[text(&lines, &class)]);
    let pages: Vec<_> = list.pages.iter().map(outline_edges).collect();
    // Three lines of 18 pt per page. The page cuts the line off at the
    // break, like a border.
    assert_eq!(
        pages,
        [
            Some([8.0, -2.0, 62.0, 60.0]),
            Some([8.0, 0.0, 62.0, 60.0]),
            Some([8.0, 0.0, 62.0, 56.0]),
        ]
    );
}

#[test]
fn table_parts_draw_their_outlines_over_the_neighbours() {
    let cell = |class: &str| {
        format!(
            r#"{{"t":"cell","className":"{class}","children":[{}]}}"#,
            text("Cell", "")
        )
    };
    let row = |class: &str, cells: &[String]| {
        format!(
            r#"{{"t":"row","className":"{class}","children":[{}]}}"#,
            cells.join(",")
        )
    };
    let outlined = format!("{RED} outline-[2pt] rounded");
    let green = "bg-[#00ff00]";
    let table = format!(
        r#"{{"t":"table","children":[{},{}]}}"#,
        row(&outlined, &[cell(&outlined), cell(green)]),
        row("", &[cell(green), cell(green)]),
    );
    let list = paint(200.0, &[table]);
    let page = drawn(&list.pages[0]);
    let last_fill = page
        .iter()
        .rposition(|item| matches!(item, Drawn::Rect(..)));
    let first_line = page.iter().position(|item| matches!(item, Drawn::Ring(..)));
    assert!(first_line > last_fill, "{page:?}");
    let lines = page.iter().filter(|item| matches!(item, Drawn::Ring(..)));
    assert_eq!(lines.count(), 2);
}

#[test]
fn outlines_of_content_headers_and_repeated_rows_are_artifacts() {
    let outlined = format!("{RED} outline-[2pt] rounded");
    let list = super::paint::prepared(&format!(
        r#"{{"v":1,"tagged":true,"meta":{{"lang":"en"}},"pages":[{{"size":{{"width":200,"height":100}},
            "header":{},"children":[{}]}}]}}"#,
        view(&outlined, &[text("Header", "")]),
        view(&outlined, &[text("Body", "")]),
    ));
    let page = &list.pages[0];
    let marks: Vec<Mark> = page
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item, DisplayItem::Path(_)))
        .filter_map(|(index, _)| page.marks.iter().rfind(|span| span.start <= index))
        .map(|span| span.mark)
        .collect();
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(matches!(marks[0], Mark::Artifact(kind) if kind != ArtifactKind::Layout));
    assert_eq!(marks[1], Mark::Artifact(ArtifactKind::Layout));
}
