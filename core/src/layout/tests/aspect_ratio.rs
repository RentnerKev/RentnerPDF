//! `aspect-*`: the ratio gives the size a box leaves automatic, in every
//! layout mode. Text is 12 pt on lines of 18 pt; pages are 200 pt wide.

use super::{Laid, assert_close, try_lay_out_with_assets, view};
use crate::layout::flow::Mode;
use crate::limits::Limits;

const PATH: &str = "pages[0].children[0]";
const CHILD: &str = "pages[0].children[0].children[0]";

pub(super) fn page(child: &str) -> Laid {
    page_of(400.0, child)
}

pub(super) fn page_of(height: f32, child: &str) -> Laid {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":{height}}},"children":[{child}]}}]}}"#
    );
    let assets = if child.contains(r#""asset""#) {
        let picture = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"/>"#;
        vec![picture.as_bytes().to_vec()]
    } else {
        Vec::new()
    };
    try_lay_out_with_assets(&json, assets, &Limits::default())
        .unwrap_or_else(|error| panic!("layout failed: {error}"))
}

pub(super) fn text(lines: usize, class: &str) -> String {
    let text = vec!["Line"; lines].join("\\n");
    format!(r#"{{"t":"text","text":"{text}","className":"{class}"}}"#)
}

/// An SVG of 80 × 40 px, 60 × 30 pt.
pub(super) fn picture(class: &str) -> String {
    format!(r#"{{"t":"svg","asset":0,"className":"{class}"}}"#)
}

pub(super) fn size(laid: &Laid, path: &str) -> (f32, f32) {
    let size = laid.tree.node(laid.node(path)).layout.size;
    (size.width, size.height)
}

#[track_caller]
fn assert_size(laid: &Laid, path: &str, (width, height): (f32, f32)) {
    let actual = size(laid, path);
    assert!(
        (actual.0 - width).abs() < 0.01 && (actual.1 - height).abs() < 0.01,
        "expected {width} x {height}, got {} x {}",
        actual.0,
        actual.1
    );
}

#[track_caller]
fn assert_block(class: &str, children: &[String], expected: (f32, f32)) {
    assert_size(&page(&view(class, children)), PATH, expected);
}

#[test]
fn one_known_side_gives_the_other() {
    // The width: given, a share of the page, or all of it.
    assert_block("aspect-square w-20", &[], (60.0, 60.0));
    assert_block("aspect-video w-1/2", &[], (100.0, 56.25));
    assert_block("aspect-video", &[], (200.0, 112.5));
    // The height.
    assert_block("aspect-3/2 h-20", &[], (90.0, 60.0));
    assert_block("aspect-[4/3] h-[30pt]", &[], (40.0, 30.0));
    // Both sides are known, so there is nothing to work out.
    assert_block("aspect-square h-10 w-20", &[], (60.0, 30.0));
}

#[test]
fn degenerate_and_automatic_ratios_change_nothing() {
    for class in ["aspect-auto", "aspect-0/1", "aspect-1/0", "aspect-[0]"] {
        assert_block(&format!("{class} w-20"), &[text(1, "")], (60.0, 18.0));
        assert_block(&format!("{class} h-20"), &[text(1, "")], (200.0, 60.0));
    }
    assert_block("aspect-square aspect-auto w-20", &[], (60.0, 0.0));
}

#[test]
fn padding_and_borders_are_part_of_the_ratio() {
    assert_block("aspect-square w-20 border-4 p-2", &[], (60.0, 60.0));
    // A box is never smaller than its edges.
    assert_block("aspect-[10] w-20 p-4", &[], (60.0, 24.0));
}

#[test]
fn minimum_and_maximum_sizes_win_over_the_ratio() {
    assert_block("aspect-square w-20 max-h-10", &[], (60.0, 30.0));
    assert_block("aspect-square w-20 min-h-40", &[], (60.0, 120.0));
    // An automatic width follows the limits of the height instead.
    assert_block("aspect-square max-h-20", &[], (60.0, 60.0));
    assert_block("aspect-video max-h-[90pt]", &[], (160.0, 90.0));
    assert_block("aspect-square h-40 max-w-20", &[], (60.0, 120.0));
    assert_block("aspect-square h-10 min-w-20", &[], (60.0, 30.0));
}

#[test]
fn content_makes_a_box_larger_than_its_ratio() {
    let long = [text(5, "")];
    assert_block("aspect-square w-20", &long, (60.0, 90.0));
    // Its own minimum or hidden overflow keeps the ratio.
    assert_block("aspect-square w-20 min-h-0", &long, (60.0, 60.0));
    assert_block("aspect-square w-20 overflow-hidden", &long, (60.0, 60.0));
    assert_block("aspect-square w-20", &[text(1, "")], (60.0, 60.0));
    // The same for the width that comes from the height.
    let wide = [view("w-40", &[])];
    assert_block("aspect-square h-20", &wide, (120.0, 60.0));
    assert_block("aspect-square h-20 min-w-0", &wide, (60.0, 60.0));
    // Flex columns, grids and texts grow like blocks.
    assert_block("flex flex-col aspect-square w-20", &long, (60.0, 90.0));
    assert_block("flex aspect-square w-20", &long, (60.0, 90.0));
    assert_block("grid aspect-square w-20", &long, (60.0, 90.0));
    let laid = page(&text(5, "aspect-square w-20"));
    assert_size(&laid, PATH, (60.0, 90.0));
    let laid = page(&text(2, "aspect-square w-20"));
    assert_size(&laid, PATH, (60.0, 60.0));
}

#[test]
fn children_take_percentages_of_the_height_from_the_ratio() {
    let half = [view("h-1/2", &[])];
    let laid = page(&view("aspect-square w-20", &half));
    assert_size(&laid, CHILD, (60.0, 30.0));
    let laid = page(&view("aspect-square h-20", &[view("h-full w-1/2", &[])]));
    assert_size(&laid, CHILD, (30.0, 60.0));
    let laid = page(&view("grid aspect-square w-20", &[view("", &[])]));
    assert_size(&laid, CHILD, (60.0, 60.0));
}

#[test]
fn flex_rows_take_the_width_from_the_height() {
    let laid = page(&view(
        "flex items-start",
        &[
            view("aspect-square h-10", &[]),
            view("aspect-square w-20", &[]),
        ],
    ));
    assert_size(&laid, CHILD, (30.0, 30.0));
    assert_size(&laid, "pages[0].children[0].children[1]", (60.0, 60.0));
    // An item stretched to a known height is as wide as its ratio says.
    let laid = page(&view("flex h-20", &[view("aspect-video", &[])]));
    assert_size(&laid, CHILD, (60.0 * 16.0 / 9.0, 60.0));
    // Growing changes the height with the width.
    let laid = page(&view(
        "flex items-start",
        &[
            view("aspect-[2] flex-1", &[]),
            view("aspect-[2] flex-1", &[]),
        ],
    ));
    assert_size(&laid, CHILD, (100.0, 50.0));
    // Stretching sets both sides, as in browsers.
    let laid = page(&view(
        "flex",
        &[view("aspect-square w-10", &[]), view("h-20 w-10", &[])],
    ));
    assert_size(&laid, CHILD, (30.0, 60.0));
    // An item does not shrink below its ratio, unless it may be narrower.
    for (class, width) in [("", 120.0), ("min-w-0", 60.0), ("overflow-hidden", 60.0)] {
        let class = format!("aspect-square h-40 {class}");
        let laid = page(&view(
            "flex w-40 items-start",
            &[view(&class, &[]), view("w-20 shrink-0", &[])],
        ));
        assert_size(&laid, CHILD, (width, 120.0));
    }
}

#[test]
fn flex_columns_take_the_height_from_the_width() {
    let laid = page(&view("flex flex-col w-40", &[view("aspect-video", &[])]));
    assert_size(&laid, CHILD, (120.0, 67.5));
    let laid = page(&view(
        "flex flex-col items-start",
        &[
            view("aspect-square w-20", &[]),
            view("aspect-square h-10", &[]),
        ],
    ));
    assert_size(&laid, CHILD, (60.0, 60.0));
    assert_size(&laid, "pages[0].children[0].children[1]", (30.0, 30.0));
    // In a column that is too short, items keep their ratio as well.
    for (class, height) in [("", 60.0), ("min-h-0", 30.0)] {
        let laid = page(&view(
            "flex flex-col w-20 h-20",
            &[
                view(&format!("aspect-square {class}"), &[text(1, "")]),
                view("h-10 shrink-0", &[]),
            ],
        ));
        assert_size(&laid, CHILD, (60.0, height));
    }
}

#[test]
fn limits_of_flex_items_apply_through_the_ratio() {
    let item = |parent: &str, class: &str| {
        let class = format!("aspect-square {class}");
        size(&page(&view(parent, &[view(&class, &[text(1, "")])])), CHILD)
    };
    for (parent, class, expected) in [
        // The width a column stretches an item to counts within its limits.
        ("flex flex-col", "max-w-[70pt]", (70.0, 70.0)),
        ("flex flex-col h-20", "max-w-[70pt]", (70.0, 70.0)),
        // A height limit narrows an item below its content.
        ("flex flex-col items-start", "max-h-[10pt]", (10.0, 10.0)),
        ("flex items-start", "max-h-[10pt]", (10.0, 10.0)),
        ("flex", "max-h-[10pt]", (10.0, 10.0)),
        // A width of its own does not follow the height of the line.
        ("flex flex-col h-40 items-start", "flex-1", (120.0, 120.0)),
        (
            "flex flex-col h-40 items-start",
            "flex-1 w-10",
            (30.0, 120.0),
        ),
    ] {
        let actual = item(parent, class);
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{parent} | {class}: {actual:?}"
        );
    }
    let (width, height) = item("flex flex-col", "max-w-fit");
    assert!(width < 60.0);
    assert_close(width, height);
}

/// The sizes are those of Chromium and Firefox. Six words of 18 × 10 pt need
/// 20 pt in the column and 60 pt in a box of 30 pt.
#[test]
fn width_limits_of_column_items_limit_the_height_of_the_content() {
    let words = |count| vec![view("w-[18pt] h-[10pt] shrink-0", &[]); count];
    let item = |parent: &str, class: &str, count: usize| {
        let class = format!("flex flex-wrap {class}");
        size(&page(&view(parent, &[view(&class, &words(count))])), CHILD)
    };
    for own in ["", "self-start", "w-fit"] {
        for (class, count, expected) in [
            ("aspect-square max-w-[48pt]", 14, (48.0, 48.0)),
            ("aspect-[2/1] max-w-[48pt]", 6, (48.0, 24.0)),
            ("aspect-square max-w-1/2", 6, (30.0, 30.0)),
            ("aspect-[2/1] max-w-fit", 14, (60.0, 30.0)),
            // Content that fits, and a limit that is wide enough.
            ("aspect-square max-w-[48pt]", 6, (48.0, 48.0)),
            ("aspect-[1/2] max-w-[48pt]", 14, (48.0, 96.0)),
        ] {
            let actual = item("flex flex-col w-[60pt]", &format!("{class} {own}"), count);
            assert!(
                (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
                "{class} {own}, {count} words: {actual:?}"
            );
        }
    }
    for (parent, class, expected) in [
        // Without a limit, the content makes the item taller.
        ("flex flex-col w-[60pt]", "w-[30pt]", (30.0, 60.0)),
        // A width of its own stays, and only the height follows the limit.
        (
            "flex flex-col w-[60pt]",
            "w-[30pt] max-w-[48pt]",
            (30.0, 48.0),
        ),
        (
            "flex flex-col w-[60pt]",
            "w-[30pt] min-w-[50pt]",
            (50.0, 50.0),
        ),
        (
            "flex flex-col w-[60pt] h-[20pt]",
            "w-[30pt] max-w-[48pt]",
            (30.0, 48.0),
        ),
        ("flex flex-col w-[60pt]", "w-[30pt] min-h-0", (30.0, 30.0)),
        // Only the main axis of the item has this minimum.
        (
            "flex w-[60pt] items-start",
            "w-[30pt] max-w-[48pt]",
            (30.0, 60.0),
        ),
        ("w-[60pt]", "w-[30pt] max-w-[48pt]", (30.0, 60.0)),
    ] {
        let actual = item(parent, &format!("aspect-square {class}"), 6);
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{parent} | {class}: {actual:?}"
        );
    }
}

/// `min-h-fit` and `max-h-fit` are the height from the ratio, as in Chromium.
#[test]
fn height_limits_from_the_content_follow_the_ratio() {
    let words = |count| vec![view("w-[18pt] h-[10pt] shrink-0", &[]); count];
    for parent in ["", "flex items-start", "flex flex-col", "grid"] {
        for (class, count, expected) in [
            ("w-[30pt] aspect-square max-h-fit", 2, (30.0, 30.0)),
            ("w-[30pt] aspect-square max-h-fit", 6, (30.0, 30.0)),
            ("w-[30pt] aspect-square min-h-fit", 6, (30.0, 30.0)),
            ("w-[30pt] aspect-square h-[10pt] min-h-fit", 6, (30.0, 30.0)),
            ("w-[30pt] aspect-square h-[90pt] max-h-min", 6, (30.0, 30.0)),
            ("w-fit aspect-square max-h-fit", 2, (36.0, 36.0)),
            ("w-fit aspect-[2/1] max-w-[48pt] max-h-max", 6, (48.0, 24.0)),
            // As the height itself, the content still makes the box taller.
            ("w-[30pt] aspect-square h-fit", 6, (30.0, 60.0)),
        ] {
            let class = format!("flex flex-wrap {class}");
            let parent = format!("{parent} w-[60pt]");
            let actual = size(&page(&view(&parent, &[view(&class, &words(count))])), CHILD);
            assert!(
                (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
                "{parent} | {class}, {count} words: {actual:?}"
            );
        }
    }
}

/// The width that such a limit starts from is not the one that follows from
/// the height of the item. The sizes are those of Chromium and Firefox.
#[test]
fn height_limits_from_the_content_ignore_the_height_of_a_column_item() {
    let words = |count| vec![view("w-[18pt] h-[10pt] shrink-0", &[]); count];
    let column = "flex flex-col w-[60pt] h-[40pt]";
    let wrap = "flex flex-col flex-wrap content-start w-[60pt] h-[150pt]";
    for (parent, class, count, expected) in [
        // Two words are 36 wide, so 36 is the least height.
        (column, "self-start h-[60pt] min-h-fit", 2, (40.0, 40.0)),
        (column, "w-fit h-[60pt] min-h-fit", 2, (40.0, 40.0)),
        (column, "max-w-fit h-[60pt] min-h-fit", 2, (40.0, 40.0)),
        (column, "self-start h-[60pt] min-h-fit", 6, (60.0, 60.0)),
        // An item of a column that wraps is as wide as its content.
        (wrap, "", 2, (36.0, 36.0)),
        (wrap, "max-h-fit", 2, (36.0, 36.0)),
        (wrap, "min-w-[50pt]", 2, (50.0, 50.0)),
        (wrap, "max-w-[48pt]", 6, (48.0, 48.0)),
    ] {
        let item = view(
            &format!("flex flex-wrap aspect-square {class}"),
            &words(count),
        );
        let actual = size(&page(&view(parent, &[item])), CHILD);
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{parent} | {class}, {count} words: {actual:?}"
        );
    }
}

/// Items of a column that wraps stretch after their height is known. The
/// sizes are those of Chromium, and of Firefox except for `h-[10pt]`, where
/// it ignores the content.
#[test]
fn stretching_in_a_column_that_wraps_keeps_the_height_of_an_item() {
    let words = vec![view("w-[18pt] h-[10pt] shrink-0", &[]); 2];
    for (class, expected) in [
        ("", [60.0, 36.0]),
        ("min-h-fit", [60.0, 36.0]),
        ("max-h-fit", [60.0, 36.0]),
        ("h-fit", [60.0, 36.0]),
        ("min-h-fit h-[10pt]", [60.0, 36.0]),
        ("min-h-[45pt]", [60.0, 45.0]),
        ("min-h-fit max-w-[50pt]", [50.0, 36.0]),
    ] {
        let item = view(&format!("flex flex-wrap aspect-square {class}"), &words);
        let next = view("w-[10pt] h-[5pt]", &[]);
        let page = page(&view("flex flex-col flex-wrap w-[60pt]", &[item, next]));
        let (width, height) = size(&page, CHILD);
        assert_eq!([width, height], expected, "{class}");
        // The next item starts below it.
        let column = size(&page, "pages[0].children[0]");
        assert_eq!(column.1, height + 5.0, "{class}");
    }
}

/// The height of an item is within its limits once it is placed, also if its
/// content makes it wider. The sizes are those of Chromium and Firefox.
#[test]
fn a_placed_column_item_keeps_the_height_of_its_limits() {
    let wrap = "flex flex-col flex-wrap w-[200pt] h-[90pt]";
    let wide = [view("w-[50pt] h-[10pt]", &[])];
    for (parent, class, children, expected) in [
        (wrap, "h-[30pt] min-h-fit", &[][..], (200.0, 30.0)),
        (wrap, "basis-[20pt] min-h-fit", &[], (200.0, 20.0)),
        (wrap, "flex-1 min-h-fit", &[], (200.0, 90.0)),
        (
            "flex flex-col items-start",
            "h-[40pt] max-h-[30pt] min-h-fit",
            &wide,
            (50.0, 30.0),
        ),
    ] {
        let item = view(&format!("aspect-square {class}"), children);
        let actual = size(&page(&view(parent, &[item])), CHILD);
        assert_eq!(actual, expected, "{parent} | {class}");
    }
}

/// A box is never narrower than its edges, so a smaller maximum width does
/// not make it lower either.
#[test]
fn edges_wider_than_the_maximum_width_count_for_the_height() {
    let class = "aspect-square max-w-[20pt] px-[14pt] border-[3px]";
    for (parent, own) in [
        ("flex flex-col w-[60pt]", "flex-1"),
        ("flex flex-col w-[60pt] h-[20pt]", ""),
    ] {
        let item = view(&format!("{class} {own}"), &[]);
        let actual = size(&page(&view(parent, &[item])), CHILD);
        assert_eq!(actual, (32.5, 32.5), "{parent}");
    }
}

/// Content that sticks out of a box does not make it taller on the page.
#[test]
fn a_limited_box_is_as_tall_on_the_page_as_in_the_layout() {
    let words = vec![view("w-[18pt] h-[10pt] shrink-0", &[]); 6];
    let painted = |class: &str| {
        let item = view(&format!("flex flex-wrap aspect-square {class}"), &words);
        let laid = page(&view(
            "flex flex-col w-[60pt]",
            &[item, view("h-[5pt]", &[])],
        ));
        ["pages[0].children[0].children[1]", CHILD].map(|path| {
            let node = laid.node(path);
            let mut fragments = laid.pagination.pages[0].fragments.iter();
            let fragment = fragments.find(|fragment| fragment.node == node).unwrap();
            (fragment.y, fragment.height)
        })
    };
    // The next box starts where the item ends.
    assert_eq!(painted("w-[30pt] max-w-[48pt]"), [(48.0, 5.0), (0.0, 48.0)]);
    assert_eq!(painted("w-[30pt]"), [(60.0, 5.0), (0.0, 60.0)]);
    assert_eq!(painted("w-fit max-w-[48pt]"), [(48.0, 5.0), (0.0, 48.0)]);
}

#[test]
fn a_height_out_of_range_falls_back_to_the_content() {
    let ratio = format!("aspect-[0.{}1]", "0".repeat(37));
    for class in ["", "overflow-hidden", "min-h-fit", "max-h-fit"] {
        let item = view(&format!("{ratio} {class}"), &[view("h-[10pt]", &[])]);
        let column = view("flex flex-col w-[100pt]", &[item]);
        assert_eq!(size(&page(&column), CHILD), (100.0, 10.0), "{class}");
    }
}

/// While the parent looks for its own width, a width in percent is
/// automatic, and the limits of the height count through the ratio.
#[test]
fn height_limits_widen_the_parent_of_a_width_in_percent() {
    for parent in ["w-fit", "flex w-fit", "flex flex-col w-fit"] {
        for (class, width) in [
            ("aspect-[2/1] w-full min-h-[25pt]", 50.0),
            ("aspect-[2/1] w-full max-h-[10pt]", 20.0),
            ("aspect-[2/1] w-full", 30.0),
            ("w-full min-h-[25pt]", 30.0),
        ] {
            let laid = page(&view(parent, &[view(class, &[view("w-[30pt]", &[])])]));
            let actual = size(&laid, PATH).0;
            assert!(
                (actual - width).abs() < 0.01,
                "{parent} | {class}: {actual}"
            );
        }
    }
}

#[test]
fn grid_items_fill_the_column_and_keep_their_ratio() {
    let cells = [view("aspect-square", &[]), view("h-[150pt]", &[])];
    let laid = page(&view("grid grid-cols-2", &cells));
    assert_size(&laid, CHILD, (100.0, 100.0));
    // Asked to stretch, an item fills the row and is as wide as its ratio.
    for class in ["grid grid-cols-2 items-stretch", "grid grid-cols-2"] {
        let own = if class.contains("items-") {
            ""
        } else {
            "self-stretch"
        };
        let cells = [
            view(&format!("aspect-[1/2] {own}"), &[]),
            view("h-[250pt]", &[]),
        ];
        assert_size(&page(&view(class, &cells)), CHILD, (125.0, 250.0));
    }
    // Between automatic margins, the row is as tall as the narrower item.
    let child = view("h-[30pt] w-[60pt]", &[]);
    for margin in ["mx-auto", "ml-auto", "mr-auto"] {
        let item = view(
            &format!("aspect-square {margin}"),
            std::slice::from_ref(&child),
        );
        let laid = page(&view("grid", &[item]));
        assert_size(&laid, CHILD, (60.0, 60.0));
        assert_size(&laid, PATH, (200.0, 60.0));
    }
    let laid = page(&view(
        "grid grid-cols-[auto_1fr]",
        &[view("aspect-video h-[90pt]", &[]), view("", &[])],
    ));
    assert_size(&laid, CHILD, (160.0, 90.0));
    assert_size(&laid, "pages[0].children[0].children[1]", (40.0, 90.0));
}

#[test]
fn grid_items_that_do_not_fill_the_column_fill_the_row() {
    let item = |grid: &str, class: &str, content: &str, others: &[String]| {
        let mut cells = vec![view(class, &[view(content, &[])])];
        cells.extend_from_slice(others);
        let laid = page(&view(grid, &cells));
        size(&laid, CHILD)
    };
    // The content makes the row 30 tall, and the ratio the item as wide.
    for class in [
        "mx-auto",
        "ml-auto",
        "mr-auto",
        "w-fit",
        "w-min",
        "w-max",
        "w-fit mx-auto",
    ] {
        for (ratio, content, width) in [
            ("aspect-[3]", "h-[30pt]", 90.0),
            ("aspect-square", "h-[30pt] w-[10pt]", 30.0),
            ("aspect-square", "h-[10pt] w-[30pt]", 30.0),
            ("aspect-[1/2]", "h-[30pt] w-[10pt]", 15.0),
        ] {
            let actual = item("grid", &format!("{class} {ratio}"), content, &[]);
            assert_close(actual.0, width);
            assert_close(actual.1, 30.0);
        }
    }
    // A taller item next to it sets the height of the row.
    let taller = [view("h-[60pt]", &[])];
    let beside = |class: &str| item("grid grid-cols-2", class, "h-[30pt] w-[10pt]", &taller);
    for (class, expected) in [
        ("mx-auto aspect-square", (60.0, 60.0)),
        ("w-fit aspect-[1/2]", (30.0, 60.0)),
        // With another width than that of the row, it keeps its ratio.
        ("mx-auto aspect-square max-w-[40pt]", (40.0, 40.0)),
        ("w-fit aspect-[1/2] max-w-[20pt]", (20.0, 40.0)),
        ("mx-auto aspect-square max-h-[40pt]", (40.0, 40.0)),
        // Not stretched, it is as large as its content.
        ("mx-auto aspect-square self-start", (10.0, 30.0)),
        ("w-fit aspect-square my-auto", (10.0, 30.0)),
        ("w-[20pt] aspect-square", (20.0, 30.0)),
    ] {
        let actual = beside(class);
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{class}: {actual:?}"
        );
    }
}

