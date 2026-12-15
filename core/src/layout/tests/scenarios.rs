//! Hand-written pagination scenarios. Text is 12 pt with Tailwind's line
//! height 1.5, so every line is 18 pt and a page 90 pt tall holds 5 lines.

use super::super::flow::Mode;
use super::super::paginate::{FragmentKind, WrapReason};
use super::{Laid, assert_close, invariants, lay_out, try_lay_out, view};
use crate::error::ErrorCode;
use crate::limits::Limits;

/// A text node of `count` lines.
fn text(count: usize, class: &str) -> String {
    let lines: Vec<String> = (1..=count).map(|line| format!("Line {line}")).collect();
    format!(
        r#"{{"t":"text","text":"{}","className":"{class}"}}"#,
        lines.join("\\n")
    )
}

/// A text node without text: no lines and no height of its own.
fn empty() -> String {
    r#"{"t":"text","text":""}"#.to_owned()
}

/// The bands of the flex row or grid at `path`, as child indices.
fn band_items(laid: &Laid, path: &str) -> Vec<Vec<u32>> {
    match &laid.tree.node(laid.node(path)).flow.mode {
        Mode::Bands(bands) => bands
            .iter()
            .map(|band| {
                band.items
                    .iter()
                    .map(|item| laid.tree.node(*item).child_index)
                    .collect()
            })
            .collect(),
        mode => panic!("{path} is not placed in bands: {mode:?}"),
    }
}

/// One page template 200 pt wide and `height` tall, without padding.
fn document(height: f32, class: &str, children: &[String]) -> Laid {
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":{height}}},"className":"{class}","children":[{}]}}]}}"#,
        children.join(",")
    ))
}

#[test]
fn paragraphs_split_between_lines_with_two_widows_and_orphans() {
    let seven = document(90.0, "", &[text(7, "")]);
    let node = seven.node("pages[0].children[0]");
    assert_eq!(seven.line_fragments(node), [(0, 0..5), (1, 5..7)]);
    // Six lines: five would fit, but the last page needs two.
    let six = document(90.0, "", &[text(6, "")]);
    let node = six.node("pages[0].children[0]");
    assert_eq!(six.line_fragments(node), [(0, 0..4), (1, 4..6)]);
    assert!(six.has_diagnostic(node, WrapReason::WidowsOrphans));
}

#[test]
fn a_paragraph_that_would_leave_one_line_moves_whole() {
    let laid = document(90.0, "", &[text(4, ""), text(3, "")]);
    let second = laid.node("pages[0].children[1]");
    assert_eq!(laid.line_fragments(second), [(1, 0..3)]);
    assert!(laid.has_diagnostic(second, WrapReason::WidowsOrphans));
}

#[test]
fn widows_and_orphans_classes_change_the_split() {
    let one = document(90.0, "", &[text(6, "widows-1 orphans-1")]);
    let node = one.node("pages[0].children[0]");
    assert_eq!(one.line_fragments(node), [(0, 0..5), (1, 5..6)]);
    let three = document(90.0, "", &[text(6, "widows-3")]);
    let node = three.node("pages[0].children[0]");
    assert_eq!(three.line_fragments(node), [(0, 0..3), (1, 3..6)]);
    // Inherited from a view.
    let inherited = document(90.0, "", &[view("widows-3", &[text(6, "")])]);
    let node = inherited.node("pages[0].children[0].children[0]");
    assert_eq!(inherited.line_fragments(node), [(0, 0..3), (1, 3..6)]);
}

#[test]
fn keep_with_next_moves_a_heading_to_its_paragraph() {
    let children = [text(3, ""), text(1, "keep-with-next"), text(4, "")];
    let laid = document(90.0, "", &children);
    let heading = laid.node("pages[0].children[1]");
    let paragraph = laid.node("pages[0].children[2]");
    assert_eq!(laid.pages_of(heading), [1]);
    assert_eq!(laid.pages_of(paragraph), [1]);
    assert!(laid.has_diagnostic(heading, WrapReason::KeepWithNext));
    // Without the rule the heading stays and the paragraph moves alone.
    let plain = document(90.0, "", &[text(3, ""), text(1, ""), text(4, "")]);
    assert_eq!(plain.pages_of(plain.node("pages[0].children[1]")), [0]);
    // `break-before-avoid` on the paragraph has the same effect.
    let before = document(
        90.0,
        "",
        &[text(3, ""), text(1, ""), text(4, "break-before-avoid")],
    );
    assert_eq!(before.pages_of(before.node("pages[0].children[1]")), [1]);
}

