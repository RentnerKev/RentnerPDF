//! `min-w-*`, `max-w-*`, `min-h-*` and `max-h-*` with `min`, `max` and
//! `fit`, compared with the size a box has as `w-min`, `w-max`, `w-fit` or
//! with an automatic height. Pages are 200 pt wide.

use super::aspect_ratio::{page, page_of, picture, size, text};
use super::{assert_close, view};
use crate::layout::flow::Mode;

const BOX: &str = "pages[0].children[0]";
const ITEM: &str = "pages[0].children[0].children[0]";

/// Two words, wider than 60 pt together and narrower one by one.
fn words(class: &str) -> String {
    format!(r#"{{"t":"text","text":"Wide content","className":"{class}"}}"#)
}

/// More than a line of a page.
fn sentence(class: &str) -> String {
    let text = "A sentence that needs more than the width of the page it is on";
    format!(r#"{{"t":"text","text":"{text}","className":"{class}"}}"#)
}

fn size_at(path: &str, node: &str) -> (f32, f32) {
    size(&page(node), path)
}

fn width(node: &str) -> f32 {
    size_at(BOX, node).0
}

fn height(node: &str) -> f32 {
    size_at(BOX, node).1
}

/// The width of a box with `class` around a text, as an item of `parent`.
fn item(parent: &str, class: &str) -> f32 {
    size_at(ITEM, &view(parent, &[view(class, &[words("")])])).0
}

#[test]
fn blocks_fit_their_content() {
    let (min, max) = (width(&words("w-min")), width(&words("w-max")));
    assert!(min > 20.0 && max > min + 20.0 && max < 200.0);
    for (class, expected) in [
        ("max-w-min", min),
        ("max-w-max", max),
        ("max-w-fit", max),
        ("w-1 min-w-min", min),
        ("w-1 min-w-max", max),
        ("w-1 min-w-fit", max),
        ("w-1/2 min-w-max", 100.0_f32.max(max)),
        // The minimum wins over the maximum.
        ("max-w-min min-w-max", max),
        ("max-w-4 min-w-min", min),
        ("max-w-min min-w-[150pt]", 150.0),
        ("w-max max-w-min", min),
        ("w-min min-w-fit", max),
    ] {
        assert_close(width(&words(class)), expected);
        assert_close(width(&view(class, &[words("")])), expected);
        for display in ["flex", "flex flex-col", "grid"] {
            let class = format!("{display} {class}");
            assert_close(width(&view(&class, &[words("")])), expected);
        }
        // Padding and borders count, as for every size.
        let class = format!("{class} px-[7pt] border-x-2");
        let expected = if class.contains("150pt") || expected == 100.0 {
            expected
        } else {
            expected + 17.0
        };
        assert_close(width(&view(&class, &[words("")])), expected);
    }
}

#[test]
fn fitting_limits_know_the_available_width() {
    let max = width(&sentence("whitespace-nowrap w-max"));
    assert!(max > 200.0);
    for class in ["max-w-fit", "w-max max-w-fit", "w-1 min-w-fit"] {
        assert_close(width(&sentence(class)), 200.0);
        assert_close(width(&sentence(&format!("{class} mx-[10pt]"))), 180.0);
    }
    assert_close(width(&sentence("max-w-max")), 200.0);
    assert_close(width(&sentence("w-1 min-w-max")), max);
}

#[test]
fn flex_items_grow_and_shrink_within_their_content() {
    let (min, max) = (width(&words("w-min")), width(&words("w-max")));
    for (parent, class, expected) in [
        ("flex", "flex-1 max-w-min", min),
        ("flex", "flex-1 max-w-max", max),
        ("flex", "flex-1 max-w-fit", max),
        ("flex", "w-1 min-w-max", max),
        ("flex w-10", "min-w-max", max),
        ("flex w-10", "min-w-0", 30.0),
        ("flex", "basis-0 min-w-fit", max),
        ("flex flex-col", "max-w-fit", max),
        ("flex flex-col", "max-w-min", min),
        ("flex flex-col items-start", "w-1 min-w-max", max),
    ] {
        assert_close(item(parent, class), expected);
    }

    // The next item takes the space the first one leaves.
    let row = view(
        "flex",
        &[
            view("flex-1 max-w-fit", &[words("")]),
            view("flex-1", &[words("")]),
        ],
    );
    let second = "pages[0].children[0].children[1]";
    assert_close(size_at(second, &row).0, 200.0 - max);
}

#[test]
fn grid_items_and_tracks_follow_the_limits() {
    let (min, max) = (width(&words("w-min")), width(&words("w-max")));
    assert_close(item("grid", "max-w-fit"), max);
    assert_close(item("grid grid-cols-4", "min-w-max"), max);
    // A column holds the minimum of its items.
    let grid = |class: &str| {
        let items = [view(class, &[words("")]), view("", &[sentence("")])];
        let laid = page(&view("grid grid-cols-[auto_1fr]", &items));
        (size(&laid, ITEM).0, laid)
    };
    assert_close(grid("min-w-max").0, max);
    assert_close(grid("max-w-min").0, min);
    assert_close(grid("min-w-max overflow-hidden").0, max);
}

#[test]
fn heights_follow_the_content() {
    let lines = |class: &str| text(3, class);
    for keyword in ["min", "max", "fit"] {
        for (class, expected) in [
            (format!("h-1 min-h-{keyword}"), 54.0),
            (format!("h-40 max-h-{keyword}"), 54.0),
            (format!("h-1 max-h-{keyword}"), 3.0),
            (format!("h-40 min-h-{keyword}"), 120.0),
            (format!("max-h-{keyword} min-h-[80pt]"), 80.0),
            (format!("min-h-{keyword} max-h-[20pt]"), 54.0),
            (format!("min-h-{keyword} max-h-{keyword}"), 54.0),
        ] {
            assert_close(height(&lines(&class)), expected);
            for display in ["", "flex", "flex flex-col", "grid"] {
                let class = format!("{display} {class}");
                assert_close(height(&view(&class, &[lines("")])), expected);
            }
        }
    }
    let padded = "h-1 min-h-fit py-[5pt]";
    assert_close(height(&view(padded, &[lines("")])), 64.0);
}

#[test]
fn items_stretch_shrink_and_grow_in_height_within_their_content() {
    let item =
        |parent: &str, class: &str| size_at(ITEM, &view(parent, &[view(class, &[text(2, "")])])).1;
    for (parent, class, expected) in [
        ("flex h-40", "", 120.0),
        ("flex h-40", "max-h-fit", 36.0),
        ("grid h-40", "max-h-min", 36.0),
        ("flex flex-col h-40", "flex-1 max-h-max", 36.0),
        ("flex flex-col h-40", "flex-1", 120.0),
        ("flex flex-col h-[20pt]", "min-h-0", 20.0),
        ("flex flex-col h-[20pt]", "min-h-fit", 36.0),
        ("flex flex-col h-[20pt]", "min-h-fit overflow-hidden", 36.0),
        ("flex flex-col h-[20pt]", "overflow-hidden", 20.0),
        ("flex flex-col h-40", "basis-0 min-h-min", 36.0),
        ("flex flex-col h-40", "h-20 max-h-fit w-10", 36.0),
    ] {
        assert_close(item(parent, class), expected);
    }
}

#[test]
fn positioned_boxes_and_tables_use_them_too() {
    let max = width(&words("w-max"));
    let positioned = view("absolute inset-x-0 max-w-fit", &[words("")]);
    let laid = page(&view("relative h-20", &[positioned]));
    assert_close(size(&laid, ITEM).0, max);

    let table = |class: &str| {
        format!(
            r#"{{"t":"table","className":"{class}","children":[{{"t":"row","children":[{{"t":"cell","children":[{}]}}]}}]}}"#,
            words("")
        )
    };
    assert_close(width(&table("")), 200.0);
    assert_close(width(&table("max-w-fit")), max);
    assert_close(width(&table("max-w-min")), width(&words("w-min")));
    assert_close(width(&table("w-1 min-w-max")), max);
}

#[test]
fn images_compare_with_their_natural_size() {
    // The picture is 60 × 30 pt.
    for (class, expected) in [
        ("w-40 max-w-fit", (60.0, 30.0)),
        ("w-4 min-w-min", (60.0, 30.0)),
        ("w-20 max-w-max", (60.0, 30.0)),
        ("h-[15pt] w-40 max-w-fit", (30.0, 15.0)),
        ("h-40 w-[30pt] max-h-fit", (30.0, 15.0)),
        ("h-1 w-[30pt] min-h-max", (30.0, 15.0)),
        ("aspect-square h-[15pt] w-40 max-w-fit", (15.0, 15.0)),
    ] {
        let actual = size_at(BOX, &picture(class));
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{class}: {actual:?}"
        );
    }
}

#[test]
fn images_keep_to_their_limits_wherever_the_size_comes_from() {
    // A container that stretches the picture gives it 200 × 100 pt.
    for (parent, class, expected) in [
        ("flex flex-col", "", (200.0, 100.0)),
        ("flex flex-col", "max-w-fit", (60.0, 30.0)),
        ("flex flex-col", "max-h-fit", (200.0, 100.0)),
        ("flex flex-col", "min-h-fit h-1", (200.0, 100.0)),
        ("flex", "w-[30pt] max-h-fit", (30.0, 15.0)),
        ("flex items-start", "w-[400pt] min-h-fit", (200.0, 100.0)),
        ("grid", "w-[400pt] min-h-fit", (200.0, 100.0)),
        ("", "w-[400pt] min-h-fit", (200.0, 100.0)),
        ("", "min-h-[60pt] max-w-fit", (120.0, 60.0)),
        ("relative", "absolute w-40 max-w-fit", (60.0, 30.0)),
        ("relative", "absolute h-40 max-h-fit", (60.0, 30.0)),
        ("relative", "absolute w-4 min-w-fit", (60.0, 30.0)),
        ("relative", "absolute h-1 min-h-fit", (60.0, 30.0)),
    ] {
        let actual = size_at(ITEM, &view(parent, &[picture(class)]));
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{parent} | {class}: {actual:?}"
        );
    }
}

