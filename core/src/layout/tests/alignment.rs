//! Where flex and grid items are: `justify-items-*`, `justify-self-*`,
//! `place-*` and safe alignment. The values are those of Chromium, with
//! points instead of pixels.

use super::{lay_out, text_node, view};
use crate::layout::placements::painted_children;
use crate::layout::tree::{BoxId, BoxTree};

/// The left and top edges and the sizes of the children of the first box.
fn items(json: &str) -> Vec<[f32; 4]> {
    let laid = lay_out(json);
    let tree = &laid.tree;
    let children = |id: BoxId, tree: &BoxTree| {
        let mut children = Vec::new();
        painted_children(tree, id, 0.0, 0.0, |child, x, y| {
            children.push((child, x, y))
        });
        children
    };
    let container = children(tree.templates[0].root, tree)[0].0;
    children(container, tree)
        .into_iter()
        .map(|(child, x, y)| {
            let size = tree.node(child).layout.size;
            [x, y, size.width, size.height].map(|value| (value * 100.0).round() / 100.0)
        })
        .collect()
}

fn page(content: &str) -> String {
    format!(r#"{{"v":1,"pages":[{{"size":{{"width":400,"height":400}},"children":[{content}]}}]}}"#)
}

#[track_caller]
fn assert_items(class: &str, children: &[&str], expected: &[[f32; 4]]) {
    let children: Vec<_> = children.iter().map(|class| view(class, &[])).collect();
    assert_eq!(items(&page(&view(class, &children))), expected, "{class}");
}

const GRID: &str = "grid w-[100pt] h-[40pt] grid-cols-[60pt_40pt]";

#[test]
fn grid_items_take_their_place_in_the_column() {
    let sized = "w-[20pt] h-[10pt]";
    for (class, own, x) in [
        ("", "", 0.0),
        ("justify-items-start", "", 0.0),
        ("justify-items-center", "", 20.0),
        ("justify-items-end", "", 40.0),
        ("justify-items-stretch", "", 0.0),
        ("justify-items-end justify-items-normal", "", 0.0),
        ("", "justify-self-end", 40.0),
        ("justify-items-end", "justify-self-center", 20.0),
        ("justify-items-end", "justify-self-auto", 40.0),
        ("place-items-end", "self-start", 40.0),
        // An automatic margin takes the space first.
        ("justify-items-end", "mr-auto", 0.0),
    ] {
        let item = format!("{sized} {own} self-start");
        assert_items(
            &format!("{GRID} {class}"),
            &[&item],
            &[[x, 0.0, 20.0, 10.0]],
        );
    }
}

#[test]
fn items_without_a_width_are_as_wide_as_their_content() {
    let content = view("w-[20pt] h-[10pt]", &[]);
    let grid = |class: &str, own: &str| {
        let item = view(own, std::slice::from_ref(&content));
        items(&page(&view(&format!("{GRID} {class}"), &[item])))
    };
    assert_eq!(grid("", ""), [[0.0, 0.0, 60.0, 40.0]]);
    assert_eq!(grid("justify-items-center", ""), [[20.0, 0.0, 20.0, 40.0]]);
    assert_eq!(grid("place-items-center", ""), [[20.0, 15.0, 20.0, 10.0]]);
    assert_eq!(
        grid("place-items-center", "place-self-stretch"),
        [[0.0, 0.0, 60.0, 40.0]]
    );
}

#[test]
fn margins_leave_less_room_for_content_that_wraps() {
    let words = vec![view("w-[18pt] h-[10pt]", &[]); 4];
    let item = |class: &str, own: &str| {
        let item = view(&format!("flex flex-wrap {own}"), &words);
        items(&page(&view(&format!("{GRID} {class}"), &[item])))
    };
    assert_eq!(
        item("", "justify-self-center mx-[10pt] self-start"),
        [[10.0, 0.0, 40.0, 20.0]]
    );
    assert_eq!(
        item("justify-items-end", "ml-[5pt] mr-[10pt] self-start"),
        [[5.0, 0.0, 45.0, 20.0]]
    );
    // A percentage still takes the whole column.
    assert_eq!(
        item("justify-items-center", "mx-[10pt] w-1/2 self-start"),
        [[15.0, 0.0, 30.0, 40.0]]
    );
    // The row is as high as the wrapped content.
    let auto = view(
        "grid w-[100pt] grid-cols-[60pt_40pt] justify-items-center",
        &[
            view("flex flex-wrap mx-[10pt]", &words),
            view("w-[10pt]", &[]),
        ],
    );
    assert_eq!(items(&page(&auto))[1][3], 20.0);
}

/// Four boxes that wrap like words, in a box with `class`.
fn wrapping(class: &str) -> String {
    let words = vec![view("w-[18pt] h-[10pt]", &[]); 4];
    view(&format!("flex flex-wrap {class}"), &words)
}

/// The place of an item with `class` in a box with `container`.
fn wrapping_item(container: &str, class: &str) -> [f32; 4] {
    items(&page(&view(container, &[wrapping(class)])))[0]
}

#[test]
fn items_sized_by_their_content_leave_room_for_their_margins() {
    for (class, expected) in [
        // One line is 72 pt wide, so the content wraps in 60 pt.
        ("w-fit", [0.0, 0.0, 60.0, 20.0]),
        ("w-fit mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        ("w-fit ml-[20pt] mr-[10pt]", [20.0, 0.0, 30.0, 40.0]),
        ("w-fit ml-[5pt]", [5.0, 0.0, 55.0, 20.0]),
        ("ml-auto mr-[10pt]", [0.0, 0.0, 50.0, 20.0]),
        ("ml-[10pt] mr-auto", [10.0, 0.0, 50.0, 20.0]),
        ("mx-auto", [0.0, 0.0, 60.0, 20.0]),
        // A negative margin makes room.
        ("w-fit mr-[-12pt]", [0.0, 0.0, 72.0, 10.0]),
        // The margins leave less than one box needs.
        ("w-fit mx-[25pt]", [25.0, 0.0, 18.0, 40.0]),
        // Percentages of margins count against the column.
        ("w-fit mx-[10%]", [6.0, 0.0, 48.0, 20.0]),
        // Limits, other widths and stretched items stay as they were.
        ("w-fit mx-[10pt] max-w-[25pt]", [10.0, 0.0, 25.0, 40.0]),
        ("w-max mx-[10pt]", [10.0, 0.0, 72.0, 10.0]),
        ("w-min mx-[10pt]", [10.0, 0.0, 18.0, 40.0]),
        ("mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
    ] {
        let actual = wrapping_item("grid w-[60pt] grid-cols-[60pt]", class);
        assert_eq!(actual, expected, "{class}");
    }
}

#[test]
fn text_wraps_between_the_margins_of_its_item() {
    for (text, expected) in [
        (
            "one two three four five six seven eight",
            [10.0, 0.0, 40.0, 60.0],
        ),
        ("one", [10.0, 0.0, 14.3, 12.0]),
    ] {
        let text = format!(r#"{{"t":"text","text":"{text}"}}"#);
        let item = view("w-fit mx-[10pt]", &[text]);
        let grid = view("grid grid-cols-[60pt] text-[8pt] leading-[12pt]", &[item]);
        assert_eq!(items(&page(&grid)), [expected]);
    }
}

#[test]
fn margins_leave_less_room_in_several_columns() {
    let grid = "grid w-[60pt] gap-[10pt] grid-cols-[20pt_30pt]";
    for (class, expected) in [
        ("w-fit mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        ("ml-auto mr-[10pt]", [0.0, 0.0, 50.0, 20.0]),
        ("justify-self-end mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
    ] {
        let class = format!("col-span-2 {class}");
        assert_eq!(wrapping_item(grid, &class), expected, "{class}");
    }
}

#[test]
fn a_row_is_as_tall_as_the_lines_between_the_margins() {
    // Two boxes fit in the column, but only one between the margins. The
    // second item is stretched to the height of the row.
    for class in ["w-fit mx-[10pt]", "ml-auto mr-[20pt]"] {
        let grid = view(
            "grid grid-cols-[50pt_10pt]",
            &[wrapping(class), view("", &[])],
        );
        assert_eq!(items(&page(&grid))[1][3], 40.0, "{class}");
    }
}

/// The place of an item with `class` in a `flex-col` box with `column`.
fn column_item(column: &str, class: &str) -> [f32; 4] {
    wrapping_item(&format!("flex flex-col {column}"), class)
}

#[test]
fn column_items_sized_by_their_content_leave_room_for_their_margins() {
    for (class, expected) in [
        // One line is 72 pt wide, so the content wraps in 60 pt.
        ("w-fit", [0.0, 0.0, 60.0, 20.0]),
        ("w-fit mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        ("w-fit ml-[20pt] mr-[10pt]", [20.0, 0.0, 30.0, 40.0]),
        ("self-start mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        ("self-center ml-[5pt]", [5.0, 0.0, 55.0, 20.0]),
        ("self-end mr-[10pt]", [0.0, 0.0, 50.0, 20.0]),
        ("ml-auto mr-[10pt]", [0.0, 0.0, 50.0, 20.0]),
        ("ml-[10pt] mr-auto", [10.0, 0.0, 50.0, 20.0]),
        ("mx-auto", [0.0, 0.0, 60.0, 20.0]),
        // A negative margin makes room, also for a limit from the content.
        ("w-fit mr-[-12pt]", [0.0, 0.0, 72.0, 10.0]),
        ("w-max max-w-fit mr-[-12pt]", [0.0, 0.0, 72.0, 10.0]),
        (
            "w-[90pt] max-w-fit h-[5pt] min-h-fit mr-[-12pt]",
            [0.0, 0.0, 72.0, 10.0],
        ),
        // The margins leave less than one box needs.
        ("w-fit mx-[25pt]", [25.0, 0.0, 18.0, 40.0]),
        // Percentages of margins count against the box around the item.
        ("w-fit mx-[10%]", [6.0, 0.0, 48.0, 20.0]),
        // Limits, other widths and stretched items stay as they were.
        ("w-fit mx-[10pt] max-w-[25pt]", [10.0, 0.0, 25.0, 40.0]),
        ("w-max mx-[10pt]", [10.0, 0.0, 72.0, 10.0]),
        ("w-min mx-[10pt]", [10.0, 0.0, 18.0, 40.0]),
        ("mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
    ] {
        let actual = column_item("w-[60pt]", class);
        assert_eq!(actual, expected, "{class}");
    }
}

#[test]
fn a_column_aligns_items_between_their_margins() {
    for (column, class, expected) in [
        ("items-start", "mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        ("items-center", "mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        ("items-end", "ml-[20pt] mr-[10pt]", [20.0, 0.0, 30.0, 40.0]),
        // In a column that wraps, stretched items are measured without a
        // width first.
        ("flex-wrap h-[90pt]", "mx-[10pt]", [10.0, 0.0, 40.0, 20.0]),
        (
            "flex-wrap h-[90pt] items-end",
            "mx-[10pt]",
            [10.0, 0.0, 40.0, 20.0],
        ),
    ] {
        let actual = column_item(&format!("w-[60pt] {column}"), class);
        assert_eq!(actual, expected, "{column}");
    }
}

#[test]
fn a_column_is_as_tall_as_the_lines_between_the_margins() {
    let text = r#"{"t":"text","text":"one two three four five six seven eight"}"#;
    let column = view(
        "flex flex-col w-[60pt] text-[8pt] leading-[12pt]",
        &[
            view("w-fit mx-[10pt]", &[text.to_owned()]),
            view("h-[10pt]", &[]),
        ],
    );
    assert_eq!(
        items(&page(&column)),
        [[10.0, 0.0, 40.0, 60.0], [0.0, 60.0, 60.0, 10.0]]
    );
}

#[test]
fn margins_leave_a_row_of_items_as_it_was() {
    // Items of a row shrink by themselves, whatever their margins are.
    for class in ["w-fit mx-[10pt]", "self-start mx-[10pt]"] {
        let actual = wrapping_item("flex w-[60pt]", class);
        assert_eq!(actual, [10.0, 0.0, 40.0, 20.0], "{class}");
    }
}

/// A grid with a width from its content is as wide as its limits say before
/// its columns fill it. The places are those of Chromium and Firefox.
#[test]
fn width_limits_of_a_grid_apply_before_its_columns() {
    let both = |first, second| vec![first, second];
    for (class, size, expected) in [
        // One line of 72 × 10 pt each, without a limit and with one that
        // does not matter.
        (
            "w-max",
            [72.0, 20.0],
            both([0.0, 0.0, 72.0, 10.0], [0.0, 10.0, 72.0, 10.0]),
        ),
        (
            "w-max max-w-full",
            [72.0, 20.0],
            both([0.0, 0.0, 72.0, 10.0], [0.0, 10.0, 72.0, 10.0]),
        ),
        // A narrower grid has more lines.
        (
            "w-max max-w-[40pt]",
            [40.0, 40.0],
            both([0.0, 0.0, 40.0, 20.0], [0.0, 20.0, 40.0, 20.0]),
        ),
        (
            "w-max max-w-1/2",
            [45.0, 40.0],
            both([0.0, 0.0, 45.0, 20.0], [0.0, 20.0, 45.0, 20.0]),
        ),
        (
            "grid-cols-2 w-max max-w-[80pt] gap-[4pt] p-[2pt]",
            [80.0, 24.0],
            both([2.0, 2.0, 36.0, 20.0], [42.0, 2.0, 36.0, 20.0]),
        ),
        (
            "grid-cols-[auto_1fr] w-max max-w-[80pt]",
            [80.0, 40.0],
            both([0.0, 0.0, 62.0, 40.0], [62.0, 0.0, 18.0, 40.0]),
        ),
        // A wider one has fewer, and its columns fill it.
        (
            "w-min min-w-[40pt]",
            [40.0, 40.0],
            both([0.0, 0.0, 40.0, 20.0], [0.0, 20.0, 40.0, 20.0]),
        ),
        (
            "w-max min-w-[100pt]",
            [100.0, 20.0],
            both([0.0, 0.0, 100.0, 10.0], [0.0, 10.0, 100.0, 10.0]),
        ),
        (
            "grid-cols-[auto_auto] w-min min-w-[80pt]",
            [80.0, 20.0],
            both([0.0, 0.0, 40.0, 20.0], [40.0, 0.0, 40.0, 20.0]),
        ),
        (
            "grid-cols-[30pt_30pt] w-max min-w-[80pt] justify-center",
            [80.0, 40.0],
            both([10.0, 0.0, 30.0, 40.0], [40.0, 0.0, 30.0, 40.0]),
        ),
        // Content that is wider than the limit still sticks out.
        (
            "w-min max-w-[10pt]",
            [10.0, 80.0],
            both([0.0, 0.0, 18.0, 40.0], [0.0, 40.0, 18.0, 40.0]),
        ),
    ] {
        let grid = view(&format!("grid {class}"), &[wrapping(""), wrapping("")]);
        // The next box starts below the grid.
        let column = view("w-[90pt]", &[grid.clone(), view("h-[5pt]", &[])]);
        let [width, height] = size;
        assert_eq!(
            items(&page(&column)),
            [[0.0, 0.0, width, height], [0.0, height, 90.0, 5.0]],
            "{class}"
        );
        // Percentages count against the page here, so it is as wide.
        let page = page(&grid).replace(r#""width":400"#, r#""width":90"#);
        assert_eq!(items(&page), expected, "{class}");
    }
}

#[test]
fn a_grid_hardly_wider_than_its_limit_has_room_for_the_wrapped_text() {
    let first_child = |tree: &BoxTree, id: BoxId| {
        let mut first = None;
        painted_children(tree, id, 0.0, 0.0, |child, _, _| {
            first.get_or_insert(child);
        });
        first.unwrap()
    };
    // The grid and its text in a column that gives the grid its final width.
    let sizes = |class: &str| {
        let grid = view(
            &format!("grid w-max {class}"),
            &[text_node("one two").to_string()],
        );
        let laid = lay_out(&page(&view("flex flex-col items-start w-[90pt]", &[grid])));
        let tree = &laid.tree;
        let column = first_child(tree, tree.templates[0].root);
        let grid = first_child(tree, column);
        let text = first_child(tree, grid);
        [grid, text].map(|id| tree.node(id).layout.size)
    };
    let [natural, line] = sizes("");
    for step in -12_i8..=2 {
        let limit = natural.width + f32::from(step) / 1000.0;
        let [grid, text] = sizes(&format!("max-w-[{limit}pt]"));
        assert_eq!(grid.height, text.height, "{limit}");
        assert_eq!(text.height > line.height, step < -1, "{limit}");
    }
}

#[test]
fn right_to_left_grids_start_on_the_right() {
    let grid = |class: &str| {
        let item = view("w-[20pt] h-[10pt]", &[]);
        let json = view(&format!("{GRID} {class}"), &[item]);
        items(&page(&json.replacen('{', r#"{"dir":"rtl","#, 1)))[0][0]
    };
    assert_eq!(grid("justify-items-start"), 80.0);
    assert_eq!(grid("justify-items-center"), 60.0);
    assert_eq!(grid("justify-items-end"), 40.0);
}

#[test]
fn an_item_asked_to_stretch_ignores_its_aspect_ratio() {
    let item = "aspect-square h-[10pt]";
    assert_items(GRID, &[item], &[[0.0, 0.0, 10.0, 10.0]]);
    assert_items(
        &format!("{GRID} justify-items-stretch"),
        &[item],
        &[[0.0, 0.0, 60.0, 10.0]],
    );
    // Limits of the height do not change the width through the ratio either.
    for (class, height) in [
        ("h-[10pt] max-h-[20pt]", 10.0),
        ("max-h-[20pt] self-start", 20.0),
        ("max-h-[20pt] self-stretch", 20.0),
        ("h-[10pt] min-h-[80pt]", 80.0),
    ] {
        assert_items(
            GRID,
            &[&format!("aspect-square justify-self-stretch {class}")],
            &[[0.0, 0.0, 60.0, height]],
        );
    }
    assert_items(
        GRID,
        &["aspect-square justify-self-stretch h-[10pt] max-h-[20pt] max-w-[30pt]"],
        &[[0.0, 0.0, 30.0, 10.0]],
    );
    assert_items(
        GRID,
        &["aspect-square max-h-[20pt]"],
        &[[0.0, 0.0, 20.0, 20.0]],
    );
    assert_items(
        &format!("{GRID} justify-items-center"),
        &["aspect-[2/1] w-[30pt] self-start"],
        &[[15.0, 0.0, 30.0, 15.0]],
    );
}

#[test]
fn safe_alignment_keeps_the_start_of_what_does_not_fit() {
    let wide = "w-[60pt] h-[10pt] shrink-0";
    for (class, x) in [
        ("justify-center", -10.0),
        ("justify-center-safe", 0.0),
        ("justify-end", -20.0),
        ("justify-end-safe", 0.0),
        // Its start is on the right, but the box starts on the left.
        ("flex-row-reverse justify-end-safe", 0.0),
        ("flex-row-reverse justify-center-safe", 0.0),
        ("flex-row-reverse justify-start", -20.0),
    ] {
        assert_items(
            &format!("flex w-[40pt] {class}"),
            &[wide],
            &[[x, 0.0, 60.0, 10.0]],
        );
    }
    for (class, own, y) in [
        ("items-center", "", -5.0),
        ("items-center-safe", "", 0.0),
        ("items-end-safe", "", 0.0),
        ("items-start", "self-end", -10.0),
        ("items-start", "self-end-safe", 0.0),
    ] {
        let item = format!("w-[10pt] h-[20pt] shrink-0 {own}");
        assert_items(
            &format!("flex h-[10pt] w-[40pt] {class}"),
            &[&item],
            &[[0.0, y, 10.0, 20.0]],
        );
    }
    let columns = "grid w-[40pt] h-[10pt] grid-cols-[60pt] grid-rows-[10pt]";
    for (class, x) in [
        ("place-content-center", -10.0),
        ("place-content-center-safe", 0.0),
        ("place-content-end-safe", 0.0),
    ] {
        assert_items(
            &format!("{columns} {class}"),
            &[""],
            &[[x, 0.0, 60.0, 10.0]],
        );
    }
}

#[test]
fn safe_alignment_is_the_same_where_there_is_room() {
    for (class, x) in [("justify-center-safe", 15.0), ("justify-end-safe", 30.0)] {
        assert_items(
            &format!("flex w-[40pt] {class}"),
            &["w-[10pt] h-[10pt]"],
            &[[x, 0.0, 10.0, 10.0]],
        );
    }
}

#[test]
fn place_content_starts_at_the_box_in_reversed_containers() {
    let item = "w-[10pt] h-[10pt]";
    for (class, x) in [
        ("justify-start", 30.0),
        ("place-content-start", 0.0),
        ("place-content-end", 30.0),
    ] {
        assert_items(
            &format!("flex flex-row-reverse w-[40pt] {class}"),
            &[item],
            &[[x, 0.0, 10.0, 10.0]],
        );
    }
}