/// The height of the row is known after the columns, which then make room.
#[test]
fn columns_make_room_for_items_that_take_their_width_from_the_row() {
    for (class, x, width) in [
        ("aspect-square", 0.0, 60.0),
        ("mx-auto aspect-square", 0.0, 60.0),
        ("w-fit aspect-[1/2]", 0.0, 30.0),
        ("self-stretch aspect-[1/2]", 0.0, 30.0),
        ("aspect-square my-[10pt] ml-[5pt]", 5.0, 40.0),
        // Not stretched, or with a size of its own.
        ("aspect-square self-start", 0.0, 0.0),
        ("aspect-square h-[20pt]", 0.0, 20.0),
        ("aspect-square w-[20pt]", 0.0, 20.0),
    ] {
        let cells = [view(class, &[]), view("h-[60pt]", &[])];
        let laid = page(&view("grid grid-cols-[auto_1fr] w-[200pt]", &cells));
        let layout = |path: &str| laid.tree.node(laid.node(path)).layout;
        let (item, next) = (layout(CHILD), layout("pages[0].children[0].children[1]"));
        assert_close(item.location.x, x);
        assert_close(item.size.width, width);
        assert_close(next.location.x, x + width);
        assert_close(next.size.width, 200.0 - x - width);
        assert_close(next.size.height, 60.0);
    }
}

