//! Transforms: a box is painted with everything in it where its transform
//! puts it, while the layout does not change. Pages are 200 pt wide.

use serde_json::{Value, json};

use super::paint::prepared;
use super::{document, lay_out};
use crate::display::{Affine, DisplayItem, DisplayList, DisplayPage, Mark};

/// `rotate-90` as a matrix.
const QUARTER: [f32; 4] = [0.0, 1.0, -1.0, 0.0];

fn text(text: &str, class: &str) -> Value {
    json!({"t": "text", "text": text, "className": class})
}

fn view(class: &str, children: Vec<Value>) -> Value {
    json!({"t": "view", "className": class, "children": children})
}

fn paint(height: f32, children: Vec<Value>) -> DisplayList {
    lay_out(&document(200.0, height, children)).display()
}

/// What a page draws, one word per item: `<` and `>` around a transform,
/// `(` and `)` around an opacity group, `[` and `]` around a clip, `#` and
/// the red channel for a shape, or the text of a glyph run.
fn drawn(page: &DisplayPage) -> String {
    let red = |value: f32| format!("#{:02x}", (value * 255.0).round() as u8);
    let words: Vec<String> = page
        .items
        .iter()
        .map(|item| match item {
            DisplayItem::PushTransform(_) => "<".to_owned(),
            DisplayItem::PopTransform => ">".to_owned(),
            DisplayItem::PushOpacity(_) => "(".to_owned(),
            DisplayItem::PopOpacity => ")".to_owned(),
            DisplayItem::PushClip(_) => "[".to_owned(),
            DisplayItem::PopClip => "]".to_owned(),
            DisplayItem::Rect(rect) => red(rect.fill.r),
            DisplayItem::Path(path) => red(path.fill.r),
            DisplayItem::Glyphs(run) => page.glyphs.get(run).text.trim().to_owned(),
            _ => panic!("unexpected item"),
        })
        .collect();
    words.join(" ")
}

fn pages(list: &DisplayList) -> Vec<String> {
    list.pages.iter().map(drawn).collect()
}

#[track_caller]
fn assert_drawn(children: Vec<Value>, expected: &str) {
    assert_eq!(pages(&paint(200.0, children)), [expected]);
}

fn matrices(page: &DisplayPage) -> Vec<[f32; 6]> {
    page.items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::PushTransform(Affine(values)) => Some(*values),
            _ => None,
        })
        .collect()
}

/// The matrix of a quarter turn around a point.
fn quarter_around(x: f32, y: f32) -> [f32; 6] {
    let [a, b, c, d] = QUARTER;
    [a, b, c, d, x + y, y - x]
}

/// The text runs of a page with their origins, without its transforms.
fn runs(page: &DisplayPage) -> Vec<(String, f32, f32)> {
    page.glyph_runs()
        .map(|run| (run.text.to_owned(), run.x, run.baseline))
        .collect()
}

fn links(page: &DisplayPage) -> Vec<[f32; 4]> {
    page.links
        .iter()
        .map(|link| [link.x, link.y, link.width, link.height])
        .collect()
}

#[track_caller]
fn assert_close(actual: &[f32], expected: &[f32]) {
    let is_close = actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| (actual - expected).abs() < 1e-2);
    assert!(is_close, "expected {expected:?}, got {actual:?}");
}

#[test]
fn a_transform_holds_the_box_with_its_group_clip_and_outline() {
    let class = "rotate-45 opacity-50 overflow-hidden bg-[#100000] outline outline-[#200000]";
    let boxed = view(class, vec![text("In", "")]);
    let expected = "< ( #10 [ In ] #20 #20 #20 #20 ) > Out";
    assert_drawn(vec![boxed.clone(), text("Out", "")], expected);
    // Whole boxes, as in a flex row, are painted by another path.
    assert_drawn(vec![view("flex", vec![boxed]), text("Out", "")], expected);
}

