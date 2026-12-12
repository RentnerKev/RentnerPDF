//! Long tables: rows that split across pages (`splitRows`) and boxes
//! positioned against a table or a cell, read from the page fragments and
//! the display list.

use serde_json::{Value, json};

use super::super::paginate::{FragmentKind, WrapReason};
use super::{Laid, assert_close, document, invariants, lay_out, row, text_node};
use crate::display::DisplayList;

fn cell(children: Vec<Value>) -> Value {
    json!({ "t": "cell", "children": children })
}

/// Every glyph run showing `text`: its page, left edge and baseline.
fn glyphs(list: &DisplayList, text: &str) -> Vec<(usize, f32, f32)> {
    let mut found = Vec::new();
    for (index, page) in list.pages.iter().enumerate() {
        for run in page.glyph_runs() {
            if run.text == text {
                found.push((index, run.x, run.baseline));
            }
        }
    }
    found
}

impl Laid {
    /// The positioned fragments of box `path`: page, x and y.
    fn positioned(&self, path: &str) -> Vec<(usize, f32, f32)> {
        let id = self.node(path);
        let mut found = Vec::new();
        for (index, page) in self.pagination.pages.iter().enumerate() {
            for fragment in &page.fragments {
                if fragment.node == id && fragment.kind == FragmentKind::Positioned {
                    found.push((index, fragment.x, fragment.y));
                }
            }
        }
        found
    }
}

#[test]
fn boxes_positioned_against_a_table_or_a_cell_stay_with_it_across_pages() {
    // Twelve body rows of 12 pt below a header: nine fit on the first
    // page, three continue below the repeated header.
    let mut rows =
        vec![json!({ "t": "row", "header": true, "children": [cell(vec![text_node("Head")])] })];
    rows.push(row(vec![cell(vec![
        text_node("Row 0"),
        // The cell is no containing block: the table is.
        json!({
            "t": "view",
            "className": "absolute top-0 right-0 w-[20pt]",
            "children": [text_node("B")],
        }),
    ])]));
    for index in 1..11 {
        rows.push(row(vec![cell(vec![text_node(&format!("Row {index}"))])]));
    }
    rows.push(row(vec![json!({
        "t": "cell",
        "className": "relative",
        "children": [
            text_node("Row 11"),
            json!({
                "t": "view",
                "className": "absolute bottom-0 right-0 w-[20pt]",
                "children": [text_node("C")],
            }),
        ],
    })]));
    let json = document(
        200.0,
        120.0,
        vec![
            text_node("Intro"),
            json!({ "t": "table", "className": "relative", "children": rows }),
        ],
    );
    let mut laid = lay_out(&json);
    assert_eq!(laid.page_count(), 2);
    // The table starts below the 12 pt intro; its badge goes with its first
    // fragment only, at the table's top right corner.
    let badge = "pages[0].children[1].children[1].children[0].children[1]";
    assert_eq!(laid.positioned(badge), [(0, 180.0, 12.0)]);
    invariants::check(&laid).unwrap();
    let list = laid.display();
    let b = glyphs(&list, "B");
    assert_eq!(b.len(), 1, "{b:?}");
    assert_eq!(b[0].0, 0);
    assert_close(b[0].1, 180.0);
    // The box anchored to the last row's cell sits at that cell's bottom
    // right corner on the second page, below the repeated header and
    // rows 9 and 10.
    let c = glyphs(&list, "C");
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].0, 1);
    assert_close(c[0].1, 180.0);
    let row_11 = glyphs(&list, "Row 11");
    assert_eq!(row_11.len(), 1);
    assert_eq!(row_11[0].0, 1);
    // Same line: the cell is one line tall.
    assert_close(c[0].2, row_11[0].2);
}

#[test]
fn boxes_positioned_in_cells_reach_the_page_without_a_positioned_ancestor() {
    // No `relative` anywhere: the page is the containing block.
    let json = document(
        200.0,
        120.0,
        vec![json!({
            "t": "table",
            "children": [row(vec![cell(vec![
                text_node("Row"),
                json!({
                    "t": "view",
                    "className": "absolute bottom-0 left-0 w-[20pt]",
                    "children": [text_node("P")],
                }),
            ])])],
        })],
    );
    let mut laid = lay_out(&json);
    let list = laid.display();
    let p = glyphs(&list, "P");
    assert_eq!(p.len(), 1, "{p:?}");
    assert_close(p[0].1, 0.0);
    // At the bottom of the page, 12 pt line: the baseline is in the last line.
    assert!(p[0].2 > 108.0 && p[0].2 < 120.0, "{p:?}");
}

