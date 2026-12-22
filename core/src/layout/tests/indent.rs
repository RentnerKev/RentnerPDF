//! `indent-*`: where the first line of a paragraph starts, how much text it
//! holds, and which lines stay where they are.

use serde_json::{Value, json};

use super::{BoxId, Laid, assert_close, document, lay_out, view};
use crate::display::DisplayItem;

const PROSE: &str = "The first line of a paragraph starts a little further in, so the reader \
                     sees where the next thought begins without a gap between the paragraphs.";
const HEBREW: &str = "שלום עולם זהו משפט ארוך מספיק כדי להישבר לכמה שורות בתוך התיבה הצרה הזאת";

fn text(text: impl Into<Value>, class: &str) -> Value {
    json!({ "t": "text", "text": text.into(), "className": class })
}

/// A line's left and right edge in its content box and its first and last
/// text offset.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    left: f32,
    right: f32,
    text: std::ops::Range<usize>,
}

fn lines_of(laid: &Laid, node: BoxId) -> Vec<Placed> {
    let leaf = laid.tree.text(node).expect("a text");
    leaf.lines
        .lines
        .iter()
        .map(|line| Placed {
            left: line.x,
            right: line.x + line.width,
            text: line.text.clone(),
        })
        .collect()
}

/// The lines of `node` as the only child of a page `width` wide.
fn lines(width: f32, node: Value) -> Vec<Placed> {
    let laid = lay_out(&document(width, 400.0, vec![node]));
    lines_of(&laid, laid.node("pages[0].children[0]"))
}

#[test]
fn the_first_line_moves_in_and_holds_less() {
    for wrap in ["text-wrap", "text-balance", "text-pretty", "wrap-anywhere"] {
        let plain = lines(200.0, text(PROSE, wrap));
        let indented = lines(200.0, text(PROSE, &format!("{wrap} indent-[60pt]")));
        assert_close(indented[0].left, 60.0);
        assert!(indented.len() > 2, "{wrap}: {indented:?}");
        for line in &indented {
            assert!(line.right <= 200.01, "{wrap}: {line:?}");
        }
        for line in &indented[1..] {
            assert_eq!(line.left, 0.0, "{wrap}: {line:?}");
        }
        assert!(
            indented[0].text.end < plain[0].text.end,
            "{wrap}: {indented:?}"
        );
    }
}

#[test]
fn lines_after_a_forced_break_are_not_indented() {
    let lines = lines(200.0, text("One\nTwo\nThree", "indent-4"));
    let left: Vec<f32> = lines.iter().map(|line| line.left).collect();
    assert_eq!(left, [12.0, 0.0, 0.0]);
}

#[test]
fn right_to_left_lines_start_further_left() {
    let mut node = text(HEBREW, "indent-[30pt]");
    node["dir"] = json!("rtl");
    for node in [node, text(HEBREW, "indent-[30pt]")] {
        let lines = lines(150.0, node);
        assert!(lines.len() > 2, "{lines:?}");
        assert_close(lines[0].right, 120.0);
        assert!(lines[0].left >= -0.01);
        for line in &lines[1..] {
            assert_close(line.right, 150.0);
        }
    }
}

#[test]
fn alignment_uses_the_room_the_indent_leaves() {
    let aligned = |class: &str| {
        let lines = lines(200.0, text("Word", &format!("indent-[40pt] {class}")));
        (lines[0].left, lines[0].right)
    };
    let (start, end) = aligned("text-left");
    let width = end - start;
    assert_close(start, 40.0);
    assert_close(aligned("text-center").0, 40.0 + (160.0 - width) / 2.0);
    assert_close(aligned("text-right").1, 200.0);

    for wrap in ["", "text-pretty"] {
        let justified = lines(
            200.0,
            text(PROSE, &format!("text-justify indent-[40pt] {wrap}")),
        );
        let last = justified.len() - 1;
        assert_close(justified[0].left, 40.0);
        for line in &justified[..last] {
            assert_close(line.right, 200.0);
        }
    }
}

#[test]
fn a_negative_indent_moves_the_line_out_and_gives_it_room() {
    let plain = lines(200.0, text(PROSE, ""));
    let hanging = lines(200.0, text(PROSE, "-indent-[60pt]"));
    assert_close(hanging[0].left, -60.0);
    assert!(hanging[0].right <= 200.01);
    assert!(hanging[0].text.end > plain[0].text.end);
    assert_eq!(hanging[1].left, 0.0);

    // The usual hanging indent: padding on every line, less on the first.
    let laid = lay_out(&document(
        200.0,
        400.0,
        vec![text(PROSE, "pl-[20pt] -indent-[20pt]")],
    ));
    let node = laid.node("pages[0].children[0]");
    let placed = lines_of(&laid, node);
    assert_close(
        laid.tree.node(node).layout.padding.left + placed[0].left,
        0.0,
    );
}

