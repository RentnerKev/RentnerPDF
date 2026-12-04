//! Long tables: rows that split across pages (`splitRows`) and boxes
//! positioned against a table or a cell, read from the page fragments and
//! the display list.

use serde_json::{Value, json};

use super::super::paginate::FragmentKind;
use super::{Laid, assert_close, invariants, lay_out};
use crate::display::{DisplayItem, DisplayList};

fn text(text: &str) -> Value {
    json!({ "t": "text", "text": text })
}

fn cell(children: Vec<Value>) -> Value {
    json!({ "t": "cell", "children": children })
}

fn row(cells: Vec<Value>) -> Value {
    json!({ "t": "row", "children": cells })
}

/// A document with one page of 200 × `height` points without padding and
/// 10 pt text on 12 pt lines.
fn document(height: f32, children: Vec<Value>) -> String {
    json!({
        "v": 1,
        "pages": [{
            "size": { "width": 200, "height": height },
            "className": "text-[10pt] leading-[12pt]",
            "children": children,
        }],
    })
    .to_string()
}

/// Every glyph run showing `text`: its page, left edge and baseline.
fn glyphs(list: &DisplayList, text: &str) -> Vec<(usize, f32, f32)> {
    let mut found = Vec::new();
    for (index, page) in list.pages.iter().enumerate() {
        for item in &page.items {
            if let DisplayItem::Glyphs(run) = item
                && run.text == text
            {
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
    let mut rows = vec![json!({ "t": "row", "header": true, "children": [cell(vec![text("Head")])] })];
    rows.push(row(vec![cell(vec![
        text("Row 0"),
        // The cell is no containing block: the table is.
        json!({
            "t": "view",
            "className": "absolute top-0 right-0 w-[20pt]",
            "children": [text("B")],
        }),
    ])]));
    for index in 1..11 {
        rows.push(row(vec![cell(vec![text(&format!("Row {index}"))])]));
    }
    rows.push(row(vec![json!({
        "t": "cell",
        "className": "relative",
        "children": [
            text("Row 11"),
            json!({
                "t": "view",
                "className": "absolute bottom-0 right-0 w-[20pt]",
                "children": [text("C")],
            }),
        ],
    })]));
    let json = document(
        120.0,
        vec![
            text("Intro"),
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
        120.0,
        vec![json!({
            "t": "table",
            "children": [row(vec![cell(vec![
                text("Row"),
                json!({
                    "t": "view",
                    "className": "absolute bottom-0 left-0 w-[20pt]",
                    "children": [text("P")],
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