#[test]
fn the_layout_does_not_change() {
    let content = |class: &str| {
        vec![
            view("flex", vec![text("A", class), text("B", "")]),
            view(class, vec![text("C", ""), view(class, vec![text("D", "")])]),
            text("E", class),
            text("F", ""),
        ]
    };
    for height in [200.0, 30.0] {
        let plain = paint(height, content(""));
        let transformed = paint(height, content("rotate-45 scale-200 translate-x-full"));
        assert_eq!(plain.pages.len(), transformed.pages.len());
        for (plain, transformed) in plain.pages.iter().zip(&transformed.pages) {
            assert_eq!(runs(plain), runs(transformed));
            assert!(matrices(plain).is_empty());
        }
    }
}

#[test]
fn nested_transforms_nest() {
    let inner = view("scale-50 w-[20pt] h-[10pt] bg-[#200000]", vec![]);
    let list = paint(200.0, vec![view("rotate-90 h-[40pt]", vec![inner])]);
    assert_eq!(pages(&list), ["< < #20 > >"]);
    assert_eq!(
        matrices(&list.pages[0]),
        [quarter_around(100.0, 20.0), [0.5, 0.0, 0.0, 0.5, 5.0, 2.5]]
    );
}

#[test]
fn a_transform_without_effect_or_content_draws_nothing() {
    assert_drawn(
        vec![
            text("A", "rotate-0 scale-100 translate-0"),
            text("B", "rotate-360"),
            view("rotate-45 h-4", vec![view("scale-50", vec![])]),
            text("C", "rotate-none"),
        ],
        "A B C",
    );
}

#[test]
fn a_split_box_is_transformed_on_every_page_around_its_part_there() {
    let line = |name: &str| text(name, "h-[60pt]");
    let list = paint(
        100.0,
        vec![
            view("rotate-90 bg-[#100000]", vec![line("A"), line("B")]),
            line("C"),
        ],
    );
    assert_eq!(pages(&list), ["< #10 A >", "< #10 B >", "C"]);
    // The first part reaches down to the end of the page.
    assert_eq!(matrices(&list.pages[0]), [quarter_around(100.0, 50.0)]);
    assert_eq!(matrices(&list.pages[1]), [quarter_around(100.0, 30.0)]);

    // A box that may not break stays whole.
    let class = "rotate-90 break-inside-avoid";
    let whole = view(class, vec![line("A"), text("B", "h-[20pt]")]);
    let list = paint(100.0, vec![line("0"), whole]);
    assert_eq!(pages(&list), ["0", "< A B >"]);
    assert_eq!(matrices(&list.pages[1]), [quarter_around(100.0, 40.0)]);

    // The lines of one paragraph.
    let list = paint(
        40.0,
        vec![text(
            "One\nTwo\nThree",
            "origin-top-left rotate-90 leading-[20pt] whitespace-pre-line",
        )],
    );
    assert_eq!(pages(&list), ["< One Two >", "< Three >"]);
    assert_eq!(matrices(&list.pages[1]), [quarter_around(0.0, 0.0)]);
}

fn cell(content: Value) -> Value {
    json!({"t": "cell", "children": [content]})
}

fn row(class: &str, cells: Vec<Value>) -> Value {
    json!({"t": "row", "className": class, "children": cells})
}

fn table(rows: Vec<Value>) -> Value {
    json!({"t": "table", "children": rows})
}

#[test]
fn a_table_row_is_transformed_with_its_cells() {
    let rows = || {
        table(vec![
            row(
                "bg-[#100000]",
                vec![cell(text("A", "h-[20pt]")), cell(text("B", ""))],
            ),
            row(
                "bg-[#200000] -scale-x-100",
                vec![cell(text("C", "h-[20pt]")), cell(text("D", "rotate-90"))],
            ),
            row("", vec![cell(text("E", "")), cell(text("F", ""))]),
        ])
    };
    let list = paint(200.0, vec![rows()]);
    assert_eq!(pages(&list), ["#10 A B < #20 C < D > > E F"]);
    let mirrored = [-1.0, 0.0, 0.0, 1.0, 200.0, 0.0];
    assert_eq!(matrices(&list.pages[0])[0], mirrored);
    // A table painted whole.
    let whole = paint(
        200.0,
        vec![view("flex", vec![view("w-full", vec![rows()])])],
    );
    assert_eq!(pages(&whole), ["#10 A B < #20 C < D > > E F"]);
    assert_eq!(matrices(&whole.pages[0]), matrices(&list.pages[0]));
}

