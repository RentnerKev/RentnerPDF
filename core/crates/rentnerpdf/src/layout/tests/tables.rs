//! Table scenarios: column sizing, spans and vertical alignment read from
//! the box layouts; repeated header and footer rows, running totals, keep
//! rules and forced rows read from the page fragments.

use serde_json::{Value, json};

use super::super::paginate::{FragmentKind, WrapReason};
use super::super::table::shape_totals;
use super::super::tree::{BoxId, BoxKind, BoxTree};
use super::{FONTS, Laid, STYLES, assert_close, lay_out, load_assets, text_context};
use crate::decode::decode;
use crate::limits::Limits;
use crate::parallel::Parallel;
use crate::style::style_document;
use crate::table::format_value;

fn text_cell(text: &str) -> Value {
    json!({ "t": "cell", "children": [{ "t": "text", "text": text }] })
}

fn row(cells: Vec<Value>) -> Value {
    json!({ "t": "row", "children": cells })
}

/// A document with one page of `width` × `height` points without padding.
fn document(width: f32, height: f32, children: Vec<Value>) -> String {
    json!({
        "v": 1,
        "pages": [{
            "size": { "width": width, "height": height },
            "className": "text-[10pt] leading-[12pt]",
            "children": children,
        }],
    })
    .to_string()
}

impl Laid {
    fn width(&self, id: BoxId) -> f32 {
        self.tree.node(id).layout.size.width
    }

    fn height(&self, id: BoxId) -> f32 {
        self.tree.node(id).layout.size.height
    }

    /// Pages on which box `id` has a fragment.
    fn fragment_pages(&self, id: BoxId) -> Vec<usize> {
        self.pagination
            .pages
            .iter()
            .enumerate()
            .filter(|(_, page)| page.fragments.iter().any(|fragment| fragment.node == id))
            .map(|(index, _)| index)
            .collect()
    }

    /// The running-total fragments per page: (page, row, sums).
    fn totals(&self) -> Vec<(usize, BoxId, Vec<i128>)> {
        let mut totals = Vec::new();
        for (index, page) in self.pagination.pages.iter().enumerate() {
            for fragment in &page.fragments {
                if let FragmentKind::Totals { sums, .. } = &fragment.kind {
                    totals.push((index, fragment.node, sums.to_vec()));
                }
            }
        }
        totals
    }
}

#[test]
fn columns_take_fixed_fr_and_auto_widths() {
    let json = document(
        400.0,
        300.0,
        vec![json!({
            "t": "table",
            "columns": [{ "width": 100 }, { "width": "auto" }, { "width": "1fr" }, { "width": "2fr" }],
            "children": [row(vec![text_cell("A"), text_cell("Bb"), text_cell("C"), text_cell("D")])],
        })],
    );
    let laid = lay_out(&json);
    let cell = |index: usize| {
        laid.node(&format!(
            "pages[0].children[0].children[0].children[{index}]"
        ))
    };
    assert_close(laid.width(laid.node("pages[0].children[0]")), 400.0);
    assert_close(laid.width(cell(0)), 100.0);
    let auto = laid.width(cell(1));
    assert!(auto > 5.0 && auto < 30.0, "auto column is {auto} wide");
    let rest = 300.0 - auto;
    assert_close(laid.width(cell(2)), rest / 3.0);
    assert_close(laid.width(cell(3)), rest * 2.0 / 3.0);
}

#[test]
fn a_column_is_never_narrower_than_its_longest_word() {
    let json = document(
        400.0,
        300.0,
        vec![json!({
            "t": "table",
            "columns": [{ "width": 5 }, { "width": "1fr" }],
            "children": [row(vec![text_cell("Kundennummer"), text_cell("x")])],
        })],
    );
    let laid = lay_out(&json);
    let first = laid.node("pages[0].children[0].children[0].children[0]");
    assert!(laid.width(first) > 40.0, "{}", laid.width(first));
}