/// A text of one line per label.
fn lines(labels: impl IntoIterator<Item = String>) -> Value {
    text_node(&labels.into_iter().collect::<Vec<_>>().join("\n"))
}

/// `count` labels `prefix1`, `prefix2`, ….
fn labels(prefix: &str, count: usize) -> Vec<String> {
    (1..=count).map(|line| format!("{prefix}{line}")).collect()
}

/// A `splitRows` table (or not) with a header row, "Row 0", a row whose
/// first cell has `tall` lines (A1, A2, …) and second three (B1 to B3),
/// and "Row 2".
fn split_table(split: bool, tall: usize, extra: Value) -> Value {
    let mut table = json!({
        "t": "table",
        "children": [
            { "t": "row", "header": true, "children": [cell(vec![text_node("Head")]), cell(vec![text_node("H2")])] },
            row(vec![cell(vec![text_node("Row 0")]), cell(vec![])]),
            row(vec![cell(vec![lines(labels("A", tall))]), cell(vec![lines(labels("B", 3))])]),
            row(vec![cell(vec![text_node("Row 2")]), cell(vec![])]),
        ],
    });
    if split {
        table["splitRows"] = json!(true);
    }
    if let (Some(table), Some(extra)) = (table.as_object_mut(), extra.as_object()) {
        table.extend(extra.clone());
    }
    table
}

impl Laid {
    /// The box fragments of `path`: page, y, height, first and last.
    fn boxes(&self, path: &str) -> Vec<(usize, f32, f32, bool, bool)> {
        let id = self.node(path);
        let mut found = Vec::new();
        for (index, page) in self.pagination.pages.iter().enumerate() {
            for fragment in &page.fragments {
                if fragment.node == id
                    && let FragmentKind::Box { first, last } = fragment.kind
                {
                    found.push((index, fragment.y, fragment.height, first, last));
                }
            }
        }
        found
    }
}

fn assert_box(actual: (usize, f32, f32, bool, bool), expected: (usize, f32, f32, bool, bool)) {
    assert_eq!(
        (actual.0, actual.3, actual.4),
        (expected.0, expected.3, expected.4),
        "{actual:?}"
    );
    assert_close(actual.1, expected.1);
    assert_close(actual.2, expected.2);
}