#[test]
fn keep_with_next_on_a_last_child_applies_to_its_parent() {
    let children = [
        text(3, ""),
        view("", &[text(1, ""), text(1, "keep-with-next")]),
        text(4, ""),
    ];
    let laid = document(90.0, "", &children);
    // The view (and with it the heading) moves to the paragraph's page.
    let parent = laid.node("pages[0].children[1]");
    assert_eq!(laid.pages_of(parent), [1]);
    assert_eq!(laid.pages_of(laid.node("pages[0].children[2]"))[0], 1);
    assert!(laid.has_diagnostic(parent, WrapReason::KeepWithNext));
}

#[test]
fn break_inside_avoid_keeps_a_box_on_one_page() {
    let laid = document(
        90.0,
        "",
        &[text(3, ""), view("break-inside-avoid", &[text(3, "")])],
    );
    let kept = laid.node("pages[0].children[1]");
    assert_eq!(laid.pages_of(kept), [1]);
    assert!(laid.has_diagnostic(kept, WrapReason::KeepTogether));
    // Taller than a page: it splits, with a diagnostic.
    let tall = document(
        90.0,
        "",
        &[text(3, ""), view("break-inside-avoid", &[text(8, "")])],
    );
    let node = tall.node("pages[0].children[1]");
    assert_eq!(tall.pages_of(node), [0, 1, 2]);
    assert!(tall.has_diagnostic(node, WrapReason::KeepTogetherTooTall));
    // On a text node.
    let paragraph = document(90.0, "", &[text(3, ""), text(4, "break-inside-avoid")]);
    assert_eq!(
        paragraph.line_fragments(paragraph.node("pages[0].children[1]")),
        [(1, 0..4)]
    );
}

#[test]
fn text_boxes_are_as_tall_as_their_lines_when_a_word_overflows_them() {
    // "Kundennummer" at 14 pt is wider than the 94 pt content box. Measured
    // at its min-content width instead, the box was one line shorter than
    // its lines, and the kept-together text spanned two pages.
    let laid = lay_out(
        r#"{"v":1,"pages":[{"size":{"width":150,"height":461},"className":"p-[24pt] text-[10pt]","children":[
            {"t":"view","className":"p-[4pt]","children":[
                {"t":"text","text":"Rechnung invoice Betrag Kundennummer a total Lieferung Position of net tax Übertrag","className":"text-[14pt] break-inside-avoid"}]}]}]}"#,
    );
    let node = laid.node("pages[0].children[0].children[0]");
    let text = laid.tree.node(node);
    let lines = laid.tree.text(node).map(|leaf| leaf.lines.height).unwrap();
    assert_close(text.layout.size.height, lines);
    assert_eq!(laid.pages_of(node), [0]);
    assert!(!laid.has_diagnostic(node, WrapReason::KeepTogetherTooTall));
}

#[test]
fn flex_items_sized_by_width_queries_are_as_tall_as_their_lines() {
    // Flex sizes its text items with width-only queries, which break no
    // lines. The final layout must still measure each item's lines, also
    // for the item that shrinks and wraps.
    let wrapping =
        r#"{"t":"text","text":"Rechnung Lieferung Position Betrag Übertrag Kundennummer"}"#;
    let laid = document(
        200.0,
        "",
        &[view(
            "flex items-start",
            &[text(2, "shrink-0"), wrapping.to_owned()],
        )],
    );
    let heights: Vec<(f32, f32)> = (0..2)
        .map(|index| {
            let node = laid.node(&format!("pages[0].children[0].children[{index}]"));
            let text = laid.tree.node(node);
            let lines = laid.tree.text(node).map(|leaf| leaf.lines.height).unwrap();
            (text.layout.size.height, lines)
        })
        .collect();
    for &(height, lines) in &heights {
        assert_close(height, lines);
    }
    assert_close(heights[0].0, 36.0);
    assert!(heights[1].0 > 18.0, "the shrunk item wraps");
}