/// Both columns hold items with a ratio; the sizes are those of Chromium.
#[test]
fn columns_with_items_that_follow_the_row_share_the_space() {
    let wide = "h-[10pt] w-[40pt]";
    for (columns, first, second, expected) in [
        // The first item asks for the height of the second one's row; the
        // second gives way because of its own minimum.
        (
            "1fr_2fr",
            ("aspect-square", ""),
            ("aspect-square min-w-0", wide),
            [(133.33, 133.33), (66.67, 66.67)],
        ),
        (
            "1fr_1fr",
            ("aspect-square", wide),
            ("aspect-[2] min-w-0", wide),
            [(100.0, 100.0), (100.0, 50.0)],
        ),
        // A width of its own counts whatever the minimum is.
        (
            "1fr_2fr",
            ("aspect-square min-w-0 w-[120pt]", wide),
            ("aspect-square min-w-0", wide),
            [(120.0, 120.0), (80.0, 80.0)],
        ),
        // The row stays as tall as the first item made it.
        (
            "minmax(0,1fr)_auto",
            ("aspect-square", ""),
            ("aspect-square w-fit", wide),
            [(40.0, 40.0), (160.0, 160.0)],
        ),
    ] {
        let cell = |(class, content): (&str, &str)| view(class, &[view(content, &[])]);
        let grid = format!("grid grid-cols-[{columns}] w-[200pt]");
        let laid = page(&view(&grid, &[cell(first), cell(second)]));
        for (index, (width, height)) in expected.into_iter().enumerate() {
            let actual = size(&laid, &format!("pages[0].children[0].children[{index}]"));
            assert!(
                (actual.0 - width).abs() < 0.01 && (actual.1 - height).abs() < 0.01,
                "{columns}, item {index}: {actual:?}"
            );
        }
        let height = expected[0].1.max(expected[1].1);
        assert!((size(&laid, "pages[0].children[0]").1 - height).abs() < 0.01);
    }
}