#[test]
fn a_table_is_transformed_as_a_whole_or_on_every_page() {
    let rows = || {
        let line = |name: &str| row("", vec![cell(text(name, "h-[60pt]"))]);
        let mut rows = table(vec![line("A"), line("B")]);
        rows["className"] = json!("rotate-90");
        rows
    };
    let list = paint(200.0, vec![rows()]);
    assert_eq!(pages(&list), ["< A B >"]);
    assert_eq!(matrices(&list.pages[0]), [quarter_around(100.0, 60.0)]);
    let list = paint(100.0, vec![rows()]);
    assert_eq!(pages(&list), ["< A >", "< B >"]);
    assert_eq!(matrices(&list.pages[1]), [quarter_around(100.0, 30.0)]);
}

#[test]
fn a_split_or_repeated_row_is_transformed_on_every_page() {
    let lines = view("", vec![text("A", "h-[60pt]"), text("B", "h-[60pt]")]);
    let mut head = row("rotate-90", vec![cell(text("Head", "h-[20pt]"))]);
    head["header"] = json!(true);
    let mut split = table(vec![head, row("rotate-90", vec![cell(lines)])]);
    split["splitRows"] = json!(true);
    let list = paint(100.0, vec![split]);
    assert_eq!(pages(&list), ["< Head > < A >", "< Head > < B >"]);
    for page in &list.pages {
        assert_eq!(matrices(page)[0], quarter_around(100.0, 10.0));
    }
    assert_eq!(matrices(&list.pages[0])[1], quarter_around(100.0, 60.0));
    assert_eq!(matrices(&list.pages[1])[1], quarter_around(100.0, 50.0));
}

#[test]
fn a_transformed_box_contains_positioned_boxes() {
    let positioned = || {
        view(
            "absolute top-0 right-0 w-[10pt] h-[10pt] bg-[#200000]",
            vec![],
        )
    };
    let place = |class: &str| {
        let list = paint(
            200.0,
            vec![view(
                "pt-[50pt] pl-[30pt]",
                vec![view(class, vec![positioned()])],
            )],
        );
        let page = &list.pages[0];
        page.items
            .iter()
            .find_map(|item| match item {
                DisplayItem::Rect(rect) => Some([rect.x, rect.y]),
                _ => None,
            })
            .expect("the positioned box")
    };
    // The page, then the box itself, which is 40 pt wide.
    assert_eq!(place("w-[40pt] h-[20pt]"), [190.0, 0.0]);
    assert_eq!(place("w-[40pt] h-[20pt] rotate-none"), [190.0, 0.0]);
    for class in [
        "rotate-45",
        "rotate-0",
        "scale-100",
        "translate-x-2",
        "skew-x-3",
    ] {
        assert_eq!(place(&format!("w-[40pt] h-[20pt] {class}")), [60.0, 50.0]);
    }
}

#[test]
fn the_cells_of_a_transformed_row_contain_positioned_boxes() {
    let place = |class: &str| {
        let positioned = view(
            "absolute top-0 right-0 w-[10pt] h-[10pt] bg-[#200000]",
            vec![],
        );
        let content = view("h-[30pt]", vec![positioned]);
        let rows = table(vec![
            row("", vec![cell(text("A", "h-[20pt]")), cell(text("B", ""))]),
            row(class, vec![cell(content), cell(text("C", ""))]),
        ]);
        paint(200.0, vec![rows])
    };
    assert_eq!(pages(&place("")), ["A B C #20"]);
    let list = place("rotate-90");
    assert_eq!(pages(&list), ["A B < #20 C >"]);
    let rect = list.pages[0].items.iter().find_map(|item| match item {
        DisplayItem::Rect(rect) => Some(rect.y),
        _ => None,
    });
    assert_eq!(rect, Some(20.0));
}

