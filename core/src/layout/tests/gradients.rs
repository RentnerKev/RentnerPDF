//! Gradients: where the line, circle or center of a background lies for the
//! size of its box, what its colors do there, and how pages, lines and
//! background colors take part. Pages are 200 pt wide.

use super::{lay_out, view};
use crate::display::{Affine, DisplayItem, DisplayList, Gradient, GradientKind, Stop, VectorPath};
use crate::geometry::Shape;

fn paint_with(properties: &str, height: f32, children: &[String]) -> DisplayList {
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":{height}}},{properties}"children":[{}]}}]}}"#,
        children.join(",")
    ))
    .display()
}

fn paint(children: &[String]) -> DisplayList {
    paint_with("", 200.0, children)
}

/// The gradients on a page.
fn gradients(list: &DisplayList, page: usize) -> Vec<&Gradient> {
    let items = list.pages[page].items.iter();
    items
        .filter_map(|item| match item {
            DisplayItem::Gradient(item) => Some(item.gradient.as_ref()),
            _ => None,
        })
        .collect()
}

/// A point of the unit coordinates on the page.
fn at(gradient: &Gradient, x: f32, y: f32) -> (f32, f32) {
    let Affine([a, b, c, d, e, f]) = gradient.transform;
    (a * x + c * y + e, b * x + d * y + f)
}

/// Left and top edge, width and height of a path.
fn edges(path: &VectorPath) -> [f32; 4] {
    let area = crate::output::vector_path(path)
        .expect("a path")
        .bounding_box();
    [area.x0, area.y0, area.width(), area.height()].map(|value| value as f32)
}

/// Offsets of a gradient's stops in percent.
fn offsets(gradient: &Gradient) -> Vec<f32> {
    let percent = |stop: &Stop| (stop.offset * 10_000.0).round() / 100.0;
    gradient.stops.iter().map(percent).collect()
}

#[track_caller]
fn assert_near(actual: &[f32], expected: &[f32]) {
    let is_near = actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| (actual - expected).abs() < 0.01);
    assert!(is_near, "{actual:?} != {expected:?}");
}

/// The gradient of the only box, 100 pt wide and 50 pt tall.
#[track_caller]
fn boxed(class: &str) -> Gradient {
    let list = paint(&[view(&format!("w-[100pt] h-[50pt] {class}"), &[])]);
    let found = gradients(&list, 0);
    assert_eq!(found.len(), 1, "`{class}` paints a gradient");
    found[0].clone()
}

/// `[x1, y1, x2, y2]` of a linear gradient, from the first to the last stop.
#[track_caller]
fn line(class: &str) -> [f32; 4] {
    let gradient = boxed(class);
    assert!(matches!(gradient.kind, GradientKind::Linear { .. }));
    let (start, end) = (at(&gradient, 0.0, 0.0), at(&gradient, 1.0, 0.0));
    [start.0, start.1, end.0, end.1]
}

/// The center and the radii of a radial gradient up to its last stop.
#[track_caller]
fn ellipse(class: &str) -> [f32; 4] {
    let gradient = boxed(class);
    assert!(matches!(gradient.kind, GradientKind::Radial { .. }));
    let (x, y) = at(&gradient, 0.0, 0.0);
    [
        x,
        y,
        at(&gradient, 1.0, 0.0).0 - x,
        at(&gradient, 0.0, 1.0).1 - y,
    ]
}

const RED_BLUE: &str = "from-[#f00] to-[#00f]";

#[test]
fn a_line_reaches_the_corners_of_its_box() {
    for (direction, expected) in [
        ("bg-linear-to-r", [0.0, 25.0, 100.0, 25.0]),
        ("bg-linear-to-t", [50.0, 50.0, 50.0, 0.0]),
        ("bg-linear-90", [0.0, 25.0, 100.0, 25.0]),
        ("bg-linear-180", [50.0, 0.0, 50.0, 50.0]),
        // Half of |100 sin 45°| + |50 cos 45°| to both sides of the center.
        ("bg-linear-45", [12.5, 62.5, 87.5, -12.5]),
        // The middle color runs through the other two corners.
        ("bg-linear-to-br", [30.0, -15.0, 70.0, 65.0]),
    ] {
        assert_near(&line(&format!("{direction} {RED_BLUE}")), &expected);
    }
}