#[test]
fn a_ratio_works_with_content_limits() {
    let aspect = |class: &str| size_at(BOX, &view(class, &[text(3, "")]));
    // The content is 54 tall. The limit is the height from the ratio.
    assert_eq!(aspect("aspect-square w-1/2 max-h-fit"), (100.0, 100.0));
    assert_eq!(aspect("aspect-square w-1/2 min-h-fit"), (100.0, 100.0));
    assert_eq!(aspect("aspect-[4] w-1/2 min-h-fit"), (100.0, 25.0));
    assert_eq!(aspect("aspect-[4] w-1/2 max-h-fit"), (100.0, 25.0));
    // Without a limit, or with `h-fit`, taller content makes the box taller.
    assert_eq!(aspect("aspect-[4] w-1/2"), (100.0, 54.0));
    assert_eq!(aspect("aspect-[4] w-1/2 h-fit"), (100.0, 54.0));
}

#[test]
fn content_heights_do_not_keep_a_box_on_one_page() {
    for class in ["max-h-fit", "min-h-max max-h-10"] {
        let laid = page_of(100.0, &view(class, &[text(10, "")]));
        let node = laid.node(BOX);
        assert!(matches!(laid.tree.node(node).flow.mode, Mode::Children(_)));
        assert_eq!(laid.page_count(), 2, "{class}");
    }
}
