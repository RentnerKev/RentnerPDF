//! How wide pictures make the boxes around them: one whose width or maximum
//! width is a percentage counts as zero wide for their smallest width. The
//! values are those of Chromium, with points instead of pixels.

use super::{Laid, try_lay_out_with_assets, view};
use crate::limits::Limits;

/// 400 × 300 pixels, 300 × 225 points.
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"/>"#;
/// 32 × 24 pixels, so of the same ratio.
const PHOTO: &[u8] = include_bytes!("../../../../fixtures/images/photo.jpg");

const HEIGHT: &str = "h-[60pt]";

fn svg(class: &str) -> String {
    format!(r#"{{"t":"svg","asset":0,"className":"{class}"}}"#)
}

fn lay_out(content: &str, asset: &[u8]) -> Laid {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":600,"height":600}},"children":[{content}]}}]}}"#
    );
    try_lay_out_with_assets(&json, vec![asset.to_vec()], &Limits::default()).expect("layout")
}

/// The width of the box at `path` below the first box of the page.
fn width(laid: &Laid, path: &[usize]) -> f32 {
    let mut full = "pages[0].children[0]".to_owned();
    for index in path {
        full.push_str(&format!(".children[{index}]"));
    }
    let width = laid.tree.node(laid.node(&full)).layout.size.width;
    (width * 100.0).round() / 100.0
}

/// The widths of the boxes at `paths` around and next to an SVG.
fn widths<const N: usize>(content: &str, paths: [&[usize]; N]) -> [f32; N] {
    let laid = lay_out(content, SVG.as_bytes());
    paths.map(|path| width(&laid, path))
}

