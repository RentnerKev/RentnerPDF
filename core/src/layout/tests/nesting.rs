//! The work of measuring nested boxes grows with their number, not with a
//! power of their depth: every combination of layout modes and sizes that
//! asks a box for its size several times has to find the answers again.

use super::{lay_out, view};
use crate::layout::sizing::LAYOUT_BUDGET;

const MODES: [&str; 8] = [
    "",
    "flex",
    "flex items-start",
    "flex flex-wrap",
    "flex flex-col",
    "flex flex-col items-start",
    "grid",
    "grid grid-cols-[auto_1fr] items-start",
];

const SIZES: [&str; 18] = [
    "",
    "h-full",
    "w-1/2",
    "flex-1",
    "max-h-full p-px",
    "aspect-square",
    "aspect-video h-full",
    "aspect-video flex-1",
    "aspect-3/4 w-1/2 max-h-full",
    "aspect-square min-h-1/2 p-px",
    "aspect-square overflow-hidden",
    "min-w-fit",
    "max-w-fit min-w-min",
    "w-max max-w-fit",
    "min-h-fit h-full",
    "max-h-fit flex-1",
    "min-w-max max-h-min p-px",
    "aspect-video max-w-max min-h-fit",
];

/// Lays out 50 levels of boxes that repeat `classes`, with room for some
/// 200 measurements of each box. Work that doubles with every other level
/// takes more than a hundred thousand times that.
fn assert_affordable(classes: &[String]) {
    let text = r#"{"t":"text","text":"Some words"}"#.to_owned();
    let nested = (0..50).fold(text, |child, level| {
        view(&classes[level % classes.len()], &[child])
    });
    let page = view("relative h-[300pt] w-[150pt]", &[nested]);
    // Shown when the budget runs out.
    eprintln!("{classes:?}");
    LAYOUT_BUDGET.set(10_000);
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":400}},"children":[{page}]}}]}}"#
    ));
}

#[test]
fn one_kind_of_box_in_itself() {
    for mode in MODES {
        for size in SIZES {
            assert_affordable(&[format!("{mode} {size}")]);
        }
    }
}

#[test]
fn kinds_of_boxes_in_turn() {
    // A fixed sequence of pairs and triples (Knuth's multiplicative hash).
    let mut state = 1_u32;
    let mut pick = |count: usize| {
        state = state.wrapping_mul(2_654_435_761).wrapping_add(12_345);
        (state >> 16) as usize % count
    };
    for round in 0..300 {
        let classes: Vec<String> = (0..2 + round % 2)
            .map(|_| format!("{} {}", MODES[pick(MODES.len())], SIZES[pick(SIZES.len())]))
            .collect();
        assert_affordable(&classes);
    }
}