fn link(class: &str, children: Vec<Value>) -> Value {
    json!({"t": "view", "className": class, "href": "https://example.com", "children": children})
}

#[test]
fn links_cover_the_transformed_box() {
    let area = |boxed: Value| links(&paint(200.0, vec![boxed]).pages[0]);
    let content = || vec![text("Link", "")];
    assert_close(
        &area(link("rotate-90 w-[100pt] h-[20pt]", content()))[0],
        &[40.0, -40.0, 20.0, 100.0],
    );
    assert_close(
        &area(link(
            "origin-top-left scale-50 w-[100pt] h-[20pt]",
            content(),
        ))[0],
        &[0.0, 0.0, 50.0, 10.0],
    );
    // Two eighths of a turn are a quarter, without room around the corners.
    let inner = link("rotate-45 w-[100pt] h-[20pt]", content());
    assert_close(
        &area(view("rotate-45 w-[100pt] h-[20pt]", vec![inner]))[0],
        &[40.0, -40.0, 20.0, 100.0],
    );
    // In a cell of a turned row.
    let rows = table(vec![row(
        "rotate-180",
        vec![
            cell(link("w-[50pt] h-[20pt]", content())),
            cell(text("B", "")),
        ],
    )]);
    for wrap in ["", "flex"] {
        let whole = view(wrap, vec![view("w-full", vec![rows.clone()])]);
        assert_close(&area(whole)[0], &[150.0, 0.0, 50.0, 20.0]);
    }
}

#[test]
fn clips_inside_and_outside_of_a_transform_cut_links() {
    let area = |boxed: Value| links(&paint(200.0, vec![boxed]).pages[0]);
    let wide = || link("w-[100pt] h-[10pt]", vec![]);
    // Inside: the left half of the link, turned around the center.
    let inside = view("overflow-hidden rotate-180 w-[50pt] h-[10pt]", vec![wide()]);
    assert_close(&area(inside)[0], &[0.0, 0.0, 50.0, 10.0]);
    // Outside: the link sticks out at the top and at the bottom.
    let turned = link("rotate-90 w-[100pt] h-[10pt]", vec![]);
    let outside = view("overflow-hidden w-[100pt] h-[30pt]", vec![turned]);
    assert_close(&area(outside)[0], &[45.0, 0.0, 10.0, 30.0]);
    // Turned out of the clip.
    let away = link("translate-y-full h-[10pt]", vec![]);
    assert!(area(view("overflow-hidden h-[10pt]", vec![away])).is_empty());
}

#[test]
fn inline_links_follow_the_paragraph() {
    let paragraph = |class: &str| {
        let parts = json!(["a ", {"t": "span", "href": "https://example.com", "text": "b"}]);
        json!({"t": "text", "className": class, "text": parts})
    };
    let area = |class: &str| links(&paint(200.0, vec![paragraph(class)]).pages[0])[0];
    let [x, y, width, height] = area("");
    let mirrored = [200.0 - x - width, y, width, height];
    assert_close(&area("-scale-x-100"), &mirrored);
}

#[test]
fn a_box_without_area_is_hidden_and_has_no_links() {
    let list = paint(
        200.0,
        vec![link("scale-0", vec![text("In", "")]), text("Out", "")],
    );
    assert_eq!(pages(&list), ["[ In ] Out"]);
    assert!(list.pages[0].links.is_empty());
}

fn with_id(mut node: Value, id: &str) -> Value {
    node["id"] = json!(id);
    node
}

/// Where the anchor `target` is.
fn target(list: &DisplayList) -> [f32; 2] {
    let anchor = list.anchors.iter().find(|anchor| anchor.name == "target");
    let position = anchor.expect("the anchor").position;
    [position.x, position.y]
}