#[test]
fn spans_cover_columns_and_rows() {
    let json = document(
        300.0,
        300.0,
        vec![json!({
            "t": "table",
            "className": "gap-x-[10pt] gap-y-[4pt]",
            "columns": [{ "width": 50 }, { "width": 60 }, { "width": 70 }],
            "children": [
                row(vec![
                    json!({ "t": "cell", "colSpan": 2, "children": [{ "t": "text", "text": "wide" }] }),
                    json!({ "t": "cell", "rowSpan": 2, "children": [{ "t": "text", "text": "tall" }] }),
                ]),
                row(vec![text_cell("a"), text_cell("b")]),
            ],
        })],
    );
    let laid = lay_out(&json);
    let wide = laid.node("pages[0].children[0].children[0].children[0]");
    let tall = laid.node("pages[0].children[0].children[0].children[1]");
    let below = laid.node("pages[0].children[0].children[1].children[1]");
    assert_close(laid.width(wide), 120.0);
    assert_close(laid.width(tall), 70.0);
    assert_close(laid.height(tall), 12.0 + 4.0 + 12.0);
    // The second row's cells skip the column the span covers.
    assert_close(laid.tree.node(below).layout.location.x, 60.0);
}

#[test]
fn cells_align_their_content_vertically() {
    let cell = |class: &str, text: &str| json!({ "t": "cell", "className": class, "children": [{ "t": "text", "text": text }] });
    let json = document(
        300.0,
        300.0,
        vec![json!({
            "t": "table",
            "columns": [{ "width": 60 }, { "width": 60 }, { "width": 60 }, { "width": 60 }],
            "children": [row(vec![
                cell("", "a"),
                cell("align-top", "b"),
                cell("align-bottom", "c"),
                cell("", "one two three four five six seven eight"),
            ])],
        })],
    );
    let laid = lay_out(&json);
    let cell = |index: usize| {
        laid.node(&format!(
            "pages[0].children[0].children[0].children[{index}]"
        ))
    };
    let row_height = laid.height(cell(3));
    assert!(row_height >= 36.0, "{row_height}");
    let offset = |index: usize| laid.tree.node(cell(index)).content_offset;
    assert_close(offset(0), (row_height - 12.0) / 2.0);
    assert_close(offset(1), 0.0);
    assert_close(offset(2), row_height - 12.0);
    assert_close(offset(3), 0.0);
}

/// A table of `rows` body rows of 12 pt with a header and a footer row on
/// pages with room for `fit` rows besides them.
fn long_table(rows: usize, extra: Value) -> String {
    let mut children = vec![json!({
        "t": "row", "header": true,
        "children": [{ "t": "cell", "children": [{ "t": "text", "text": "Item" }] },
                     { "t": "cell", "children": [{ "t": "text", "text": "Amount" }] }],
    })];
    for index in 0..rows {
        children.push(json!({
            "t": "row",
            "children": [
                { "t": "cell", "children": [{ "t": "text", "text": format!("Row {index}") }] },
                { "t": "cell", "value": 100 * (index as i64 + 1) },
            ],
        }));
    }
    children.push(json!({
        "t": "row", "footer": true,
        "children": [{ "t": "cell", "colSpan": 2, "children": [{ "t": "text", "text": "Footer" }] }],
    }));
    let mut table = json!({
        "t": "table",
        "columns": [{ "width": "1fr" }, { "width": 80, "sum": true, "align": "right",
                      "format": { "minorUnits": 2, "decimal": ",", "group": ".", "suffix": " €" } }],
        "children": children,
    });
    if let (Some(table), Some(extra)) = (table.as_object_mut(), extra.as_object()) {
        table.extend(extra.clone());
    }
    document(200.0, 120.0, vec![table])
}

#[test]
fn header_and_footer_rows_repeat_on_every_page() {
    let laid = lay_out(&long_table(20, json!({})));
    // 120 pt pages hold the header, the footer and 8 rows of 12 pt.
    assert_eq!(laid.page_count(), 3);
    let header = laid.node("pages[0].children[0].children[0]");
    let footer = laid.node("pages[0].children[0].children[21]");
    assert_eq!(laid.fragment_pages(header), vec![0, 1, 2]);
    assert_eq!(laid.fragment_pages(footer), vec![0, 1, 2]);
    for index in 1..=20 {
        let body = laid.node(&format!("pages[0].children[0].children[{index}]"));
        assert_eq!(laid.fragment_pages(body).len(), 1, "row {index}");
    }
    assert!(laid.has_diagnostic(
        laid.node("pages[0].children[0].children[9]"),
        WrapReason::DoesNotFit
    ));
}