#[test]
fn a_line_only_covers_its_stops() {
    assert_near(
        &line("bg-linear-to-r from-[#f00] from-25% to-[#00f] to-75%"),
        &[25.0, 25.0, 75.0, 25.0],
    );
    assert_near(
        &line("bg-linear-[90deg,#f00_-10pt,#00f_120pt]"),
        &[-10.0, 25.0, 120.0, 25.0],
    );
}

#[test]
fn stops_without_a_position_are_spaced_evenly_and_never_go_back() {
    let stops = |stops: &str| offsets(&boxed(&format!("bg-linear-[90deg,{stops}]")));
    assert_near(
        &stops("#f00,#0f0,#00f,#ff0_60%,#000"),
        &[0.0, 20.0, 40.0, 60.0, 100.0],
    );
    // The third stop is moved to the second: an edge from green to blue.
    let edge = boxed("bg-linear-[90deg,#f00,#0f0_50%,#00f_20%,#000]");
    assert_near(&offsets(&edge), &[0.0, 50.0, 50.0, 100.0]);
    assert_eq!(edge.stops[1].color, [0.0, 1.0, 0.0]);
    assert_eq!(edge.stops[2].color, [0.0, 0.0, 1.0]);
}

#[test]
fn stops_at_one_place_are_an_edge() {
    // The line goes on for at least 1/64 behind an edge at one of its ends, so that
    // the color there has a place.
    let class = "bg-linear-to-r from-[#f00] from-50% to-[#00f] to-50%";
    assert_near(&line(class), &[50.0 - 1.5625, 25.0, 50.0 + 1.5625, 25.0]);
    assert_near(&offsets(&boxed(class)), &[0.0, 50.0, 50.0, 100.0]);
    let class = "bg-linear-[90deg,#f00_36%,#0f0_36%,#00f]";
    assert_near(&line(class), &[36.0 - 1.5625, 25.0, 100.0, 25.0]);
    let class = "bg-radial-[circle_64pt,#f00,#0f0_50%,#00f_50%]";
    assert_near(&ellipse(class), &[50.0, 25.0, 33.0, 33.0]);
    let circle = boxed(class);
    let [.., edge, outside] = &*circle.stops else {
        panic!("a stop behind the edge");
    };
    assert_eq!((edge.color, edge.offset), ([0.0, 0.0, 1.0], 32.0 / 33.0));
    assert_eq!((outside.color, outside.offset), ([0.0, 0.0, 1.0], 1.0));
}

#[test]
fn ellipses_and_circles_reach_their_extent() {
    let root = std::f32::consts::SQRT_2;
    let corner = (50.0_f32 * 50.0 + 25.0 * 25.0).sqrt();
    for (shape, expected) in [
        ("bg-radial", [50.0, 25.0, 50.0 * root, 25.0 * root]),
        ("bg-radial-[closest-side]", [50.0, 25.0, 50.0, 25.0]),
        ("bg-radial-[circle]", [50.0, 25.0, corner, corner]),
        ("bg-radial-[circle_closest-side]", [50.0, 25.0, 25.0, 25.0]),
        (
            "bg-radial-[farthest-side_at_20%_40%]",
            [20.0, 20.0, 80.0, 30.0],
        ),
        (
            "bg-radial-[circle_farthest-side_at_10pt_40pt]",
            [10.0, 40.0, 90.0, 90.0],
        ),
        (
            "bg-radial-[closest-corner_at_20%_40%]",
            [20.0, 20.0, 20.0 * root, 20.0 * root],
        ),
        ("bg-radial-[30pt_at_right]", [100.0, 25.0, 30.0, 30.0]),
        ("bg-radial-[50%_20pt]", [50.0, 25.0, 50.0, 20.0]),
    ] {
        assert_near(&ellipse(&format!("{shape} {RED_BLUE}")), &expected);
    }
}