#[test]
fn forced_page_breaks_start_new_pages() {
    let laid = document(
        90.0,
        "",
        &[
            text(1, ""),
            text(1, "break-before-page"),
            text(1, "break-after-page"),
            text(1, ""),
        ],
    );
    assert_eq!(laid.page_count(), 3);
    assert_eq!(laid.pages_of(laid.node("pages[0].children[1]")), [1]);
    assert_eq!(laid.pages_of(laid.node("pages[0].children[2]")), [1]);
    assert_eq!(laid.pages_of(laid.node("pages[0].children[3]")), [2]);
    // At the top of the first page and after the last box they do nothing.
    let ignored = document(
        90.0,
        "",
        &[text(1, "break-before-page"), text(1, "break-after-page")],
    );
    assert_eq!(ignored.page_count(), 1);
    // A break before a view's first child moves the whole view.
    let nested = document(
        90.0,
        "",
        &[
            text(1, ""),
            view("bg-[#eee] p-[5pt]", &[text(1, "break-before-page")]),
        ],
    );
    assert_eq!(nested.page_count(), 2);
    let page = &nested.pagination.pages[1];
    assert!(matches!(
        page.fragments
            .iter()
            .find(|fragment| fragment.node == nested.node("pages[0].children[1]"))
            .map(|fragment| &fragment.kind),
        Some(FragmentKind::Box { first: true, .. })
    ));
}

#[test]
fn margins_at_an_unforced_break_are_truncated_and_kept_after_a_forced_one() {
    let unforced = document(90.0, "", &[text(5, ""), text(1, "mt-[20pt]")]);
    let node = unforced.node("pages[0].children[1]");
    let units = unforced.units_of(node);
    assert_eq!(units[0].page, 1);
    assert_close(units[0].fragment.y, 0.0);
    let forced = document(
        90.0,
        "",
        &[text(1, ""), text(1, "mt-[20pt] break-before-page")],
    );
    let units = forced.units_of(forced.node("pages[0].children[1]"));
    assert_eq!(units[0].page, 1);
    assert_close(units[0].fragment.y, 20.0);
    // The first page keeps its first margin.
    let first = document(90.0, "", &[text(1, "mt-[20pt]")]);
    assert_close(first.units()[0].fragment.y, 20.0);
}

#[test]
fn space_after_the_last_content_of_a_page_needs_no_room() {
    // Five lines fill the page; the last one's bottom margin is truncated at
    // the end of the flow instead of moving the line to another page.
    for class in ["", "flex flex-col"] {
        let laid = document(90.0, class, &[text(4, ""), text(1, "mb-[5pt]")]);
        assert_eq!(laid.page_count(), 1, "{class}");
    }
    // Bottom padding belongs to a box's last fragment and still needs room.
    let padded = document(90.0, "", &[text(4, ""), view("pb-[5pt]", &[text(1, "")])]);
    assert_eq!(padded.pages_of(padded.node("pages[0].children[1]")), [1]);
}

#[test]
fn a_kept_together_box_stays_whether_or_not_content_follows_it() {
    // The box holds a forced break and spans two pages anyway. Its bottom
    // margin at the end of the flow must not move it to the next page, or
    // appending content after it would reduce the page count.
    let kept = view(
        "break-inside-avoid mb-[5pt]",
        &[text(1, ""), text(1, "break-before-page")],
    );
    let last = document(90.0, "", &[text(3, ""), kept.clone()]);
    let followed = document(90.0, "", &[text(3, ""), kept, text(1, "")]);
    for laid in [&last, &followed] {
        let node = laid.node("pages[0].children[1]");
        assert_eq!(laid.pages_of(node), [0, 1]);
        assert!(!laid.has_diagnostic(node, WrapReason::KeepTogether));
        assert_eq!(laid.page_count(), 2);
    }
}

#[test]
fn margins_collapse_between_siblings_and_through_parents() {
    let siblings = document(200.0, "", &[text(1, "mb-[20pt]"), text(1, "mt-[30pt]")]);
    let second = siblings.units_of(siblings.node("pages[0].children[1]"));
    assert_close(second[0].fragment.y, 18.0 + 30.0);
    let nested = document(200.0, "", &[view("mt-[10pt]", &[text(1, "mt-[20pt]")])]);
    assert_close(nested.units()[0].fragment.y, 20.0);
    // Padding separates the margins.
    let padded = document(
        200.0,
        "",
        &[view("mt-[10pt] pt-[1pt]", &[text(1, "mt-[20pt]")])],
    );
    assert_close(padded.units()[0].fragment.y, 31.0);
}