#[test]
fn pictures_with_a_height_do_not_widen_flex_columns() {
    for (class, column, picture) in [
        ("w-full h-[170px]", 151.25, 151.25),
        ("h-[170px]", 151.25, 151.25),
        ("w-1/2 h-[170px]", 151.25, 75.63),
        ("w-full", 151.25, 151.25),
        ("max-w-none h-[170px]", 170.0, 170.0),
    ] {
        for (kind, asset) in [("svg", SVG.as_bytes()), ("image", PHOTO)] {
            let picture_node =
                format!(r#"{{"t":"{kind}","asset":0,"alt":"","className":"{class}"}}"#);
            let columns = vec![view("flex-1", &[picture_node]); 3];
            let laid = lay_out(&view("flex w-[643px] gap-[19px]", &columns), asset);
            for index in 0..3 {
                let actual = [width(&laid, &[index]), width(&laid, &[index, 0])];
                assert_eq!(actual, [column, picture], "{kind} {class}");
            }
        }
    }
}

#[test]
fn nested_columns_share_the_width_of_theirs() {
    let column = view("flex-1", &[svg(HEIGHT)]);
    let inner = view("flex", &[column.clone(), column]);
    let row = view(
        "flex w-[100pt]",
        &[view("flex-1", &[inner]), view("flex-1", &[])],
    );
    assert_eq!(
        widths(&row, [&[0], &[0, 0, 0], &[0, 0, 1, 0], &[1]]),
        [50.0, 25.0, 25.0, 50.0]
    );
}

#[test]
fn only_a_minimum_and_the_edges_count_for_the_smallest_width() {
    for (class, expected) in [
        ("", 0.0),
        ("min-w-[30pt]", 30.0),
        ("min-w-1/2", 0.0),
        ("max-w-1/2", 0.0),
        ("p-[4pt]", 8.0),
        ("aspect-square", 0.0),
        ("w-[40pt]", 0.0),
        ("w-max", 0.0),
        ("w-min", 0.0),
        ("w-[40pt] min-h-fit", 0.0),
        ("w-[40pt] max-h-fit", 0.0),
        ("min-w-fit", 80.0),
        // No percentage: the picture is as wide as it can get.
        ("max-w-none", 80.0),
        ("max-w-[50pt]", 50.0),
        ("w-[40pt] max-w-none", 40.0),
        ("w-full max-w-none", 0.0),
    ] {
        let narrow = view("w-min", &[svg(&format!("{HEIGHT} {class}"))]);
        let content = view("w-[100pt]", &[narrow]);
        assert_eq!(widths(&content, [&[0]]), [expected], "{class}");
    }
}

#[test]
fn grid_tracks_fit_pictures_like_browsers() {
    for (tracks, class, expected) in [
        ("auto_30pt", "w-full", [70.0, 30.0]),
        ("auto_30pt", "", [70.0, 30.0]),
        ("auto_30pt", "w-1/2", [35.0, 30.0]),
        ("min-content_1fr", "w-full", [0.0, 100.0]),
        ("min-content_1fr", "", [0.0, 100.0]),
        ("max-content_1fr", "w-full", [80.0, 20.0]),
        ("max-content_1fr", "w-1/2", [40.0, 20.0]),
        ("1fr_1fr", "", [50.0, 50.0]),
        ("auto_auto", "w-full", [90.0, 10.0]),
    ] {
        let picture = svg(&format!("{HEIGHT} {class}"));
        let grid = |picture| {
            let class = format!("grid w-[100pt] grid-cols-[{tracks}]");
            view(&class, &[picture, view("", &[])])
        };
        // As an item of the grid, and in a box that is one.
        let direct = widths(&grid(picture.clone()), [&[0], &[1]]);
        assert_eq!(direct, expected, "{tracks} {class}");
        let inside = widths(&grid(view("", &[picture])), [&[0, 0], &[1]]);
        assert_eq!(inside, expected, "{tracks} {class} in a box");
    }
}

/// Only items of the grid itself: in a box, a track can shrink them.
#[test]
fn grid_tracks_keep_pictures_with_their_whole_width() {
    for (tracks, class, expected) in [
        ("min-content_1fr", "", [80.0, 20.0]),
        ("auto_30pt", "", [80.0, 30.0]),
        ("1fr_1fr", "", [80.0, 20.0]),
        ("min-content_1fr", "max-w-[50pt]", [50.0, 50.0]),
        ("min-content_1fr", "min-w-[30pt]", [80.0, 20.0]),
    ] {
        let picture = svg(&format!("{HEIGHT} w-max {class}"));
        let grid = view(
            &format!("grid w-[100pt] grid-cols-[{tracks}]"),
            &[picture, view("", &[])],
        );
        let actual = widths(&grid, [&[0], &[1]]);
        assert_eq!(actual, expected, "{tracks} {class}");
    }
    let boxed = view("", &[svg(&format!("{HEIGHT} w-max"))]);
    let grid = view("grid grid-cols-[min-content]", &[boxed]);
    assert_eq!(widths(&grid, [&[0, 0]]), [0.0]);
}

#[test]
fn pictures_leave_other_table_columns_their_width() {
    for (class, expected) in [
        ("w-full", [50.0, 50.0]),
        ("", [50.0, 50.0]),
        ("max-w-none", [80.0, 50.0]),
    ] {
        let cell = |content: String| format!(r#"{{"t":"cell","children":[{content}]}}"#);
        let cells = [
            cell(svg(&format!("{HEIGHT} {class}"))),
            cell(view("w-[50pt] h-[5pt]", &[])),
        ];
        let table = format!(
            r#"{{"t":"table","columns":[{{}},{{}}],"children":[{{"t":"row","children":[{}]}}]}}"#,
            cells.join(",")
        );
        assert_eq!(
            widths(&view("w-[100pt]", &[table]), [&[0, 0, 0, 0], &[0, 0, 1, 0]]),
            expected,
            "{class}"
        );
    }
}

#[test]
fn pictures_keep_their_size_where_nothing_shrinks() {
    let block = view(
        "w-[200pt]",
        &[
            svg(HEIGHT),
            svg("w-min"),
            svg("w-min h-[30pt]"),
            svg("w-max h-[30pt]"),
        ],
    );
    assert_eq!(
        widths(&block, [&[0], &[1], &[2], &[3]]),
        [80.0, 200.0, 40.0, 40.0]
    );
    // An item of a flex row with a height does not get narrower than its
    // ratio makes it.
    let row = view("flex w-[100pt]", &[svg("h-[60pt] w-full"), svg(HEIGHT)]);
    assert_eq!(widths(&row, [&[0], &[1]]), [80.0, 80.0]);
}