#[test]
fn tall_rows_split_across_pages_below_the_repeated_header() {
    let json = document(200.0, 120.0, vec![split_table(true, 12, json!({}))]);
    let mut laid = lay_out(&json);
    assert_eq!(laid.page_count(), 2);
    invariants::check(&laid).unwrap();
    // Page 1: the header, row 0 and 8 lines of the tall row (96 pt); page 2:
    // the header again, the last 4 lines and row 2.
    let tall = "pages[0].children[0].children[2]";
    let boxes = laid.boxes(tall);
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    assert_box(boxes[0], (0, 24.0, 96.0, true, false));
    assert_box(boxes[1], (1, 12.0, 48.0, false, true));
    // The short cell ended on page 1; its box goes on to the row's end.
    let short = laid.boxes(&format!("{tall}.children[1]"));
    assert_eq!(short.len(), 2, "{short:?}");
    assert_box(short[0], (0, 24.0, 96.0, true, false));
    assert_box(short[1], (1, 12.0, 48.0, false, true));
    let list = laid.display();
    let page_of = |text: &str| {
        let found = glyphs(&list, text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        found[0]
    };
    assert_eq!(page_of("A8").0, 0);
    assert_eq!(page_of("B3").0, 0);
    let a9 = page_of("A9");
    assert_eq!(a9.0, 1);
    // Right below the repeated header, in reading order before row 2.
    assert!(a9.2 > 12.0 && a9.2 < 24.0, "{a9:?}");
    let row_2 = page_of("Row 2");
    assert_eq!(row_2.0, 1);
    assert_close(row_2.2 - page_of("A12").2, 12.0);
    let heads = glyphs(&list, "Head");
    assert_eq!(heads.iter().map(|head| head.0).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn without_split_rows_a_tall_row_moves_to_the_next_page_whole() {
    // Eight lines (96 pt) do not fit below the header and row 0 (86 pt
    // left): the default keeps the row whole on the next page.
    let json = document(200.0, 110.0, vec![split_table(false, 8, json!({}))]);
    let laid = lay_out(&json);
    invariants::check(&laid).unwrap();
    let tall = laid.boxes("pages[0].children[0].children[2]");
    assert_eq!(tall.len(), 1, "{tall:?}");
    assert_box(tall[0], (1, 12.0, 96.0, true, true));
}

#[test]
fn rows_that_avoid_breaks_inside_stay_whole_when_they_fit_on_a_page() {
    let mut table = split_table(true, 8, json!({}));
    table["children"][2]["className"] = json!("break-inside-avoid");
    let json = document(200.0, 110.0, vec![table]);
    let laid = lay_out(&json);
    invariants::check(&laid).unwrap();
    let tall = laid.boxes("pages[0].children[0].children[2]");
    assert_eq!(tall.len(), 1, "{tall:?}");
    assert_box(tall[0], (1, 12.0, 96.0, true, true));
    // Taller than a page, it splits anyway.
    let mut table = split_table(true, 12, json!({}));
    table["children"][2]["className"] = json!("break-inside-avoid");
    let laid = lay_out(&document(200.0, 110.0, vec![table]));
    invariants::check(&laid).unwrap();
    assert_eq!(laid.boxes("pages[0].children[0].children[2]").len(), 2);
}

#[test]
fn rows_that_avoid_breaks_inside_split_when_no_page_fits_them_below_the_header() {
    // Nine lines (108 pt) fit on a 110 pt page, but not below the 12 pt
    // header the table repeats there: moved on, the row would overflow
    // that page, so it splits instead.
    let mut table = split_table(true, 9, json!({}));
    table["children"][2]["className"] = json!("break-inside-avoid");
    let laid = lay_out(&document(200.0, 110.0, vec![table]));
    invariants::check(&laid).unwrap();
    let path = "pages[0].children[0].children[2]";
    let row = laid.node(path);
    assert!(!laid.has_diagnostic(row, WrapReason::ForcedOversize));
    assert!(laid.has_diagnostic(row, WrapReason::KeepTogetherTooTall));
    let tall = laid.boxes(path);
    assert_eq!(tall.len(), 2, "{tall:?}");
    // Seven lines below the header and row 0, two below the repeated header.
    assert_box(tall[0], (0, 24.0, 86.0, true, false));
    assert_box(tall[1], (1, 12.0, 24.0, false, true));

    // As the first body row, it splits below the header on the table's
    // first page; two lines go on as widows.
    let mut table = split_table(true, 9, json!({}));
    table["children"][2]["className"] = json!("break-inside-avoid");
    if let Some(rows) = table["children"].as_array_mut() {
        rows.remove(1);
    }
    let laid = lay_out(&document(200.0, 110.0, vec![table]));
    invariants::check(&laid).unwrap();
    let path = "pages[0].children[0].children[1]";
    assert!(!laid.has_diagnostic(laid.node(path), WrapReason::ForcedOversize));
    let tall = laid.boxes(path);
    assert_eq!(tall.len(), 2, "{tall:?}");
    assert_box(tall[0], (0, 12.0, 98.0, true, false));
    assert_box(tall[1], (1, 12.0, 24.0, false, true));
}

#[test]
fn split_rows_keep_their_top_inset_on_the_first_part_and_their_bottom_inset_on_the_last() {
    let mut table = split_table(true, 12, json!({}));
    table["children"][2]["className"] = json!("pt-[4pt] pb-[6pt]");
    let mut laid = lay_out(&document(200.0, 120.0, vec![table]));
    invariants::check(&laid).unwrap();
    let tall = "pages[0].children[0].children[2]";
    let boxes = laid.boxes(tall);
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    // Page 1: the cells start below the top padding, seven lines fit.
    assert_box(boxes[0], (0, 24.0, 96.0, true, false));
    // Page 2: five lines right below the repeated header, then the bottom
    // padding.
    assert_box(boxes[1], (1, 12.0, 66.0, false, true));
    // The cells stretch to the row's content box.
    let short = laid.boxes(&format!("{tall}.children[1]"));
    assert_eq!(short.len(), 2, "{short:?}");
    assert_box(short[0], (0, 28.0, 92.0, true, false));
    assert_box(short[1], (1, 12.0, 60.0, false, true));
    let list = laid.display();
    let page_of = |text: &str| {
        let found = glyphs(&list, text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        found[0]
    };
    let a8 = page_of("A8");
    assert_eq!(a8.0, 1);
    assert!(a8.2 > 12.0 && a8.2 < 24.0, "{a8:?}");
    // Row 2 starts below the bottom padding.
    assert_close(page_of("Row 2").2 - page_of("A12").2, 18.0);
}

#[test]
fn hidden_rows_of_split_tables_are_never_placed() {
    // The hidden row is too tall for the rest of the first page, where a
    // visible row would split.
    let mut table = split_table(true, 3, json!({}));
    if let Some(rows) = table["children"].as_array_mut() {
        rows.insert(
            3,
            json!({
                "t": "row",
                "className": "hidden",
                "children": [cell(vec![lines(labels("H", 12))]), cell(vec![text_node("Hidden")])],
            }),
        );
    }
    let mut laid = lay_out(&document(200.0, 120.0, vec![table]));
    let hidden = laid.node("pages[0].children[0].children[3]");
    for page in &laid.pagination.pages {
        for fragment in &page.fragments {
            assert!(
                !laid.contains(hidden, fragment.node),
                "{}",
                laid.tree.path(fragment.node)
            );
        }
    }
    let list = laid.display();
    assert!(glyphs(&list, "H1").is_empty());
    assert!(glyphs(&list, "Hidden").is_empty());
    // Row 2 follows the tall row on the first page.
    let row_2 = glyphs(&list, "Row 2");
    assert_eq!(row_2.len(), 1, "{row_2:?}");
    assert_eq!(row_2[0].0, 0);
}

#[test]
fn split_rows_count_once_in_the_running_totals() {
    // Summed second column: row 0 is 100, the tall row 250, row 2 1000.
    let mut table = split_table(
        true,
        12,
        json!({
            "columns": [{}, { "sum": true }],
            "runningTotals": { "carryForwardLabel": "Carried", "broughtForwardLabel": "Brought" },
        }),
    );
    table["children"][1]["children"][1] = json!({ "t": "cell", "value": 100 });
    table["children"][2]["children"][1] = json!({ "t": "cell", "value": 250 });
    table["children"][3]["children"][1] = json!({ "t": "cell", "value": 1000 });
    let json = document(200.0, 120.0, vec![table]);
    let laid = lay_out(&json);
    assert_eq!(laid.page_count(), 2);
    invariants::check(&laid).unwrap();
    let totals: Vec<(usize, Vec<i128>)> = laid
        .pagination
        .pages
        .iter()
        .enumerate()
        .flat_map(|(page, fragments)| {
            fragments
                .fragments
                .iter()
                .filter_map(move |fragment| match &fragment.kind {
                    FragmentKind::Totals { sums, .. } => Some((page, sums.to_vec())),
                    _ => None,
                })
        })
        .collect();
    // Carried forward on page 1, brought forward on page 2: the split row
    // counts where it starts.
    assert_eq!(totals, [(0, vec![0, 350]), (1, vec![0, 350])]);
    // The tall row ends 12 pt above the carried-forward row it reserved.
    let tall = laid.boxes("pages[0].children[0].children[2]");
    assert_box(tall[0], (0, 24.0, 84.0, true, false));
}

#[test]
fn split_rows_follow_odd_and_even_page_layouts() {
    // Odd pages: a two-line header and the inner margin on the left; even
    // pages: a one-line header, the margins swapped.
    let json = json!({
        "v": 1,
        "pages": [{
            "size": { "width": 200, "height": 120 },
            "className": "pl-[30pt] pr-[10pt] text-[10pt] leading-[12pt]",
            "mirrorMargins": true,
            "odd": { "header": text_node("Odd\nheader") },
            "even": { "header": text_node("Even") },
            "children": [split_table(true, 20, json!({}))],
        }],
    })
    .to_string();
    let mut laid = lay_out(&json);
    invariants::check(&laid).unwrap();
    assert_eq!(laid.page_count(), 3);
    let tall = laid.boxes("pages[0].children[0].children[2]");
    assert_eq!(tall.len(), 3, "{tall:?}");
    // 120 pt minus the 24 pt header, the table header and row 0: 6 lines.
    assert_box(tall[0], (0, 48.0, 72.0, true, false));
    // Page 2: 12 pt header, 12 pt table header, 8 lines.
    assert_box(tall[1], (1, 24.0, 96.0, false, false));
    // Page 3: the rest, 6 lines.
    assert_box(tall[2], (2, 36.0, 72.0, false, true));
    let list = laid.display();
    let first = |text: &str| glyphs(&list, text)[0];
    assert_eq!(first("A6").0, 0);
    assert_eq!(first("A7").0, 1);
    assert_eq!(first("A15").0, 2);
    // The content box moves 20 pt to the left on the even page.
    assert_close(first("A6").1, 30.0);
    assert_close(first("A7").1, 10.0);
    assert_close(first("A15").1, 30.0);
}