#[test]
fn split_boxes_are_sliced_across_pages() {
    let laid = document(
        100.0,
        "py-[5pt]",
        &[view("p-[5pt] border-[2pt] bg-[#eee]", &[text(8, "")])],
    );
    let node = laid.node("pages[0].children[0]");
    let boxes: Vec<_> = laid
        .pagination
        .pages
        .iter()
        .enumerate()
        .flat_map(|(page, fragments)| {
            fragments
                .fragments
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(move |fragment| (page, fragment))
        })
        .collect();
    assert_eq!(boxes.len(), 2);
    let (first, last) = (boxes[0].1, boxes[1].1);
    assert_eq!(
        first.kind,
        FragmentKind::Box {
            first: true,
            last: false
        }
    );
    assert_eq!(
        last.kind,
        FragmentKind::Box {
            first: false,
            last: true
        }
    );
    // The first fragment reaches the bottom of the content area (100 - 5).
    assert_close(first.y, 5.0);
    assert_close(first.y + first.height, 95.0);
    // Lines continue at the top of the next page, without the top edge.
    let text = laid.node("pages[0].children[0].children[0]");
    assert_eq!(laid.line_fragments(text), [(0, 0..4), (1, 4..8)]);
    let continued = laid.units_of(text)[1].fragment;
    assert_close(continued.y, 5.0);
    assert_close(last.y + last.height, 5.0 + 4.0 * 18.0 + 7.0);
}

#[test]
fn oversized_atomic_content_is_forced_onto_its_own_page() {
    let laid = document(
        90.0,
        "",
        &[text(1, ""), view("h-[200pt]", &[]), text(1, "")],
    );
    assert_eq!(laid.page_count(), 3);
    let tall = laid.node("pages[0].children[1]");
    assert_eq!(laid.pages_of(tall), [1]);
    assert!(laid.has_diagnostic(tall, WrapReason::DoesNotFit));
    assert!(laid.has_diagnostic(tall, WrapReason::ForcedOversize));
    assert!(matches!(
        laid.units_of(tall)[0].fragment.kind,
        FragmentKind::Atomic { forced: true }
    ));
}

#[test]
fn flex_lines_and_grid_rows_are_atomic_bands() {
    let cells: Vec<String> = (0..6).map(|_| text(2, "")).collect();
    let laid = document(90.0, "", &[view("grid grid-cols-2 gap-y-[10pt]", &cells)]);
    // Rows of 36 pt with 10 pt gaps: two rows fit on a 90 pt page.
    assert_eq!(laid.page_count(), 2);
    let pages: Vec<usize> = (0..6)
        .map(|cell| laid.pages_of(laid.node(&format!("pages[0].children[0].children[{cell}]")))[0])
        .collect();
    assert_eq!(pages, [0, 0, 0, 0, 1, 1]);
    // The gap adjoining the break is dropped.
    let units = laid.units_of(laid.node("pages[0].children[0].children[4]"));
    assert_close(units[0].fragment.y, 0.0);
    // A flex row is one band; its items sit side by side.
    let row = document(
        200.0,
        "",
        &[view("flex gap-[10pt]", &[text(1, "w-[50pt]"), text(1, "")])],
    );
    let units = row.units();
    assert_eq!(units.len(), 2);
    assert_close(units[0].fragment.y, units[1].fragment.y);
    assert_close(units[1].fragment.x - units[0].fragment.x, 60.0);
}

#[test]
fn flex_wrap_fits_items_whose_fractions_fill_the_line() {
    // `1/3` rounds up in `f32`, so three thirds sum to a hair over the
    // line; they still share one line.
    for class in ["w-1/3", "basis-1/3"] {
        let laid = document(
            90.0,
            "",
            &[view(
                "flex flex-wrap",
                &[text(1, class), text(1, class), text(1, class)],
            )],
        );
        assert_eq!(
            band_items(&laid, "pages[0].children[0]"),
            [vec![0, 1, 2]],
            "{class}"
        );
    }
}

