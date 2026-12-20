//! Table scenarios: column sizing, spans and vertical alignment read from
//! the box layouts; repeated header and footer rows, running totals, keep
//! rules and forced rows read from the page fragments.

use serde_json::{Value, json};

use super::super::paginate::{FragmentKind, WrapReason};
use super::super::table::shape_totals;
use super::super::tree::{BoxId, BoxKind, BoxTree};
use super::{
    FONTS, Laid, STYLES, assert_close, document, invariants, lay_out, load_assets, row,
    text_context, text_node,
};
use crate::decode::decode;
use crate::limits::Limits;
use crate::parallel::Parallel;
#[cfg(not(target_arch = "wasm32"))]
use crate::parallel::{SHAPING_ITEMS_PER_WORKER, WorkPool};
use crate::style::style_document;
use crate::table::format_value;

fn text_cell(text: &str) -> Value {
    json!({ "t": "cell", "children": [{ "t": "text", "text": text }] })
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
fn simple_cells_match_generic_block_layout_bit_for_bit() {
    let cell = |cell_class: &str, text_class: &str, text: &str| {
        json!({
            "t": "cell", "className": cell_class,
            "children": [{ "t": "text", "className": text_class, "text": text }]
        })
    };
    let ir = document(
        201.25,
        160.0,
        vec![json!({
            "t": "table",
            "columns": [{ "width": 55 }, { "width": "1fr" }, { "width": "max-content" }],
            "children": [
                row(vec![
                    cell("px-[4.25pt] py-[1.25pt] align-bottom", "text-right", "word word word word"),
                    cell("px-[2pt]", "", "A followed by שלום"),
                    cell("px-[3pt]", "", " ")
                ]),
                row(vec![
                    cell("px-[10%]", "", "padding"),
                    cell("border border-solid", "", "border"),
                    cell("", "w-min", "intrinsic text")
                ]),
                row(vec![
                    cell("px-[calc(10%_+_1pt)]", "", "calculated padding"),
                    cell("", "absolute", "out of flow"),
                    cell("h-[30pt]", "", "definite height"),
                ])
            ]
        })],
    );
    let limits = Limits::default();
    let document = decode(ir.as_bytes(), &[] as &[&[u8]], &limits).expect("document");
    let assets = load_assets(&document, Vec::new(), &FONTS, &limits).expect("assets");
    let (styles, _) = style_document(&document, &STYLES, false).expect("styles");
    let build = |fast| {
        let mut tree = BoxTree::build(
            &document,
            &styles,
            text_context(FONTS.registry(), &limits),
            Parallel::default(),
            &assets,
        )
        .expect("box tree");
        tree.caches = tree.table_layout_caches(fast);
        tree.compute_page_sizes(&[]);
        tree
    };
    let fast = build(true);
    let generic = build(false);
    let skipped = fast
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, _)| fast.caches.is_skipped(*index))
        .count();
    assert_eq!(skipped, 6, "only the first row's cells and text leaves");
    for (index, (fast_node, generic_node)) in fast.nodes.iter().zip(&generic.nodes).enumerate() {
        assert_eq!(
            fast_node.layout, generic_node.layout,
            "layout at node {index}"
        );
        assert_eq!(
            fast_node.layout.size.width.to_bits(),
            generic_node.layout.size.width.to_bits()
        );
        assert_eq!(
            fast_node.layout.size.height.to_bits(),
            generic_node.layout.size.height.to_bits()
        );
        assert_eq!(
            fast_node.layout.location.x.to_bits(),
            generic_node.layout.location.x.to_bits()
        );
        assert_eq!(
            fast_node.layout.location.y.to_bits(),
            generic_node.layout.location.y.to_bits()
        );
        assert_eq!(
            fast_node.content_offset.to_bits(),
            generic_node.content_offset.to_bits()
        );
        if let (Some(fast_leaf), Some(generic_leaf)) = (
            fast_node.text_index().map(|idx| fast.text_at(idx)),
            generic_node.text_index().map(|idx| generic.text_at(idx)),
        ) {
            assert_eq!(fast_leaf.lines, generic_leaf.lines, "lines at node {index}");
        }
    }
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
fn hidden_rows_take_no_height_gap_or_width() {
    let hidden = |cells: Vec<Value>| json!({ "t": "row", "className": "print:hidden py-[5pt]", "children": cells });
    let json = document(
        400.0,
        300.0,
        vec![
            json!({
                "t": "table",
                "className": "gap-y-[4pt]",
                "columns": [{ "width": "auto" }, { "width": "1fr" }],
                "children": [
                    row(vec![text_cell("a"), text_cell("b")]),
                    hidden(vec![text_cell("Donaudampfschifffahrtsgesellschaft"), text_cell("one\ntwo\nthree")]),
                    row(vec![text_cell("c"), text_cell("d")]),
                    hidden(vec![text_cell("e"), text_cell("f")]),
                ],
            }),
            json!({
                "t": "table",
                "children": [
                    row(vec![
                        json!({ "t": "cell", "rowSpan": 2, "children": [{ "t": "text", "text": "span" }] }),
                        text_cell("g"),
                    ]),
                    hidden(vec![text_cell("one\ntwo\nthree")]),
                    row(vec![text_cell("h"), text_cell("i")]),
                ],
            }),
        ],
    );
    let laid = lay_out(&json);
    // Two visible rows of 12 pt and the gap between them.
    assert_close(laid.height(laid.node("pages[0].children[0]")), 28.0);
    let third = laid.node("pages[0].children[0].children[2]");
    assert_close(laid.tree.node(third).layout.location.y, 16.0);
    // The first column is as wide as "a" and "c", not the hidden word.
    let first = laid.width(laid.node("pages[0].children[0].children[0].children[0]"));
    assert!(first < 20.0, "first column is {first} wide");
    // A span across a hidden row ends with the last visible row it spans.
    assert_close(laid.height(laid.node("pages[0].children[1]")), 24.0);
    assert_close(
        laid.height(laid.node("pages[0].children[1].children[0].children[0]")),
        12.0,
    );
    // The next table starts right below the first.
    let second = laid.node("pages[0].children[1]");
    let y = laid.pagination.pages[0]
        .fragments
        .iter()
        .find(|fragment| fragment.node == second)
        .map(|fragment| fragment.y);
    assert_eq!(y, Some(28.0));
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
            let document = decode(json.as_bytes(), &[] as &[&[u8]], &limits).expect("document");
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
fn running_totals_restore_sums_before_a_keep_with_next_chain() {
    let source = long_table(
        20,
        json!({ "runningTotals": { "carryForwardLabel": "Carry", "broughtForwardLabel": "Brought" } }),
    );
    let mut ir: Value = serde_json::from_str(&source).expect("document");
    let rows = ir["pages"][0]["children"][0]["children"]
        .as_array_mut()
        .expect("rows");
    // The first page would fit body rows 1–7. Rows 6 and 7 must
    // both move with row 8; a later forced break takes precedence.
    rows[6]["className"] = json!("keep-with-next");
    rows[7]["className"] = json!("keep-with-next");
    rows[10]["className"] = json!("keep-with-next");
    rows[11]["className"] = json!("break-before-page");
    let laid = lay_out(&ir.to_string());
    let first_carry = laid.totals().first().map(|(_, _, sums)| sums[1]);
    assert_eq!(first_carry, Some(1_500));
    for page in 0..laid.page_count().saturating_sub(1) {
        let expected = (1..=20)
            .filter(|row| {
                let id = laid.node(&format!("pages[0].children[0].children[{row}]"));
                laid.fragment_pages(id)[0] <= page
            })
            .map(|row| 100 * row as i128)
            .sum::<i128>();
        let totals = laid.totals();
        let carried = totals.iter().rev().find(|(index, _, _)| *index == page);
        let brought = totals.iter().find(|(index, _, _)| *index == page + 1);
        assert_eq!(carried.map(|(_, _, sums)| sums[1]), Some(expected));
        assert_eq!(brought.map(|(_, _, sums)| sums[1]), Some(expected));
    }
}

#[test]
fn running_totals_leave_out_hidden_rows_and_cells() {
    let source = long_table(
        20,
        json!({ "runningTotals": { "carryForwardLabel": "Carry", "broughtForwardLabel": "Brought" } }),
    );
    let mut ir: Value = serde_json::from_str(&source).expect("document");
    let rows = ir["pages"][0]["children"][0]["children"]
        .as_array_mut()
        .expect("rows");
    // Body row 2 is hidden with a large amount, body row 4 shows no amount.
    rows[2]["className"] = json!("hidden");
    rows[2]["children"][1]["value"] = json!(1_000_000_000_000_i64);
    rows[4]["children"][1]["className"] = json!("print:hidden");
    let laid = lay_out(&ir.to_string());
    assert!(laid.page_count() >= 2);
    let amount = |row: usize| {
        if row == 2 || row == 4 {
            0
        } else {
            100 * row as i128
        }
    };
    let totals = laid.totals();
    for page in 0..laid.page_count() - 1 {
        let expected = (1..=20)
            .filter(|&row| {
                let id = laid.node(&format!("pages[0].children[0].children[{row}]"));
                laid.fragment_pages(id)
                    .first()
                    .is_some_and(|&first| first <= page)
            })
            .map(amount)
            .sum::<i128>();
        let carried = totals.iter().rev().find(|(index, _, _)| *index == page);
        let brought = totals.iter().find(|(index, _, _)| *index == page + 1);
        assert_eq!(
            carried.map(|(_, _, sums)| sums[1]),
            Some(expected),
            "page {page}"
        );
        assert_eq!(
            brought.map(|(_, _, sums)| sums[1]),
            Some(expected),
            "page {page}"
        );
    }
    // The generated sum cells are as wide as the visible amounts need.
    let sum_cell = laid.tree.node(totals[0].1).children[1];
    let sum_text = laid.tree.node(sum_cell).children[0];
    assert_eq!(text_of(&laid, sum_text), "204,00 €");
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

#[test]
fn breaks_at_the_first_and_last_row_apply_to_the_table() {
    let rows = |first: &str, last: &str| {
        let row = |class: &str, text: &str| json!({ "t": "row", "className": class, "children": [text_cell(text)] });
        json!({ "t": "table", "children": [row(first, "First"), row("", "Middle"), row(last, "Last")] })
    };
    let pages = |table: Value| {
        let laid = lay_out(&document(
            200.0,
            200.0,
            vec![text_node("Intro"), table, text_node("Outro")],
        ));
        let page_of = |path: &str| laid.fragment_pages(laid.node(path))[0];
        [
            page_of("pages[0].children[0]"),
            page_of("pages[0].children[1]"),
            page_of("pages[0].children[2]"),
        ]
    };
    assert_eq!(pages(rows("", "")), [0, 0, 0]);
    assert_eq!(pages(rows("break-before-page", "")), [0, 1, 1]);
    assert_eq!(pages(rows("", "break-after-page")), [0, 0, 1]);
}

#[test]
fn a_table_that_fits_ends_on_its_page_without_room_for_running_totals() {
    // Below its first body row, the carried-forward row and the repeated
    // footer would take 24 pt; the rest of the table, an empty row and the
    // footer, takes 12 pt. The property tests found such a table in a
    // `break-inside-avoid` box that fit its page but spanned two.
    let table = json!({
        "t": "table",
        "columns": [{ "width": "1fr" }, { "width": 80, "sum": true, "align": "right" }],
        "runningTotals": { "carryForwardLabel": "Carry", "broughtForwardLabel": "Brought" },
        "children": [
            row(vec![text_cell("Row 1"), json!({ "t": "cell", "value": 100 })]),
            row(vec![text_cell(""), text_cell("")]),
            { "t": "row", "footer": true,
              "children": [{ "t": "cell", "colSpan": 2, "children": [text_node("Footer")] }] },
        ],
    });
    let kept = json!({
        "t": "view",
        "className": "break-inside-avoid",
        "children": [text_node("Before"), table.clone()],
    });
    // The intro and the 24 pt table fill 36 pt; with a line before the
    // table in the kept box, 48 pt.
    for (height, content, path) in [
        (36.0, table, "pages[0].children[1]"),
        (48.0, kept, "pages[0].children[1]"),
    ] {
        let laid = lay_out(&document(200.0, height, vec![text_node("Intro"), content]));
        assert_eq!(laid.page_count(), 1, "{height} pt page");
        assert_eq!(laid.pages_of(laid.node(path)), [0], "{height} pt page");
        assert!(laid.totals().is_empty(), "{height} pt page");
        invariants::check(&laid).unwrap_or_else(|message| panic!("{message}"));
    }
}

fn text_of(laid: &Laid, id: BoxId) -> String {
    laid.tree
        .text(id)
        .map(|leaf| leaf.shaped().paragraph.text.clone())
        .unwrap_or_default()
}

#[test]
fn value_cells_and_running_totals_show_formatted_numbers() {
    let mut laid = lay_out(&long_table(
        960,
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
        Parallel::default(),
    )
    .expect("shaped");
    #[cfg(not(target_arch = "wasm32"))]
    {
        assert!(texts.len() >= 2 * SHAPING_ITEMS_PER_WORKER);
        let pool = WorkPool::new(4);
        let parallel = shape_totals(
            &laid.tree,
            &mut laid.pagination,
            text_context(FONTS.registry(), &Limits::default()),
            Parallel::new(Some(&pool)),
        )
        .expect("shaped in parallel");
        assert_eq!(texts.len(), parallel.len());
        for (serial, parallel) in texts.iter().zip(&parallel) {
            assert_eq!(serial.shaped(), parallel.shaped());
            assert_eq!(serial.lines, parallel.lines);
        }
    }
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