#[test]
fn height_limits_apply_to_widths_that_come_from_the_content() {
    let sized = |parent: &str, class: &str, content: &str| {
        let child = view(class, &[view(content, &[])]);
        size(&page(&view(parent, &[child])), CHILD)
    };
    for parent in ["", "flex items-start", "flex flex-col items-start", "grid"] {
        for (class, content, expected) in [
            ("w-fit aspect-square min-h-[40pt]", "", (40.0, 40.0)),
            ("w-max aspect-[2] min-h-[40pt]", "w-[10pt]", (80.0, 40.0)),
            (
                "w-fit aspect-square max-h-[20pt]",
                "w-[40pt] h-[10pt]",
                (20.0, 20.0),
            ),
            (
                "w-[60pt] max-w-fit aspect-square min-h-[40pt]",
                "",
                (40.0, 40.0),
            ),
            // The content of a box with a given height is as wide as its ratio.
            (
                "w-[60pt] max-w-fit aspect-square h-[40pt]",
                "",
                (40.0, 40.0),
            ),
        ] {
            let actual = sized(parent, class, content);
            assert!(
                (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
                "{parent:?} {class}: {actual:?}"
            );
        }
    }
}

/// The sizes are those of Chromium.
#[test]
fn a_maximum_height_only_narrows_boxes_that_fit_their_content() {
    let wide = view("w-[50pt] h-[10pt]", &[]);
    for parent in [
        "",
        "flex",
        "flex items-center",
        "flex flex-col items-start",
        "relative",
        "grid",
    ] {
        let position = if parent == "relative" { "absolute" } else { "" };
        let in_row = parent.starts_with("flex") && !parent.contains("flex-col");
        for (class, expected) in [
            ("aspect-square h-[30pt] max-h-[40pt]", (50.0, 30.0)),
            ("aspect-[0.5] h-[30pt] max-h-[40pt]", (50.0, 30.0)),
            (
                "w-fit aspect-square h-[30pt] max-h-[40pt]",
                (if in_row { 30.0 } else { 50.0 }, 30.0),
            ),
            ("w-fit aspect-square max-h-[20pt]", (20.0, 20.0)),
        ] {
            let child = view(&format!("{position} {class}"), std::slice::from_ref(&wide));
            let laid = page(&view(&format!("{parent} w-[200pt]"), &[child]));
            assert_eq!(size(&laid, CHILD), expected, "{parent:?} > {class:?}");
        }
    }
    for (parent, class, expected) in [
        ("flex h-[150pt]", "aspect-[0.5] max-h-[40pt]", (50.0, 40.0)),
        (
            "flex h-[150pt]",
            "w-fit aspect-square max-h-[20pt]",
            (20.0, 20.0),
        ),
        ("grid", "mx-auto aspect-[0.5] max-h-[40pt]", (20.0, 40.0)),
        (
            "grid",
            "self-stretch aspect-[0.5] max-h-[40pt]",
            (50.0, 40.0),
        ),
    ] {
        let laid = page(&view(parent, &[view(class, std::slice::from_ref(&wide))]));
        assert_eq!(size(&laid, CHILD), expected, "{parent:?} > {class:?}");
    }
    // The column takes its height from the row in it, which therefore does
    // not stretch its item to a height that is known.
    let row = view("flex", &[view("aspect-[0.5] max-h-[40pt]", &[wide])]);
    let laid = page(&view("flex flex-col w-[200pt]", &[row]));
    assert_size(&laid, &format!("{CHILD}.children[0]"), (20.0, 40.0));
}

/// The column of a grid still makes room for the content. The sizes are
/// those of Chromium.
#[test]
fn a_maximum_height_narrows_a_grid_item_but_not_its_column() {
    for (class, item, column) in [
        ("aspect-square", 40.0, 50.0),
        ("aspect-[0.5]", 20.0, 50.0),
        ("w-fit aspect-square", 40.0, 50.0),
        ("self-stretch aspect-square", 50.0, 50.0),
        ("self-start aspect-square", 40.0, 40.0),
        ("min-w-0 aspect-square", 40.0, 40.0),
    ] {
        let wide = view("w-[50pt] h-[10pt]", &[]);
        let limited = view(&format!("max-h-[40pt] {class}"), &[wide]);
        let next = view("w-[40pt] h-[10pt]", &[]);
        for wrapper in ["grid", "grid h-[60pt]"] {
            let wrapped = view(wrapper, std::slice::from_ref(&limited));
            let laid = page(&view("flex w-[200pt]", &[wrapped, next.clone()]));
            assert_eq!(size(&laid, CHILD).0, column, "{wrapper} > {class}");
            let inner = format!("{CHILD}.children[0]");
            assert_eq!(size(&laid, &inner), (item, 40.0), "{wrapper} > {class}");
        }
        let laid = page(&view(
            "grid grid-cols-[auto_1fr] w-[200pt]",
            &[limited, next],
        ));
        let next = laid.node("pages[0].children[0].children[1]");
        let x = laid.tree.node(next).layout.location.x;
        assert_eq!(x, column, "{class}");
        assert_eq!(size(&laid, CHILD), (item, 40.0), "{class}");
    }
}

/// Every wrapper is as wide as the box in it, so the next box starts after
/// it, as in Chromium.
#[test]
fn boxes_around_a_ratio_are_as_wide_as_it_makes_them() {
    let square = |class: &str| view(&format!("aspect-square {class}"), &[]);
    let mut wrapped = Vec::new();
    // The height is that of a wrapper...
    for (class, inner) in [
        ("flex h-[60pt]", ""),
        ("h-[60pt]", "h-full"),
        ("grid h-[60pt]", ""),
        ("flex flex-col h-[60pt]", "h-full"),
    ] {
        let wrapper = view(class, &[square(inner)]);
        for parent in [
            "flex",
            "flex items-start",
            "flex flex-wrap",
            "grid grid-cols-[auto_1fr]",
        ] {
            wrapped.push((parent, wrapper.clone()));
            wrapped.push((parent, view("", std::slice::from_ref(&wrapper))));
            wrapped.push((parent, view("flex", std::slice::from_ref(&wrapper))));
        }
    }
    // ...or that of the row, which stretches them.
    for inner in [
        view("flex", &[square("")]),
        view("", &[square("h-full")]),
        view("grid", &[square("")]),
        view("flex h-full", &[square("")]),
        view("", &[view("flex h-full", &[square("")])]),
        view("flex", &[view("", &[square("h-full")])]),
    ] {
        for parent in ["flex h-[60pt]", "grid grid-cols-[auto_1fr] h-[60pt]"] {
            wrapped.push((parent, inner.clone()));
        }
    }
    for (parent, wrapper) in wrapped {
        let next = view("w-[40pt] h-[10pt]", &[]);
        let class = format!("{parent} w-[200pt]");
        let laid = page(&view(&class, &[wrapper.clone(), next]));
        let next = laid.node("pages[0].children[0].children[1]");
        let x = laid.tree.node(next).layout.location.x;
        assert_eq!(x, 60.0, "{parent:?} > {wrapper}");
        assert_eq!(size(&laid, CHILD), (60.0, 60.0), "{parent:?} > {wrapper}");
    }
}

/// Positioned and hidden boxes have no say in the width around them.
#[test]
fn only_boxes_in_the_flow_widen_their_wrapper() {
    for class in ["absolute", "hidden"] {
        let inner = view(&format!("aspect-square h-full {class}"), &[]);
        let wrapper = view("relative h-[60pt]", &[inner]);
        let laid = page(&view("flex", &[wrapper, view("w-10 h-10", &[])]));
        assert_size(&laid, CHILD, (0.0, 60.0));
    }
}

#[test]
fn positioned_boxes_use_the_side_their_insets_give() {
    let positioned = |class: &str| {
        let child = view(&format!("absolute {class}"), &[]);
        page(&view("relative h-40 w-40", &[child]))
    };
    assert_size(&positioned("aspect-square w-20"), CHILD, (60.0, 60.0));
    assert_size(&positioned("aspect-[2] inset-x-0"), CHILD, (120.0, 60.0));
    assert_size(&positioned("aspect-[1/2] inset-y-0"), CHILD, (60.0, 120.0));
    // The width wins over the height the insets give.
    assert_size(&positioned("aspect-[2] inset-0"), CHILD, (120.0, 60.0));
    let laid = page(&view(
        "relative h-40 w-40",
        &[view("absolute aspect-square", &[view("h-10 w-20", &[])])],
    ));
    assert_size(&laid, CHILD, (60.0, 60.0));
}

#[test]
fn images_swap_their_own_ratio_for_the_class() {
    let natural = |class: &str, expected: (f32, f32)| {
        assert_size(&page(&picture(class)), PATH, expected);
    };
    natural("", (60.0, 30.0));
    natural("aspect-auto", (60.0, 30.0));
    natural("aspect-square", (60.0, 60.0));
    natural("aspect-square w-40", (120.0, 120.0));
    natural("aspect-square h-10", (30.0, 30.0));
    natural("aspect-square max-h-10", (30.0, 30.0));
    natural("aspect-square min-w-40", (120.0, 120.0));
    natural("aspect-square w-20 p-2", (60.0, 60.0));
    // `auto` with a ratio keeps the ratio of the image.
    natural("aspect-[auto_1/1] w-40", (120.0, 60.0));
    assert_block("aspect-[auto_1/1] w-40", &[], (120.0, 120.0));
    let laid = page(&view("flex h-20", &[picture("aspect-square")]));
    assert_size(&laid, CHILD, (60.0, 60.0));
    let laid = page(&view(
        "flex flex-col items-start",
        &[picture("aspect-square w-40")],
    ));
    assert_size(&laid, CHILD, (120.0, 120.0));
}

#[test]
fn tables_and_their_parts_have_no_ratio() {
    let laid = page(
        r#"{"t":"table","className":"aspect-square","children":[
            {"t":"row","className":"aspect-square","children":[
                {"t":"cell","className":"aspect-square","children":[{"t":"text","text":"A"}]}]}]}"#,
    );
    let (width, height) = size(&laid, PATH);
    assert_close(width, 200.0);
    assert!(height < 60.0, "{height}");
}