#[test]
fn header_and_footer_rows_can_appear_once() {
    let laid = lay_out(&long_table(
        20,
        json!({ "repeatHeader": false, "repeatFooter": false }),
    ));
    let header = laid.node("pages[0].children[0].children[0]");
    let footer = laid.node("pages[0].children[0].children[21]");
    assert_eq!(laid.fragment_pages(header), vec![0]);
    assert_eq!(laid.fragment_pages(footer), vec![laid.page_count() - 1]);
}

#[test]
fn header_repetition_uses_ir_then_computed_style_then_default() {
    let limits = Limits::default();
    for data_rows in [None, Some(0)] {
        for (explicit, computed, expected) in [
            (None, None, true),
            (None, Some(false), false),
            (Some(true), Some(false), true),
            (Some(false), Some(true), false),
        ] {
            let mut table = json!({ "t": "table" });
            if let Some(rows) = data_rows {
                table["rows"] = json!(rows);
                table["columns"] = json!([{ "header": "Item" }]);
            } else {
                let mut header = row(vec![text_cell("Item")]);
                header["header"] = json!(true);
                table["children"] = json!([header]);
            }
            if let Some(explicit) = explicit {
                table["repeatHeader"] = json!(explicit);
            }
            let json = document(200.0, 120.0, vec![table]);
            let document = decode(json.as_bytes(), &[], &limits).expect("document");
            let assets = load_assets(&document, Vec::new(), &FONTS, &limits).expect("assets");
            let (mut styles, _) = style_document(&document, &STYLES, false).expect("styles");
            // The public utility only produces true. Set false directly
            // where the table builder reads its computed style.
            let id = styles.pages[0].nodes[0].computed;
            styles.pools.computed_mut(id).repeat_header = computed;
            let tree = BoxTree::build(
                &document,
                &styles,
                text_context(FONTS.registry(), &limits),
                Parallel::default(),
                &assets,
            )
            .expect("box tree");
            let repeat_header = tree.nodes.iter().find_map(|node| match &node.kind {
                BoxKind::Table(table) => Some(table.repeat_header),
                _ => None,
            });
            assert_eq!(
                repeat_header,
                Some(expected),
                "rows {data_rows:?}, IR {explicit:?}, style {computed:?}"
            );
        }
    }
}

#[test]
fn running_totals_carry_the_sums_to_the_next_page() {
    let laid = lay_out(&long_table(
        20,
        json!({ "runningTotals": { "carryForwardLabel": "Übertrag", "broughtForwardLabel": "Übertrag" } }),
    ));
    let totals = laid.totals();
    assert!(laid.page_count() >= 3);
    // A carried-forward row ends every page but the last; a brought-forward
    // row starts every page but the first, with the same sums.
    let mut placed_sum = 0_i128;
    let mut row = 1;
    for page in 0..laid.page_count() {
        let rows_on_page: Vec<usize> = (row..=20)
            .take_while(|index| {
                let id = laid.node(&format!("pages[0].children[0].children[{index}]"));
                laid.fragment_pages(id) == vec![page]
            })
            .collect();
        let page_totals: Vec<&(usize, BoxId, Vec<i128>)> = totals
            .iter()
            .filter(|(index, _, _)| *index == page)
            .collect();
        if page > 0 {
            assert_eq!(
                page_totals[0].2[1], placed_sum,
                "brought forward on page {page}"
            );
        }
        for index in &rows_on_page {
            placed_sum += 100 * *index as i128;
        }
        row += rows_on_page.len();
        if page + 1 < laid.page_count() {
            let carried = page_totals.last().expect("carried forward");
            assert_eq!(carried.2[1], placed_sum, "carried forward on page {page}");
        }
    }
    assert_eq!(row, 21, "every body row placed once");
    assert_eq!(placed_sum, (1..=20).map(|index| 100 * index).sum::<i128>());
}

#[test]
fn rows_taller_than_a_page_are_forced() {
    let tall = "word ".repeat(200);
    let json = document(
        200.0,
        120.0,
        vec![json!({
            "t": "table",
            "children": [row(vec![text_cell("before")]), row(vec![text_cell(&tall)]), row(vec![text_cell("after")])],
        })],
    );
    let laid = lay_out(&json);
    let tall_row = laid.node("pages[0].children[0].children[1]");
    assert_eq!(laid.fragment_pages(tall_row), vec![1]);
    assert!(laid.has_diagnostic(tall_row, WrapReason::ForcedOversize));
    assert_eq!(laid.page_count(), 3);
}