#[test]
fn bands_keep_document_order_when_margins_or_empty_items_offset_them() {
    // One flex line: the first item's margin puts its empty box at the
    // bottom of the line, where the stretched second item ends.
    let row = document(
        90.0,
        "",
        &[view("flex", &[view("mt-[8pt]", &[empty()]), empty()])],
    );
    assert_eq!(band_items(&row, "pages[0].children[0]"), [vec![0, 1]]);
    // Flex-wrap lines are the measured lines, whatever the offsets in them.
    let wrap = document(
        90.0,
        "",
        &[view(
            "flex flex-wrap items-start",
            &[
                text(1, "mt-[20pt] w-[60pt]"),
                text(1, "w-[60pt]"),
                text(1, "w-[150pt]"),
            ],
        )],
    );
    assert_eq!(
        band_items(&wrap, "pages[0].children[0]"),
        [vec![0, 1], vec![2]]
    );
    // A grid row keeps an empty item that sits on its bottom edge.
    let grid = document(
        90.0,
        "",
        &[view(
            "grid grid-cols-2",
            &[
                view("h-[0pt] mt-[18pt]", &[empty()]),
                text(1, ""),
                text(1, ""),
                text(1, ""),
            ],
        )],
    );
    assert_eq!(
        band_items(&grid, "pages[0].children[0]"),
        [vec![0, 1], vec![2, 3]]
    );
    // An item spanning two rows joins them.
    let spanning = document(
        90.0,
        "",
        &[view(
            "grid grid-cols-2",
            &[
                text(3, "row-span-2"),
                text(1, ""),
                text(1, ""),
                text(1, ""),
                text(1, ""),
            ],
        )],
    );
    assert_eq!(
        band_items(&spanning, "pages[0].children[0]"),
        [vec![0, 1, 2], vec![3, 4]]
    );
    for laid in [&row, &wrap, &grid, &spanning] {
        invariants::check(laid).unwrap();
    }
}

/// A view with `dir` and children.
fn directed_view(dir: &str, class: &str, children: &[String]) -> String {
    format!(
        r#"{{"t":"view","dir":"{dir}","className":"{class}","children":[{}]}}"#,
        children.join(",")
    )
}

#[test]
fn right_to_left_bands_keep_lines_and_rows_whole() {
    // Right to left, the second item of a line sits left of the first:
    // that is no wrap, even when the items' boxes do not overlap
    // vertically (asymmetric margins).
    for dir in ["ltr", "rtl"] {
        let wrap = document(
            90.0,
            "",
            &[directed_view(
                dir,
                "flex flex-wrap items-start",
                &[
                    text(1, "mt-[20pt] w-[60pt]"),
                    text(1, "w-[60pt]"),
                    text(1, "w-[150pt]"),
                ],
            )],
        );
        assert_eq!(
            band_items(&wrap, "pages[0].children[0]"),
            [vec![0, 1], vec![2]],
            "{dir}"
        );
        let reversed = document(
            90.0,
            "",
            &[directed_view(
                dir,
                "flex flex-row-reverse flex-wrap items-start",
                &[
                    text(1, "mt-[20pt] w-[60pt]"),
                    text(1, "w-[60pt]"),
                    text(1, "w-[150pt]"),
                ],
            )],
        );
        assert_eq!(
            band_items(&reversed, "pages[0].children[0]"),
            [vec![0, 1], vec![2]],
            "{dir} reversed"
        );
        let grid = document(
            90.0,
            "",
            &[directed_view(
                dir,
                "grid grid-cols-2",
                &[
                    view("h-[0pt] mt-[18pt]", &[empty()]),
                    text(1, ""),
                    text(1, ""),
                    text(1, ""),
                ],
            )],
        );
        assert_eq!(
            band_items(&grid, "pages[0].children[0]"),
            [vec![0, 1], vec![2, 3]],
            "{dir} grid"
        );
        for laid in [&wrap, &reversed, &grid] {
            invariants::check(laid).unwrap();
        }
    }
    // A page break never falls inside a right-to-left flex line: the line
    // of 38 pt moves to the next page whole.
    let laid = document(
        50.0,
        "",
        &[
            text(1, ""),
            directed_view(
                "rtl",
                "flex flex-wrap items-start",
                &[text(1, "mt-[20pt] w-[60pt]"), text(1, "w-[60pt]")],
            ),
        ],
    );
    let first = laid.node("pages[0].children[1].children[0]");
    let second = laid.node("pages[0].children[1].children[1]");
    assert_eq!(laid.pages_of(first), [1]);
    assert_eq!(laid.pages_of(second), [1]);
    // Right to left, the first item is the right one.
    let first_x = laid.units_of(first)[0].fragment.x;
    let second_x = laid.units_of(second)[0].fragment.x;
    assert_close(first_x, 140.0);
    assert_close(second_x, 80.0);
    invariants::check(&laid).unwrap();
}

#[test]
fn flex_columns_fragment_between_and_inside_items() {
    let laid = document(
        130.0,
        "flex flex-col gap-[4pt]",
        &[text(3, ""), text(6, "")],
    );
    let second = laid.node("pages[0].children[1]");
    // 3 lines and the 4 pt gap leave 72 pt: four lines, two continue.
    assert_eq!(laid.line_fragments(second), [(0, 0..4), (1, 4..6)]);
}