#[test]
fn a_circle_ends_at_its_last_stop_and_starts_in_its_center() {
    let class = "bg-radial-[circle_40pt] from-[#f00] to-[#00f]";
    assert_near(
        &ellipse(&format!("{class} to-50%")),
        &[50.0, 25.0, 20.0, 20.0],
    );
    // Half of the way from red to blue lies before the center.
    let gradient = boxed("bg-radial-[circle_40pt,#f00_-100%,#00f_100%]");
    assert_near(&offsets(&gradient), &[0.0, 100.0]);
    assert_near(&gradient.stops[0].color, &[0.5, 0.0, 0.5]);
}

#[test]
fn a_circle_without_a_size_shows_its_last_color() {
    let list = paint(&[view(
        &format!("w-[100pt] h-[50pt] bg-radial-[closest-side_at_left] {RED_BLUE}"),
        &[],
    )]);
    let [DisplayItem::Rect(rect)] = list.pages[0].items.as_slice() else {
        panic!("one rectangle");
    };
    assert_near(&[rect.fill.r, rect.fill.g, rect.fill.b], &[0.0, 0.0, 1.0]);
}

#[test]
fn a_conic_gradient_starts_at_its_angle() {
    for (class, start) in [
        ("bg-conic", (50.0, 24.0)),
        ("bg-conic-90", (51.0, 25.0)),
        ("bg-conic-[from_180deg_at_20%_40%]", (20.0, 21.0)),
    ] {
        let gradient = boxed(&format!("{class} {RED_BLUE}"));
        assert_eq!(gradient.kind, GradientKind::Conic);
        // One point from the center, where the first color is.
        let point = at(&gradient, 1.0, 0.0);
        assert_near(&[point.0, point.1], &[start.0, start.1]);
        // A quarter turn later, clockwise.
        let (x, y) = at(&gradient, 0.0, 0.0);
        let later = at(&gradient, 0.0, 1.0);
        assert_near(&[later.0 - x, later.1 - y], &[y - point.1, point.0 - x]);
    }
}

#[test]
fn a_conic_gradient_is_cut_to_one_turn() {
    let gradient = boxed("bg-conic-[from_0deg,#f00_-50%,#00f_150%]");
    assert_near(&offsets(&gradient), &[0.0, 100.0]);
    assert_near(&gradient.stops[0].color, &[0.75, 0.0, 0.25]);
    assert_near(&gradient.stops[1].color, &[0.25, 0.0, 0.75]);
}

#[test]
fn a_gradient_fills_the_padding_box_and_continues_below_the_borders() {
    let list = paint(&[view(
        &format!("w-[100pt] h-[50pt] border-[10pt] border-[#000]/50 bg-linear-to-r {RED_BLUE}"),
        &[],
    )]);
    let gradient = gradients(&list, 0)[0];
    let (start, end) = (at(gradient, 0.0, 0.0), at(gradient, 1.0, 0.0));
    assert_near(&[start.0, end.0], &[10.0, 90.0]);
    let Some(DisplayItem::Gradient(item)) = list.pages[0].items.first() else {
        panic!("the gradient comes first");
    };
    assert_near(&edges(&item.path), &[0.0, 0.0, 100.0, 50.0]);
}

/// What a page draws, one word per item.
fn drawn(list: &DisplayList) -> Vec<&'static str> {
    let items = list.pages[0].items.iter();
    items
        .map(|item| match item {
            DisplayItem::Rect(_) => "rect",
            DisplayItem::Path(_) => "path",
            DisplayItem::Gradient(_) => "gradient",
            DisplayItem::Glyphs(_) => "text",
            _ => "other",
        })
        .collect()
}

#[test]
fn the_background_color_shows_through_transparent_stops_only() {
    let class = "w-[100pt] h-[50pt] rounded-[10pt] bg-[#0f0] bg-linear-to-r";
    let opaque = paint(&[view(&format!("{class} {RED_BLUE}"), &[])]);
    assert_eq!(drawn(&opaque), ["gradient"]);
    let faded = paint(&[view(&format!("{class} from-[#f00] to-transparent"), &[])]);
    assert_eq!(drawn(&faded), ["path", "gradient"]);
    let last = gradients(&faded, 0)[0].stops.last().expect("stops");
    // Red fades out as red, not through gray.
    assert_eq!((last.color, last.opacity), ([1.0, 0.0, 0.0], 0.0));
}