#[test]
fn anchors_and_bookmarks_follow_the_transformed_box() {
    let boxed = |class: &str| with_id(view(class, vec![text("In", "")]), "target");
    // Half as wide and tall around the center.
    let half = "scale-50 w-[100pt] h-[40pt]";
    assert_close(&target(&paint(200.0, vec![boxed(half)])), &[25.0, 10.0]);
    let whole = paint(200.0, vec![view("flex", vec![boxed(half)])]);
    assert_close(&target(&whole), &[25.0, 10.0]);
    let positioned = format!("absolute left-[10pt] top-[20pt] {half}");
    let list = paint(200.0, vec![boxed(&positioned)]);
    assert_close(&target(&list), &[35.0, 30.0]);

    // Inside of transformed boxes, also on a later page.
    let content = |class: &str| {
        let small = boxed("w-[100pt] h-[40pt]");
        vec![
            text("Before", "h-[50pt]"),
            view(class, vec![text("First", "h-[40pt]"), small]),
        ]
    };
    let mirrored = "-scale-x-100";
    assert_close(&target(&paint(200.0, content(mirrored))), &[100.0, 90.0]);
    let list = paint(100.0, content(mirrored));
    assert_eq!(list.anchors[0].position.page, 1);
    assert_close(&target(&list), &[100.0, 0.0]);
    let list = paint(200.0, content(&format!("{mirrored} flex flex-col")));
    assert_close(&target(&list), &[100.0, 90.0]);

    let mut heading = text("Title", "-scale-x-100 w-[50pt] ml-[10pt]");
    heading["role"] = json!("h1");
    let list = prepared(&document(200.0, 200.0, vec![heading]));
    let position = list.outline[0].position;
    assert_close(&[position.x, position.y], &[10.0, 0.0]);
}

#[test]
fn anchors_in_the_cells_of_a_transformed_row_follow_it() {
    let content = with_id(text("In", "w-[50pt] h-[20pt]"), "target");
    let rows = table(vec![
        row("", vec![cell(text("A", "h-[20pt]")), cell(text("B", ""))]),
        row("-scale-x-100", vec![cell(content), cell(text("C", ""))]),
    ]);
    let list = paint(200.0, vec![rows.clone()]);
    assert_close(&target(&list), &[150.0, 20.0]);
    let whole = view("flex", vec![view("w-full", vec![rows])]);
    assert_close(&target(&paint(200.0, vec![whole])), &[150.0, 20.0]);
}

#[test]
fn a_header_is_transformed_on_every_page() {
    let header = |content: Value| {
        let mut document: Value = serde_json::from_str(&document(
            200.0,
            100.0,
            vec![text("A", "h-[60pt]"), text("B", "h-[60pt]")],
        ))
        .expect("a document");
        document["pages"][0]["header"] = content;
        lay_out(&document.to_string()).display()
    };
    let fixed = with_id(text("Head", "-scale-x-100 w-[50pt]"), "target");
    let list = header(fixed);
    assert_eq!(pages(&list), ["< Head > A", "< Head > B"]);
    assert_close(&target(&list), &[0.0, 0.0]);
    let number = json!({"t": "text", "className": "rotate-90", "text": [{"t": "pageNumber"}]});
    assert_eq!(pages(&header(number)), ["< 1 > A", "< 2 > B"]);
}

#[test]
fn transforms_keep_the_marks_of_their_items() {
    let mut source: Value = serde_json::from_str(&document(
        200.0,
        200.0,
        vec![
            text("Before", ""),
            view("rotate-45 bg-[#100000]", vec![text("In", "")]),
            text("After", ""),
        ],
    ))
    .expect("a document");
    source["tagged"] = json!(true);
    source["meta"] = json!({"lang": "en"});
    let list = prepared(&source.to_string());
    let page = &list.pages[0];
    let mut content = Vec::new();
    for (index, item) in page.items.iter().enumerate() {
        if matches!(item, DisplayItem::Glyphs(_)) {
            let mark = page.marks.iter().rfind(|span| span.start <= index);
            let Some(Mark::Content(key)) = mark.map(|span| span.mark) else {
                panic!("text without content");
            };
            content.push(key);
        }
    }
    // Reading order is document order.
    assert_eq!(content.len(), 3);
    assert!(content.is_sorted());
}
