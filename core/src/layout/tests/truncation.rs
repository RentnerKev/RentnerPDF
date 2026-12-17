//! `truncate`, `text-ellipsis` and `line-clamp-*`: which text stays, where
//! the ellipsis lands, and how boxes, cells and links follow the cut text.

use serde_json::{Value, json};

use super::direction::display;
use super::{Laid, assert_close, document, lay_out, row, try_lay_out_with_assets};
use crate::display::DisplayList;
use crate::limits::Limits;

const PRODUCT: &str = "Stainless steel hexagon head screw with washer";

fn text(text: impl Into<Value>, class: &str) -> Value {
    json!({ "t": "text", "text": text.into(), "className": class })
}

/// The text painted on page 0, one string per line from top to bottom.
/// Runs of a line are joined from left to right.
fn lines(list: &DisplayList) -> Vec<String> {
    let mut lines: Vec<(f32, Vec<(f32, &str)>)> = Vec::new();
    for run in list.pages[0].glyph_runs() {
        match lines
            .iter_mut()
            .find(|(baseline, _)| (baseline - run.baseline).abs() < 0.01)
        {
            Some((_, runs)) => runs.push((run.x, run.text)),
            None => lines.push((run.baseline, vec![(run.x, run.text)])),
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
        .into_iter()
        .map(|(_, mut runs)| {
            runs.sort_by(|a, b| a.0.total_cmp(&b.0));
            runs.into_iter().map(|(_, text)| text).collect()
        })
        .collect()
}

fn laid(width: f32, child: Value) -> Laid {
    lay_out(&document(width, 400.0, vec![child]))
}

fn lines_of(width: f32, child: Value) -> Vec<String> {
    lines(&laid(width, child).display())
}

/// The kept text of a line that ends with an ellipsis.
fn kept(line: &str) -> &str {
    line.strip_suffix('…')
        .unwrap_or_else(|| panic!("no ellipsis at the end of {line:?}"))
}

/// Right edge of everything painted on page 0.
fn right_edge(list: &DisplayList) -> f32 {
    list.pages[0]
        .glyph_runs()
        .map(|run| run.x + run.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * run.size)
        .fold(0.0, f32::max)
}

#[test]
fn a_truncated_line_keeps_the_longest_start_that_fits() {
    for class in [
        "truncate",
        "whitespace-nowrap overflow-hidden text-ellipsis",
        "whitespace-nowrap overflow-clip text-ellipsis",
    ] {
        let mut laid = laid(120.0, text(PRODUCT, class));
        let list = laid.display();
        let lines = lines(&list);
        let [line] = lines.as_slice() else {
            panic!("{class}: {lines:?}")
        };
        let kept = kept(line);
        assert!(PRODUCT.starts_with(kept) && kept.len() > 10, "{line:?}");
        assert!(!kept.ends_with(' '), "{line:?}");
        let right = right_edge(&list);
        assert!(right <= 120.0 && right > 108.0, "{class}: ends at {right}");
    }
}

#[test]
fn text_that_fits_or_may_overflow_has_no_ellipsis() {
    for (width, class) in [
        (400.0, "truncate"),
        (120.0, "whitespace-nowrap overflow-hidden"),
        (120.0, "whitespace-nowrap text-ellipsis"),
        (120.0, "truncate text-clip"),
        (120.0, "truncate overflow-visible"),
        (400.0, "line-clamp-1"),
    ] {
        assert_eq!(lines_of(width, text(PRODUCT, class)), [PRODUCT], "{class}");
    }
}

#[test]
fn line_clamp_keeps_the_given_number_of_lines() {
    let all = lines_of(90.0, text(PRODUCT, ""));
    assert!(all.len() >= 3, "{all:?}");
    for (class, count) in [
        ("line-clamp-1", 1),
        ("line-clamp-2", 2),
        ("line-clamp-[2]", 2),
    ] {
        let mut laid = laid(90.0, text(PRODUCT, class));
        let height = laid
            .tree
            .node(laid.node("pages[0].children[0]"))
            .layout
            .size
            .height;
        assert_close(height, 12.0 * count as f32);
        let clamped = lines(&laid.display());
        assert_eq!(clamped.len(), count, "{class}");
        assert_eq!(clamped[..count - 1], all[..count - 1], "{class}");
        assert!(!kept(&clamped[count - 1]).is_empty(), "{class}");
    }
    for class in ["line-clamp-9", "line-clamp-2 line-clamp-none"] {
        assert_eq!(lines_of(90.0, text(PRODUCT, class)), all, "{class}");
    }
}

#[test]
fn line_clamp_counts_forced_breaks_and_empty_lines() {
    let address = "Example GmbH\nSample Street 1\n12345 Sampletown";
    assert_eq!(
        lines_of(200.0, text(address, "line-clamp-2")),
        ["Example GmbH", "Sample Street 1…"]
    );
    assert_eq!(
        lines_of(200.0, text("First\n\nThird", "line-clamp-2")),
        ["First", "…"]
    );
    assert_eq!(
        lines_of(200.0, text(address, "line-clamp-3")).len(),
        3,
        "all lines stay"
    );
}

#[test]
fn line_clamp_follows_the_wrapping_rules() {
    let word = "Donaudampfschifffahrtsgesellschaft";
    // One word that is too long is not a second line: nothing is clamped.
    assert_eq!(lines_of(60.0, text(word, "line-clamp-1")), [word]);
    for class in [
        "line-clamp-1 text-ellipsis",
        "line-clamp-1 break-all",
        "line-clamp-1 wrap-anywhere",
    ] {
        let lines = lines_of(60.0, text(word, class));
        assert_eq!(lines.len(), 1, "{class}");
        assert!(word.starts_with(kept(&lines[0])), "{class}: {lines:?}");
    }
    let lines = lines_of(60.0, text(word, "line-clamp-2 break-all"));
    assert_eq!(lines.len(), 2);
    assert!(word.starts_with(&format!("{}{}", lines[0], kept(&lines[1]))));
}

#[test]
fn a_hyphen_before_the_cut_goes() {
    let word = "Donau\u{AD}dampf\u{AD}schiff\u{AD}fahrts\u{AD}gesellschaft";
    let mut laid = laid(70.0, text(word, "line-clamp-2"));
    let list = laid.display();
    let runs: Vec<_> = list.pages[0].glyph_runs().collect();
    let [first, last, ellipsis] = runs.as_slice() else {
        panic!("{:?}", lines(&list))
    };
    assert_eq!(first.text, "Donau\u{AD}dampf\u{AD}");
    assert_eq!(last.text, "schiff\u{AD}fahrts\u{AD}");
    assert_eq!(ellipsis.text, "…");
    let hyphen = first.glyphs.last().expect("a hyphen");
    assert!(hyphen.advance > 0.0);
    assert!(last.glyphs.iter().all(|glyph| glyph.id != hyphen.id));
}

#[test]
fn a_cut_never_splits_a_grapheme() {
    // Each letter carries two combining marks no precomposed glyph covers.
    let grapheme = "q\u{301}\u{323}";
    let name = grapheme.repeat(40);
    for width in 20..60 {
        let lines = lines_of(width as f32, text(name.as_str(), "truncate"));
        let kept = kept(&lines[0]);
        assert_eq!(kept.len() % grapheme.len(), 0, "{width}: {kept:?}");
    }
}

#[test]
fn the_first_character_stays_in_the_narrowest_box() {
    assert_eq!(lines_of(90.0, text(PRODUCT, "truncate w-[1pt]")), ["S…"]);
    assert!(lines_of(90.0, text("", "truncate")).is_empty());
}

#[test]
fn the_ellipsis_keeps_the_alignment() {
    for (class, edge) in [("text-right", 120.0), ("text-justify", 120.0)] {
        let mut laid = laid(120.0, text(PRODUCT, &format!("truncate {class}")));
        let right = right_edge(&laid.display());
        assert!(right <= edge + 0.01, "{class}: {right}");
        if class == "text-right" {
            assert_close(right, edge);
        }
    }
    // A clamped last line is not stretched.
    let mut laid = laid(90.0, text(PRODUCT, "line-clamp-2 text-justify"));
    let list = laid.display();
    assert_eq!(lines(&list).len(), 2);
}

#[test]
fn right_to_left_text_ends_with_the_ellipsis_on_the_left() {
    let hebrew = "שלום עולם זה טקסט ארוך מאוד בשורה אחת";
    let list = display(
        "",
        &json!({ "t": "text", "dir": "rtl", "text": hebrew, "className": "truncate w-[90pt]" })
            .to_string(),
    );
    let runs: Vec<_> = list.pages[0].glyph_runs().collect();
    let ellipsis = runs
        .iter()
        .find(|run| run.text == "…")
        .expect("an ellipsis");
    let kept: Vec<_> = runs.iter().filter(|run| run.text != "…").collect();
    assert!(!kept.is_empty());
    assert!(kept.iter().all(|run| ellipsis.x < run.x), "leftmost");
    assert!(hebrew.starts_with(kept[0].text), "the start of the text");
    assert_eq!(runs.last().map(|run| run.text), Some("…"), "read last");
}

#[test]
fn styled_runs_are_cut_as_one_line_and_links_end_with_their_text() {
    let parts = json!([
        "Order ",
        { "t": "span", "className": "font-bold", "text": "number 42" },
        " for ",
        { "t": "span", "href": "https://example.com", "text": "a very long product name" },
        " and more"
    ]);
    let mut laid = laid(150.0, text(parts.clone(), "truncate"));
    let list = laid.display();
    let line = &lines(&list)[0];
    assert!(kept(line).starts_with("Order number 42 for a"), "{line:?}");
    let [link] = list.pages[0].links.as_slice() else {
        panic!("one link area")
    };
    let runs: Vec<_> = list.pages[0].glyph_runs().collect();
    let ellipsis = runs
        .iter()
        .find(|run| run.text == "…")
        .expect("an ellipsis");
    let linked = runs
        .iter()
        .find(|run| run.text.starts_with("a v"))
        .expect("the start of the link");
    assert_close(link.x, linked.x);
    assert_close(link.x + link.width, ellipsis.x);

    // Nothing of the link is visible: there is nothing to click.
    let mut laid = self::laid(60.0, text(parts, "truncate"));
    let list = laid.display();
    assert!(list.pages[0].links.is_empty());
    assert!(lines(&list)[0].starts_with("Order"));
}

#[test]
fn the_ellipsis_has_the_style_of_the_paragraph() {
    let parts = json!([
        { "t": "span", "className": "text-[#ff0000] text-[8pt]", "text": PRODUCT }
    ]);
    let mut laid = laid(90.0, text(parts, "truncate text-[#0000ff]"));
    let list = laid.display();
    let runs: Vec<_> = list.pages[0].glyph_runs().collect();
    let fill = |text: &str| {
        let run = runs
            .iter()
            .find(|run| run.text.starts_with(text))
            .unwrap_or_else(|| panic!("no run {text}"));
        (run.fill.r, run.fill.b, run.size)
    };
    assert_eq!(fill("Stain"), (1.0, 0.0, 8.0));
    assert_eq!(fill("…"), (0.0, 1.0, 10.0));
}

fn cell(content: &str, class: &str) -> Value {
    json!({ "t": "cell", "className": class, "children": [{ "t": "text", "text": content }] })
}

/// Width of cell `index` in the first row and the painted lines.
fn table(columns: Value, cells: Vec<Value>) -> (f32, Vec<String>) {
    let json = document(
        200.0,
        300.0,
        vec![json!({ "t": "table", "columns": columns, "children": [row(cells)] })],
    );
    let mut laid = lay_out(&json);
    let id = laid.node("pages[0].children[0].children[0].children[0]");
    let width = laid.tree.node(id).layout.size.width;
    (width, lines(&laid.display()))
}

#[test]
fn truncated_cells_stay_within_their_column() {
    for width in [json!(70), json!("35%"), json!("1fr")] {
        let columns = json!([{ "width": width }, { "width": 130 }]);
        let (column, lines) = table(
            columns,
            vec![cell(PRODUCT, "truncate px-[5pt]"), cell("", "")],
        );
        assert_close(column, 70.0);
        assert_eq!(lines.len(), 1);
        assert!(PRODUCT.starts_with(kept(&lines[0])), "{lines:?}");
    }
    // The text's own class works as well as the cell's.
    let (column, lines) = table(
        json!([{ "width": 70 }, { "width": "1fr" }]),
        vec![
            json!({ "t": "cell", "children": [text(PRODUCT, "truncate")] }),
            cell("", ""),
        ],
    );
    assert_close(column, 70.0);
    assert!(PRODUCT.starts_with(kept(&lines[0])));
}

#[test]
fn automatic_columns_give_truncated_text_the_space_that_is_left() {
    let (column, lines) = table(
        json!([{ "width": "auto" }, { "width": "auto" }]),
        vec![cell(PRODUCT, "truncate"), cell("1.234,56", "text-nowrap")],
    );
    assert!(column > 100.0 && column < 200.0, "{column}");
    let end = lines[0].find('…').expect("an ellipsis");
    assert!(PRODUCT.starts_with(&lines[0][..end]));
    assert!(lines[0].ends_with("1.234,56"), "{lines:?}");
}

#[test]
fn content_sized_columns_show_the_whole_text() {
    for width in ["min-content", "max-content"] {
        let (_, lines) = table(
            json!([{ "width": width }, { "width": 20 }]),
            vec![cell(PRODUCT, "truncate"), cell("", "")],
        );
        assert_eq!(lines, [PRODUCT], "{width}");
    }
}

#[test]
fn only_table_columns_shrink_below_truncated_text() {
    let natural = {
        let laid = laid(400.0, text(PRODUCT, "truncate w-fit"));
        laid.tree
            .node(laid.node("pages[0].children[0]"))
            .layout
            .size
            .width
    };
    let boxed = |class: &str, children: Value| json!({ "t": "view", "className": class, "children": children });
    // As in browsers, `min-content` is the whole line.
    for class in ["w-min", "grid grid-cols-[min-content]", "flex w-min"] {
        let laid = laid(400.0, boxed(class, json!([text(PRODUCT, "truncate")])));
        let id = laid.node("pages[0].children[0].children[0]");
        let width = laid.tree.node(id).layout.size.width;
        assert_close(width, natural);
    }
    // In a cell, boxes around the text shrink with the column.
    let badge = || boxed("w-[10pt] h-[10pt] shrink-0", json!([]));
    for class in [
        "",
        "flex",
        "flex flex-col",
        "grid grid-cols-[10pt_1fr]",
        "flex flex-wrap",
    ] {
        let content = boxed(
            class,
            json!([badge(), text(PRODUCT, "truncate min-w-0 flex-1")]),
        );
        let (column, lines) = table(
            json!([{ "width": 70 }, { "width": "1fr" }]),
            vec![json!({ "t": "cell", "children": [content] }), cell("", "")],
        );
        assert_close(column, 70.0);
        assert!(PRODUCT.starts_with(kept(&lines[0])), "{class}: {lines:?}");
    }
}

#[test]
fn clamped_cells_make_the_row_as_high_as_their_lines() {
    let json = document(
        200.0,
        300.0,
        vec![json!({
            "t": "table",
            "columns": [{ "width": 80 }, { "width": "1fr" }],
            "children": [row(vec![cell(PRODUCT, "line-clamp-2"), cell("1", "")])],
        })],
    );
    let laid = lay_out(&json);
    let row = laid.node("pages[0].children[0].children[0]");
    assert_close(laid.tree.node(row).layout.size.height, 24.0);
}

#[test]
fn data_tables_cut_generated_cells() {
    let texts = [PRODUCT, "Nut", "1", "2"];
    let mut end = 0_u32;
    let ends = texts
        .iter()
        .flat_map(|text| {
            end += u32::try_from(text.len()).expect("short test text");
            end.to_le_bytes()
        })
        .collect();
    let mut json: Value = serde_json::from_str(&document(
        200.0,
        300.0,
        vec![json!({
            "t": "table",
            "cellClassName": "truncate",
            "rows": 2,
            "columns": [
                { "header": PRODUCT, "width": 70, "text": { "at": 0, "len": 2 } },
                { "header": "Quantity", "width": "1fr", "text": { "at": 2, "len": 2 } }
            ],
        })],
    ))
    .expect("a document");
    json["channel"] = json!({ "text": 0, "ends": 1, "values": 2 });
    let buffers = vec![texts.concat().into_bytes(), ends, Vec::new()];
    let mut laid = try_lay_out_with_assets(&json.to_string(), buffers, &Limits::default())
        .expect("a laid-out table");
    let lines = lines(&laid.display());
    let [header, first, second] = lines.as_slice() else {
        panic!("one line per row: {lines:?}")
    };
    for (line, rest) in [(header, "Quantity"), (first, "1")] {
        let (kept, after) = line.split_once('…').expect("an ellipsis");
        assert!(PRODUCT.starts_with(kept) && after == rest, "{line:?}");
    }
    assert_eq!(second, "Nut2");
}

#[test]
fn a_box_cuts_the_text_directly_in_it() {
    let boxed = |class: &str, children: Value| json!({ "t": "view", "className": class, "children": children });
    let lines = lines_of(
        90.0,
        boxed(
            "truncate",
            json!([
                text(PRODUCT, ""),
                text(PRODUCT, "text-clip"),
                boxed("", json!([text(PRODUCT, "")]))
            ]),
        ),
    );
    assert!(PRODUCT.starts_with(kept(&lines[0])));
    assert_eq!(lines[1..], [PRODUCT, PRODUCT], "own rules, nested boxes");
    let clamped = lines_of(
        90.0,
        boxed(
            "line-clamp-1",
            json!([text(PRODUCT, ""), text(PRODUCT, "")]),
        ),
    );
    assert_eq!(clamped.len(), 2, "each text keeps one line");
}

#[test]
fn fields_are_cut_with_their_final_value() {
    let mut laid = laid(
        100.0,
        text(
            json!(["Page ", { "t": "pageNumber" }, " of the very long report name"]),
            "truncate",
        ),
    );
    let line = &lines(&laid.display())[0];
    assert!(kept(line).starts_with("Page 1 of"), "{line:?}");
}

#[test]
fn measured_and_painted_lines_have_the_same_height() {
    let parts = json!([
        "Small text before ",
        { "t": "span", "className": "text-[18pt]", "text": "larger words that wrap" },
        " and small text at the end of it"
    ]);
    for class in [
        "truncate leading-[normal]",
        "line-clamp-1 leading-[normal]",
        "line-clamp-2 leading-[normal]",
        "line-clamp-3 text-justify leading-[normal]",
        "line-clamp-2 text-balance leading-[normal]",
        "line-clamp-2 text-pretty hyphens-auto leading-[normal]",
        "overflow-hidden text-ellipsis leading-[normal]",
    ] {
        for width in (20..240).step_by(7) {
            let laid = laid(width as f32, text(parts.clone(), class));
            let id = laid.node("pages[0].children[0]");
            let leaf = laid.tree.text(id).expect("a text");
            assert_eq!(
                laid.tree.node(id).layout.size.height.to_bits(),
                leaf.lines.height.to_bits(),
                "{class} at {width}"
            );
        }
    }
}