#[test]
fn a_percentage_takes_the_width_of_the_paragraph() {
    let relative = lines(200.0, text(PROSE, "indent-[25%]"));
    assert_eq!(relative, lines(200.0, text(PROSE, "indent-[50pt]")));

    // It does not widen a box that is as wide as its content, whose text
    // then needs a second line, as in browsers.
    let boxed = |class: &str| {
        let row: Value = serde_json::from_str(&view(
            "flex flex-row",
            &[text("Two words", class).to_string()],
        ))
        .expect("a view");
        let laid = lay_out(&document(200.0, 400.0, vec![row]));
        let node = laid.node("pages[0].children[0].children[0]");
        let size = laid.tree.node(node).layout.size;
        (size.width, size.height, lines_of(&laid, node).len())
    };
    let (width, height, _) = boxed("");
    assert_eq!(boxed("indent-[50%]"), (width, 2.0 * height, 2));
    let (indented, one_line, count) = boxed("indent-[30pt]");
    assert_close(indented, width + 30.0);
    assert_eq!((one_line, count), (height, 1));
}

#[test]
fn descendants_inherit_the_computed_indent() {
    let nested = |outer: &str, class: &str| {
        let inner = text("Word", class);
        let node: Value = serde_json::from_str(&view(outer, &[inner.to_string()])).expect("a view");
        let laid = lay_out(&document(200.0, 400.0, vec![node]));
        lines_of(&laid, laid.node("pages[0].children[0].children[0]"))[0].left
    };
    assert_close(nested("indent-4", ""), 12.0);
    assert_close(nested("indent-4", "indent-0"), 0.0);
    // `em` takes the font size of the box that sets it, a percentage the
    // width of each paragraph.
    assert_close(nested("text-[10pt] indent-[2em]", "text-[20pt]"), 20.0);
    assert_close(nested("w-[100pt] indent-[10%]", "w-[50pt]"), 5.0);
}

#[test]
fn the_rest_of_a_split_paragraph_is_not_indented_again() {
    let mut laid = lay_out(&document(
        200.0,
        40.0,
        vec![text(PROSE, "indent-[24pt] widows-1 orphans-1")],
    ));
    assert!(laid.page_count() > 1);
    let starts: Vec<f32> = laid
        .display()
        .pages
        .iter()
        .map(|page| page.glyph_runs().next().expect("a line").x)
        .collect();
    assert_close(starts[0], 24.0);
    assert!(starts[1..].iter().all(|x| *x == 0.0), "{starts:?}");
}

#[test]
fn inline_boxes_move_with_the_line() {
    let parts = json!([
        { "t": "span", "className": "bg-[#ff0000]", "text": "Marked" },
        " and plain"
    ]);
    let left = |class: &str| {
        let mut laid = lay_out(&document(200.0, 400.0, vec![text(parts.clone(), class)]));
        let list = laid.display();
        let mut rects = list.pages[0].items.iter().filter_map(|item| match item {
            DisplayItem::Rect(rect) => Some(rect.x),
            _ => None,
        });
        rects.next().expect("a background")
    };
    assert_close(left("indent-[18pt]") - left(""), 18.0);
}

#[test]
fn cut_text_and_placeholders_keep_the_indent() {
    let cut = lines(100.0, text(PROSE, "truncate indent-[40pt]"));
    assert_eq!(cut.len(), 1);
    assert_close(cut[0].left, 40.0);
    assert!(cut[0].right <= 100.01 && cut[0].right > 80.0, "{cut:?}");

    let clamped = lines(100.0, text(PROSE, "line-clamp-2 indent-[40pt]"));
    assert_eq!(clamped.len(), 2);
    assert_close(clamped[0].left, 40.0);
    assert_eq!(clamped[1].left, 0.0);

    let page = text(json!(["Page ", { "t": "pageNumber" }]), "indent-[40pt]");
    let mut laid = lay_out(&document(100.0, 400.0, vec![page]));
    let list = laid.display();
    let run = list.pages[0].glyph_runs().next().expect("a text");
    assert_close(run.x, 40.0);
}

#[test]
fn table_cells_and_narrow_boxes_fit_their_first_line() {
    // Columns share the table's width in proportion to their content.
    let cell = |class: &str| json!({ "t": "cell", "children": [text("Wide enough", class)] });
    let table = json!({ "t": "table", "children": [
        { "t": "row", "children": [cell("indent-[30pt]"), cell("")] }
    ] });
    let laid = lay_out(&document(400.0, 400.0, vec![table]));
    let width = |column: usize| {
        let path = format!("pages[0].children[0].children[0].children[{column}]");
        laid.tree.node(laid.node(&path)).layout.size.width
    };
    let content = lines(400.0, text("Wide enough", ""))[0].right;
    assert_close(width(0) * content, width(1) * (content + 30.0));

    // The narrowest box still holds the indent and the first word.
    let narrow = lines(200.0, text("Wide words", "w-min indent-[30pt]"));
    let plain = lines(200.0, text("Wide words", "w-min"));
    assert_eq!(narrow.len(), 2);
    assert_close(narrow[0].left, 30.0);
    assert_close(narrow[0].right - plain[0].right, 30.0);
}