#[test]
fn a_box_with_its_ratio_stays_whole_and_a_taller_one_breaks() {
    let spacer = view("h-[60pt]", &[]);
    let boxed = |lines| view("aspect-square w-20", &[text(lines, "")]);
    let laid = page_of(90.0, &format!("{spacer},{}", boxed(2)));
    let node = laid.node("pages[0].children[1]");
    assert!(matches!(laid.tree.node(node).flow.mode, Mode::Atomic));
    assert_eq!(laid.pages_of(node), [1]);
    let laid = page_of(90.0, &format!("{spacer},{}", boxed(12)));
    let node = laid.node("pages[0].children[1]");
    assert!(laid.pages_of(node).len() > 1);
    // A minimum that makes it taller does not keep it together either.
    let tall = view("aspect-[2] w-full min-h-[180pt]", &[text(10, "")]);
    let laid = page_of(100.0, &tall);
    assert_size(&laid, PATH, (200.0, 180.0));
    assert_eq!(laid.pages_of(laid.node(PATH)), [0, 1]);
    // Nor does one that is lower than the text, which would be cut off.
    for parent in ["", "flex flex-col"] {
        let tall = view(
            "aspect-[2] w-full max-w-[190pt] min-h-[180pt]",
            &[text(20, "")],
        );
        let laid = page_of(100.0, &view(parent, &[tall]));
        assert_size(&laid, CHILD, (190.0, 180.0));
        assert_eq!(laid.pages_of(laid.node(CHILD)), [0, 1, 2, 3], "{parent}");
    }
    // A maximum from the content keeps the ratio, and so the box together.
    let kept = view("aspect-square w-20 max-h-fit", &[text(12, "")]);
    let laid = page_of(90.0, &format!("{spacer},{kept}"));
    let node = laid.node("pages[0].children[1]");
    assert_size(&laid, "pages[0].children[1]", (60.0, 60.0));
    assert_eq!(laid.pages_of(node), [1]);
}