#[test]
fn boxes_without_visible_colors_paint_nothing() {
    for class in [
        "bg-linear-to-r",
        "bg-linear-to-r from-transparent to-transparent",
        "bg-linear-to-r from-[#f00] to-[#00f] bg-none",
        "from-[#f00] to-[#00f]",
    ] {
        let list = paint(&[view(&format!("w-[100pt] h-[50pt] {class}"), &[])]);
        assert!(drawn(&list).is_empty(), "{class}");
    }
}

#[test]
fn a_split_box_has_one_gradient_over_all_pages() {
    let tall = view("h-[50pt] mb-[20pt]", &[]);
    let list = paint_with(
        "",
        100.0,
        &[view(&format!("bg-linear-to-b {RED_BLUE}"), &vec![tall; 4])],
    );
    assert!(list.pages.len() > 2);
    let mut top = 0.0;
    let mut whole = None;
    for (index, page) in list.pages.iter().enumerate() {
        let gradient = gradients(&list, index)[0];
        let start = at(gradient, 0.0, 0.0).1;
        assert_near(&[start], &[-top]);
        let length = at(gradient, 1.0, 0.0).1 - start;
        assert_near(&[length], &[*whole.get_or_insert(length)]);
        let Some(DisplayItem::Gradient(item)) = page.items.first() else {
            panic!("the gradient comes first");
        };
        let [.., height] = edges(&item.path);
        top += height;
    }
    assert_near(&[top], &[whole.expect("pages")]);
}

#[test]
fn a_page_has_its_gradient_on_every_sheet() {
    let list = paint_with(
        r##""className":"p-[20pt] bg-linear-to-b from-[#f00] to-[#00f]","##,
        100.0,
        &vec![view("h-[50pt]", &[]); 2],
    );
    assert_eq!(list.pages.len(), 2);
    for page in 0..2 {
        let gradient = gradients(&list, page)[0];
        let (start, end) = (at(gradient, 0.0, 0.0), at(gradient, 1.0, 0.0));
        assert_near(
            &[start.0, start.1, end.0, end.1],
            &[100.0, 0.0, 100.0, 100.0],
        );
    }
}

/// Left edge and width of the piece, and the line of its gradient.
fn pieces(list: &DisplayList) -> Vec<[f32; 4]> {
    let items = list.pages[0].items.iter();
    items
        .filter_map(|item| {
            let DisplayItem::Gradient(item) = item else {
                return None;
            };
            let [left, _, width, _] = edges(&item.path);
            let start = at(&item.gradient, 0.0, 0.0).0;
            let end = at(&item.gradient, 1.0, 0.0).0;
            Some([left, width, start, end - start])
        })
        .collect()
}

fn spans(paragraph: &str, text: &str) -> Vec<[f32; 4]> {
    let list = paint(&[format!(
        r#"{{"t":"text","className":"{paragraph}","text":["Text ",{{"t":"span","className":"bg-linear-to-r {RED_BLUE}","text":"{text}"}}]}}"#
    )]);
    pieces(&list)
}

#[test]
fn a_span_has_one_gradient_over_all_lines() {
    let words = "several words that take more than one line of the page and then some more of it";
    let pieces = spans("", words);
    assert!(pieces.len() > 1);
    let whole: f32 = pieces.iter().map(|[_, width, ..]| width).sum();
    let mut before = 0.0;
    for [left, width, start, length] in pieces {
        assert_near(&[start, length], &[left - before, whole]);
        before += width;
    }
}

#[test]
fn the_lines_of_a_span_from_right_to_left_join_on_the_left() {
    let words = "אחת שתיים שלוש ארבע חמש שש שבע שמונה תשע עשר אחת עשרה שתים עשרה שלוש עשרה";
    let list = paint(&[format!(
        r#"{{"t":"text","className":"rtl","text":[{{"t":"span","className":"bg-linear-to-r {RED_BLUE}","text":"{words}"}}]}}"#
    )]);
    let pieces = pieces(&list);
    assert!(pieces.len() > 1);
    let whole: f32 = pieces.iter().map(|[_, width, ..]| width).sum();
    let mut after = whole;
    for [left, width, start, length] in pieces {
        after -= width;
        assert_near(&[start, length], &[left - after, whole]);
    }
}
