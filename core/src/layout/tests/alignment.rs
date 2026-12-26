//! Where flex and grid items are: `justify-items-*`, `justify-self-*`,
//! `place-*` and safe alignment. The values are those of Chromium, with
//! points instead of pixels.

use super::{lay_out, view};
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
