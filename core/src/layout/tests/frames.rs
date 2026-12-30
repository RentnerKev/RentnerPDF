//! The frames of `debugLayout`: what is drawn around which box, and where.

use super::{lay_out, view};
use crate::display::{DisplayItem, DisplayPage, Segment, StrokedPath};

/// A page of 200 × 200 pt, with `fields` and `children`.
fn page(fields: &str, children: &str) -> String {
    format!(r#"{{"size":{{"width":200,"height":200}},{fields}"children":[{children}]}}"#)
}

fn pages(pages: &str) -> Vec<DisplayPage> {
    let json = format!(r#"{{"v":1,"debugLayout":true,"pages":[{pages}]}}"#);
    lay_out(&json).display().pages
}

/// A frame line: solid, dashed (margin) or dotted (content).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Solid,
    Dashed,
    Dotted,
}
use Line::{Dashed, Dotted, Solid};

fn kind(stroke: &StrokedPath) -> Line {
    match stroke.dash.as_ref().map(|(pattern, _)| pattern[0]) {
        None => Solid,
        Some(dash) if dash > 1.0 => Dashed,
        Some(_) => Dotted,
    }
}

/// Left, top, right and bottom of a line, on the edge of its box.
fn edges(stroke: &StrokedPath) -> [f32; 4] {
    let points = stroke
        .path
        .segments
        .iter()
        .filter_map(|segment| match *segment {
            Segment::MoveTo(x, y) | Segment::LineTo(x, y) => Some((x, y)),
            _ => None,
        });
    let mut edges = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in points {
        edges = [
            edges[0].min(x),
            edges[1].min(y),
            edges[2].max(x),
            edges[3].max(y),
        ];
    }
    let half = stroke.width / 2.0;
    // Where a box goes on on another page, the line ends at the edge.
    let [left, top, right, bottom] = edges;
    let round = |value: f32| (value * 100.0).round() / 100.0;
    let on_grid = |value: f32, outward: f32| {
        let moved = round(value + outward);
        if (moved * 2.0).fract() == 0.0 {
            moved
        } else {
            round(value)
        }
    };
    [
        round(left - half),
        on_grid(top, -half),
        round(right + half),
        on_grid(bottom, half),
    ]
}

fn strokes(page: &DisplayPage) -> impl Iterator<Item = &StrokedPath> {
    page.items.iter().filter_map(|item| match item {
        DisplayItem::Stroke(stroke) => Some(&**stroke),
        _ => None,
    })
}

fn lines(page: &DisplayPage) -> Vec<(Line, [f32; 4])> {
    strokes(page)
        .map(|stroke| (kind(stroke), edges(stroke)))
        .collect()
}

#[test]
fn margin_border_and_padding_have_a_line_each() {
    let child = view("m-[10pt] border-[2pt] p-[8pt] h-[60pt]", &[]);
    let drawn = pages(&page("", &child));
    assert_eq!(
        lines(&drawn[0]),
        [
            (Solid, [0.0, 0.0, 200.0, 200.0]),
            (Dashed, [0.0, 0.0, 200.0, 80.0]),
            (Dotted, [20.0, 20.0, 180.0, 60.0]),
            (Solid, [10.0, 10.0, 190.0, 70.0]),
        ]
    );
}

#[test]
fn a_page_shows_its_padding_on_every_page() {
    let fields =
        r#""className":"px-[20pt] pt-[30pt] pb-[10pt]","header":{"t":"text","text":"Header"},"#;
    let children = [view("h-[100pt]", &[]), view("h-[100pt]", &[])].join(",");
    let drawn = pages(&page(fields, &children));
    assert_eq!(drawn.len(), 2);
    for page in &drawn {
        let lines = lines(page);
        assert!(
            lines.contains(&(Dotted, [20.0, 30.0, 180.0, 190.0])),
            "{lines:?}"
        );
        assert!(
            lines.contains(&(Solid, [0.0, 0.0, 200.0, 200.0])),
            "{lines:?}"
        );
        // The page, its header text and one of the boxes.
        let solid = lines.iter().filter(|(line, _)| *line == Solid).count();
        assert_eq!(solid, 3, "{lines:?}");
    }
}

#[test]
fn mirrored_margins_move_the_padding() {
    let fields = r#""mirrorMargins":true,"className":"pl-[30pt] pr-[10pt]","#;
    let children = [view("h-[150pt]", &[]), view("h-[150pt]", &[])].join(",");
    let drawn = pages(&page(fields, &children));
    assert!(lines(&drawn[0]).contains(&(Dotted, [30.0, 0.0, 190.0, 200.0])));
    assert!(lines(&drawn[1]).contains(&(Dotted, [10.0, 0.0, 170.0, 200.0])));
}

#[test]
fn a_box_over_two_pages_is_open_where_it_goes_on() {
    let rows = [view("h-[150pt]", &[]), view("h-[100pt]", &[])];
    let drawn = pages(&page("", &view("m-[10pt] p-[10pt]", &rows)));
    let first = lines(&drawn[0]);
    assert!(
        first.contains(&(Dashed, [0.0, 0.0, 200.0, 200.0])),
        "{first:?}"
    );
    assert!(
        first.contains(&(Dotted, [20.0, 20.0, 180.0, 200.0])),
        "{first:?}"
    );
    let second = lines(&drawn[1]);
    assert!(
        second.contains(&(Dashed, [0.0, 0.0, 200.0, 120.0])),
        "{second:?}"
    );
    assert!(
        second.contains(&(Dotted, [20.0, 0.0, 180.0, 100.0])),
        "{second:?}"
    );
    // The lines along the box itself end at the page break.
    let is_closed = |page: &DisplayPage| {
        let own = strokes(page).filter(|stroke| kind(stroke) == Dashed);
        own.map(|stroke| stroke.path.segments.len())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (is_closed(&drawn[0]), is_closed(&drawn[1])),
        (vec![4], vec![4])
    );
}

#[test]
fn each_column_has_a_line() {
    let rows = [view("h-[40pt]", &[]), view("h-[40pt]", &[])];
    let drawn = pages(&page("", &view("columns-2 gap-[20pt] p-[10pt]", &rows)));
    let dotted: Vec<_> = lines(&drawn[0])
        .into_iter()
        .filter(|(line, _)| *line == Dotted)
        .collect();
    assert_eq!(
        dotted,
        [
            (Dotted, [10.0, 10.0, 90.0, 50.0]),
            (Dotted, [110.0, 10.0, 190.0, 50.0]),
        ]
    );
}

#[test]
fn tables_show_their_rows_and_cells() {
    let cell = |text: &str| {
        format!(r#"{{"t":"cell","className":"p-0","children":[{{"t":"text","text":"{text}"}}]}}"#)
    };
    let row = format!(r#"{{"t":"row","children":[{},{}]}}"#, cell("a"), cell("b"));
    let table = format!(r#"{{"t":"table","children":[{row},{row}]}}"#);
    // Once as rows that can break and once in a box that is painted whole.
    let whole = view("break-inside-avoid", std::slice::from_ref(&table));
    let count = |children: &str| lines(&pages(&page("", children))[0]).len();
    // The page, the table, two rows, four cells and four texts.
    assert_eq!(count(&table), 12);
    assert_eq!(count(&whole), 13);
}

#[test]
fn frames_are_above_everything_and_turn_with_their_box() {
    let inner = view("absolute h-[20pt] w-[40pt] left-0 top-0 bg-red-500", &[]);
    let children = view(
        "relative h-[50pt] overflow-hidden opacity-50 rotate-90",
        &[inner, r#"{"t":"text","text":"Text"}"#.to_owned()],
    );
    let drawn = pages(&page(r#""className":"opacity-50","#, &children));
    let items = &drawn[0].items;
    let last_content = items
        .iter()
        .rposition(|item| matches!(item, DisplayItem::Glyphs(_) | DisplayItem::PopOpacity))
        .expect("content");
    let first_frame = items
        .iter()
        .position(|item| matches!(item, DisplayItem::Stroke(_)))
        .expect("frames");
    assert!(first_frame > last_content);
    // The box, the box in it and its text are turned, one by one.
    let count =
        |is: fn(&DisplayItem) -> bool| items[first_frame..].iter().filter(|item| is(item)).count();
    assert_eq!(
        count(|item| matches!(item, DisplayItem::PushTransform(_))),
        3
    );
    assert_eq!(count(|item| matches!(item, DisplayItem::PopTransform)), 3);
    assert_eq!(count(|item| matches!(item, DisplayItem::PushClip(_))), 0);
}

#[test]
fn the_frames_of_a_header_come_last_too() {
    let cover = view("absolute inset-0 bg-white", &[]);
    for header in [
        r#"{"t":"text","text":"Header"}"#,
        r#"{"t":"text","text":[{"t":"pageNumber"}]}"#,
    ] {
        let fields = format!(r#""className":"opacity-50","header":{header},"#);
        let drawn = pages(&page(&fields, &cover));
        let items = &drawn[0].items;
        let faded = items
            .iter()
            .position(|item| matches!(item, DisplayItem::PopOpacity))
            .expect("a faded page");
        let stroke = |item: &DisplayItem| matches!(item, DisplayItem::Stroke(_));
        assert!(!items[..faded].iter().any(stroke), "{header}");
        // The page, the text of the header and the box.
        let solid = lines(&drawn[0]).into_iter().filter(|line| line.0 == Solid);
        assert_eq!(solid.count(), 3, "{header}");
    }
}

#[test]
fn a_margin_that_a_page_break_drops_has_no_area() {
    let boxed = view("mt-[20pt] mb-[30pt] h-[100pt]", &[]);
    let children = [boxed.as_str(); 2].join(",");
    let drawn = pages(&page(r#""className":"p-[20pt]","#, &children));
    // The first page keeps the space above, and the second one drops it.
    assert_eq!(margins(&drawn[0]), [[20.0, 20.0, 180.0, 170.0]]);
    assert_eq!(margins(&drawn[1]), [[20.0, 20.0, 180.0, 150.0]]);
    // So it is below, where the page ends.
    let tall = view("mb-[30pt] h-[150pt]", &[]);
    let drawn = pages(&page(r#""className":"p-[20pt]","#, &tall));
    assert_eq!(margins(&drawn[0]), [[20.0, 20.0, 180.0, 180.0]]);
}

fn margins(page: &DisplayPage) -> Vec<[f32; 4]> {
    let dashed = lines(page).into_iter().filter(|line| line.0 == Dashed);
    dashed.map(|(_, edges)| edges).collect()
}

#[test]
fn a_margin_that_a_column_break_drops_has_no_area() {
    let drawn = |second: &str| {
        let children = [view("mb-[6pt] h-[20pt]", &[]), view(second, &[])];
        let columns = view("columns-2 gap-[20pt] p-[10pt]", &children);
        margins(&pages(&page("", &columns))[0])
    };
    // The second box is at the top of the second column, without its margin,
    // and the columns end where the first box does.
    assert!(drawn("mt-[4pt] h-[20pt]").is_empty());
    // A break that is asked for keeps the space below it.
    assert_eq!(
        drawn("mt-[4pt] h-[20pt] break-before-column"),
        [[10.0, 10.0, 90.0, 34.0], [110.0, 10.0, 190.0, 34.0]]
    );
}

#[test]
fn a_positioned_box_has_all_of_its_margin() {
    let child = view(
        "absolute top-[-10pt] left-0 m-[10pt] w-[20pt] h-[20pt]",
        &[],
    );
    for parent in [
        "relative",
        "relative h-[50pt]",
        "relative columns-2 h-[50pt]",
    ] {
        let boxed = view(parent, std::slice::from_ref(&child));
        let drawn = pages(&page(r#""className":"p-[20pt]","#, &boxed));
        assert_eq!(margins(&drawn[0]), [[20.0, 10.0, 60.0, 50.0]], "{parent}");
    }
}

#[test]
fn hidden_boxes_have_no_frame_and_invisible_ones_do() {
    let count = |class: &str| lines(&pages(&page("", &view(class, &[])))[0]).len();
    assert_eq!(count("h-4"), 2);
    assert_eq!(count("h-4 invisible"), 2);
    assert_eq!(count("h-4 opacity-0"), 2);
    assert_eq!(count("h-4 hidden"), 1);
    // Scaled to nothing, there is no place for a frame.
    assert_eq!(count("h-4 scale-0"), 1);
}