#[test]
fn rows_keep_with_the_next_row_and_force_breaks() {
    let mut children = Vec::new();
    for index in 0..12 {
        let class = match index {
            7 => "keep-with-next",
            10 => "break-before-page",
            _ => "",
        };
        children.push(json!({
            "t": "row", "className": class,
            "children": [{ "t": "cell", "children": [{ "t": "text", "text": format!("Row {index}") }] }],
        }));
    }
    // 96 pt pages hold eight rows: row 7 keeps with row 8, which does not fit.
    let laid = lay_out(&document(
        200.0,
        96.0,
        vec![json!({ "t": "table", "children": children })],
    ));
    let page_of = |index: usize| {
        laid.fragment_pages(laid.node(&format!("pages[0].children[0].children[{index}]")))[0]
    };
    assert_eq!(page_of(6), 0);
    assert_eq!(page_of(7), 1);
    assert_eq!(page_of(8), 1);
    assert_eq!(page_of(9), 1);
    assert_eq!(page_of(10), 2);
    assert!(laid.has_diagnostic(
        laid.node("pages[0].children[0].children[7]"),
        WrapReason::KeepWithNext
    ));
}

fn text_of(laid: &Laid, id: BoxId) -> String {
    laid.tree
        .node(id)
        .text()
        .map(|leaf| leaf.shaped().paragraph.text.clone())
        .unwrap_or_default()
}

#[test]
fn value_cells_and_running_totals_show_formatted_numbers() {
    let mut laid = lay_out(&long_table(
        20,
        json!({ "runningTotals": { "carryForwardLabel": "Übertrag", "broughtForwardLabel": "Vortrag" } }),
    ));
    let cell = laid.node("pages[0].children[0].children[1].children[1]");
    let text = laid.tree.node(cell).children[0];
    assert_eq!(
        laid.tree.path(text),
        "pages[0].children[0].children[1].children[1].value"
    );
    assert_eq!(text_of(&laid, text), "1,00 €");

    let texts = shape_totals(
        &laid.tree,
        &mut laid.pagination,
        super::text_context(super::FONTS.registry(), &crate::limits::Limits::default()),
    )
    .expect("shaped");
    let fragments: Vec<(BoxId, Vec<i128>, std::ops::Range<usize>)> = laid
        .pagination
        .pages
        .iter()
        .flat_map(|page| &page.fragments)
        .filter_map(|fragment| match &fragment.kind {
            FragmentKind::Totals { sums, texts } => {
                Some((fragment.node, sums.to_vec(), texts.clone()))
            }
            _ => None,
        })
        .collect();
    assert!(fragments.len() >= 2);
    for (row, sums, range) in &fragments {
        assert_eq!(range.len(), 1, "one sum column");
        let shaped = &texts[range.start];
        let expected = format_value(
            sums[1],
            Some(&crate::ir::NumberFormat {
                minor_units: Some(2),
                decimal: Some(",".into()),
                group: Some(".".into()),
                prefix: None,
                suffix: Some(" €".into()),
            }),
        );
        assert_eq!(shaped.shaped().paragraph.text, expected);
        let label = laid.tree.node(*row).children[0];
        let label_text = laid.tree.node(label).children[0];
        assert!(["Übertrag", "Vortrag"].contains(&text_of(&laid, label_text).as_str()));
        assert_eq!(laid.tree.path(*row), "pages[0].children[0].runningTotals");
    }
}

#[test]
fn zebra_rows_count_within_their_section() {
    let striped = |section: &str| {
        json!({
            "t": "row", section: true, "className": "odd:bg-[#ff0000]",
            "children": [{ "t": "cell", "children": [{ "t": "text", "text": "x" }] }],
        })
    };
    let body = || {
        json!({
            "t": "row", "className": "odd:bg-[#ff0000]",
            "children": [{ "t": "cell", "children": [{ "t": "text", "text": "x" }] }],
        })
    };
    let json = document(
        200.0,
        200.0,
        vec![json!({
            "t": "table",
            "children": [striped("header"), body(), body(), body(), striped("footer")],
        })],
    );
    let laid = lay_out(&json);
    let striped_rows: Vec<bool> = (0..5)
        .map(|index| {
            let row = laid.node(&format!("pages[0].children[0].children[{index}]"));
            laid.tree
                .node(row)
                .decoration
                .as_ref()
                .is_some_and(|decoration| decoration.background.is_some())
        })
        .collect();
    assert_eq!(striped_rows, vec![true, true, false, true, true]);
}