#[test]
fn pages_without_content_render_once() {
    let empty = lay_out(r#"{"v":1,"pages":[{},{"children":[{"t":"view"}]}]}"#);
    assert_eq!(empty.page_count(), 2);
    // A trailing forced break does not add an empty page.
    let trailing = document(90.0, "", &[text(1, ""), view("break-after-page", &[])]);
    assert_eq!(trailing.page_count(), 1);
}

#[test]
fn page_templates_repeat_their_padding_and_size() {
    let laid = lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":100}},"className":"pt-[10pt] pb-[20pt]","children":[{}]}},{{"size":"A5","children":[{}]}}]}}"#,
        text(10, ""),
        text(1, "")
    ));
    // 70 pt of content per page: three lines each.
    assert_eq!(laid.page_count(), 5);
    let node = laid.node("pages[0].children[0]");
    assert_eq!(
        laid.line_fragments(node),
        [(0, 0..3), (1, 3..6), (2, 6..8), (3, 8..10)]
    );
    for unit in laid.units_of(node) {
        assert_close(unit.fragment.y, 10.0);
    }
    assert_eq!(laid.pagination.pages[4].template, 1);
}

#[test]
fn generated_pages_count_against_the_page_limit() {
    let limits = Limits {
        max_pages: 2,
        ..Limits::default()
    };
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":90}},"children":[{}]}}]}}"#,
        text(20, "")
    );
    let error = try_lay_out(&json, &limits).err().expect("too many pages");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
}

#[test]
fn text_transform_and_letter_spacing_reach_the_text_pipeline() {
    let laid = lay_out(
        r#"{"v":1,"pages":[{"children":[
            {"t":"text","text":"Straße groß","className":"uppercase"},
            {"t":"view","className":"capitalize","children":[
                {"t":"text","text":"hello wörld (again) o'neil 2nd"}]},
            {"t":"text","text":"MiXeD","className":"lowercase tracking-[2pt]"},
            {"t":"text","text":"mixed"}
        ]}]}"#,
    );
    let text = |path: &str| {
        let id = laid.node(path);
        laid.tree
            .text(id)
            .map(|leaf| (leaf.shaped().paragraph.text.clone(), leaf.lines.width))
    };
    assert_eq!(text("pages[0].children[0]").unwrap().0, "STRASSE GROSS");
    assert_eq!(
        text("pages[0].children[1].children[0]").unwrap().0,
        "Hello Wörld (Again) O'neil 2nd"
    );
    let (spaced, spaced_width) = text("pages[0].children[2]").unwrap();
    let (plain, plain_width) = text("pages[0].children[3]").unwrap();
    assert_eq!(spaced, plain);
    assert_close(spaced_width - plain_width, 5.0 * 2.0);
}

#[test]
fn positioned_boxes_go_with_the_first_fragment_of_their_containing_block() {
    let mut children: Vec<String> = (0..6).map(|_| text(2, "")).collect();
    children.push(view("absolute top-0 right-0 w-[10pt] h-[10pt]", &[]));
    for layout in ["", "grid grid-cols-2 gap-y-[10pt]"] {
        let laid = document(90.0, "", &[view(&format!("relative {layout}"), &children)]);
        assert!(laid.page_count() > 1);
        let positioned = laid.node("pages[0].children[0].children[6]");
        let pages: Vec<usize> = laid
            .pagination
            .pages
            .iter()
            .enumerate()
            .filter(|(_, page)| {
                page.fragments
                    .iter()
                    .any(|fragment| fragment.node == positioned)
            })
            .map(|(index, _)| index)
            .collect();
        assert_eq!(pages, [0], "{layout}");
    }
}

#[test]
fn markers_of_positioned_boxes_count_on_the_page_that_paints_them() {
    // The positioned box sits in a fixed-height box that moves to page 2,
    // but it goes with its containing block's first fragment on page 1.
    let positioned = r#"{"t":"view","className":"absolute top-0 left-0","markers":[{"name":"chapter","value":"C"}],"children":[{"t":"text","text":"C"}]}"#;
    let laid = document(
        90.0,
        "",
        &[view(
            "relative",
            &[text(4, ""), view("h-[36pt]", &[positioned.to_owned()])],
        )],
    );
    assert_eq!(laid.page_count(), 2);
    let markers = |page: usize| {
        let values = &laid.facts.pages[page].markers[0];
        [&values.entry, &values.first, &values.last].map(|value| value.as_deref())
    };
    assert_eq!(markers(0), [None, Some("C"), Some("C")]);
    assert_eq!(markers(1), [Some("C"), None, None]);
}
