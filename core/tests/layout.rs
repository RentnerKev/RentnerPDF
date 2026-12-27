//! Block, flex and grid layout and pagination through the engine, checked in
//! the PDF content streams: backgrounds and borders are filled paths, text
//! lines start with a text matrix. Text is 12 pt with line height 1.5 (18 pt
//! lines) unless a test sets otherwise.

mod common;

use common::{engine, engine_options, page_contents};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits, Warning, WarningCode};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TextLine {
    x: f32,
    baseline: f32,
    color: [f32; 3],
}

#[derive(Debug, Default)]
struct Page {
    rects: Vec<Rect>,
    lines: Vec<TextLine>,
}

impl Page {
    fn rect(&self, color: [f32; 3]) -> Rect {
        *self
            .rects
            .iter()
            .find(|rect| rect.color == color)
            .unwrap_or_else(|| panic!("no {color:?} rect in {:?}", self.rects))
    }

    fn rects_of(&self, color: [f32; 3]) -> Vec<Rect> {
        self.rects
            .iter()
            .copied()
            .filter(|rect| rect.color == color)
            .collect()
    }

    fn lines_of(&self, color: [f32; 3]) -> Vec<TextLine> {
        self.lines
            .iter()
            .copied()
            .filter(|line| line.color == color)
            .collect()
    }
}

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];
const BLACK: [f32; 3] = [0.0, 0.0, 0.0];

/// Rects and text lines of one page content stream (y grows downwards).
fn parse(content: &str) -> Page {
    let mut page = Page::default();
    let mut numbers: Vec<f32> = Vec::new();
    let mut color = BLACK;
    let mut path: Vec<(f32, f32)> = Vec::new();
    let tokens = content
        .split(|character: char| character.is_whitespace() || matches!(character, '[' | '(' | '/'))
        .filter(|token| !token.is_empty());
    for token in tokens {
        if let Ok(number) = token.parse::<f32>() {
            numbers.push(number);
            continue;
        }
        let last = |count: usize| &numbers[numbers.len().saturating_sub(count)..];
        match token {
            "rg" => {
                if let [r, g, b] = *last(3) {
                    color = [r, g, b];
                }
            }
            "m" | "l" => {
                if token == "m" {
                    path.clear();
                }
                if let [x, y] = *last(2) {
                    path.push((x, y));
                }
            }
            "f" => {
                let xs = path.iter().map(|point| point.0);
                let ys = path.iter().map(|point| point.1);
                let (left, right) = (
                    xs.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                );
                let (top, bottom) = (
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                );
                page.rects.push(Rect {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                    color,
                });
                path.clear();
            }
            "Tm" => {
                if let [.., x, baseline] = *last(6) {
                    page.lines.push(TextLine { x, baseline, color });
                }
            }
            _ => {}
        }
        numbers.clear();
    }
    page
}

fn render_with(engine: &Engine, json: &str) -> Vec<Page> {
    let output = engine
        .render_detailed(json.as_bytes())
        .unwrap_or_else(|error| panic!("render failed: {error}"));
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    let pages: Vec<Page> = page_contents(&output.pdf)
        .iter()
        .map(|content| parse(content))
        .collect();
    assert_eq!(pages.len(), output.page_count);
    pages
}

fn render(json: &str) -> Vec<Page> {
    render_with(&engine(), json)
}

/// One page `width` × `height` with page classes and children JSON.
fn page(width: f32, height: f32, class: &str, children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":{width},"height":{height}}},"className":"{class}","children":[{children}]}}]}}"#
    )
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "expected {expected}, got {actual}"
    );
}

fn assert_rect(rect: Rect, x: f32, y: f32, width: f32, height: f32) {
    assert_close(rect.x, x);
    assert_close(rect.y, y);
    assert_close(rect.width, width);
    assert_close(rect.height, height);
}

#[test]
fn block_boxes_fill_the_content_width_and_take_explicit_sizes() {
    let pages = render(&page(
        200.0,
        200.0,
        "p-[10pt]",
        r##"{"t":"view","className":"bg-[#ff0000] h-[20pt]"},
            {"t":"view","className":"bg-[#00ff00] w-1/2 h-[10pt]"},
            {"t":"view","className":"bg-[#0000ff] w-[50pt] h-[10pt] mx-auto"}"##,
    ));
    assert_rect(pages[0].rect(RED), 10.0, 10.0, 180.0, 20.0);
    assert_rect(pages[0].rect(GREEN), 10.0, 30.0, 90.0, 10.0);
    assert_rect(pages[0].rect(BLUE), 75.0, 40.0, 50.0, 10.0);
}

#[test]
fn percentages_and_calc_resolve_against_the_containing_block() {
    let pages = render(&page(
        200.0,
        200.0,
        "px-[10pt]",
        r##"{"t":"view","className":"bg-[#ff0000] w-[calc(100%-20pt)] h-[10pt]"},
            {"t":"view","className":"w-[100pt]","children":[
                {"t":"view","className":"bg-[#00ff00] w-[25%] h-[10pt] ml-[10%]"}]}"##,
    ));
    assert_rect(pages[0].rect(RED), 10.0, 0.0, 160.0, 10.0);
    assert_rect(pages[0].rect(GREEN), 20.0, 10.0, 25.0, 10.0);
}

#[test]
fn padding_borders_and_margins_position_the_content() {
    let text = r##"{"t":"text","text":"Ab"}"##;
    let plain = render(&page(200.0, 200.0, "", text));
    let boxed = render(&page(
        200.0,
        200.0,
        "",
        &format!(
            r##"{{"t":"view","className":"mt-[10pt] ml-[5pt] p-[8pt] border-[2pt] border-[#0000ff] bg-[#ff0000]","children":[{text}]}}"##
        ),
    ));
    let (reference, line) = (plain[0].lines[0], boxed[0].lines[0]);
    assert_close(line.x, 15.0);
    assert_close(line.baseline, reference.baseline + 20.0);
    // Background over the border box; borders on all four sides.
    assert_rect(
        boxed[0].rect(RED),
        5.0,
        10.0,
        195.0,
        2.0 + 8.0 + 18.0 + 8.0 + 2.0,
    );
    let borders = boxed[0].rects_of(BLUE);
    assert_eq!(borders.len(), 4);
    assert_rect(borders[0], 5.0, 10.0, 195.0, 2.0);
}

#[test]
fn vertical_margins_collapse_like_css() {
    let pages = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"text","text":"A","className":"mb-[20pt] text-[#ff0000]"},
            {"t":"text","text":"B","className":"mt-[30pt] text-[#00ff00]"},
            {"t":"view","className":"mt-[10pt]","children":[
                {"t":"text","text":"C","className":"mt-[15pt] text-[#0000ff]"}]}"##,
    ));
    let a = pages[0].lines_of(RED)[0].baseline;
    let b = pages[0].lines_of(GREEN)[0].baseline;
    let c = pages[0].lines_of(BLUE)[0].baseline;
    assert_close(b - a, 18.0 + 30.0);
    // The child's margin collapses through its parent: max(10, 15).
    assert_close(c - b, 18.0 + 15.0);
}

#[test]
fn flex_rows_distribute_space_between_items() {
    let item = |color: &str, class: &str| {
        format!(r##"{{"t":"view","className":"bg-[{color}] w-[40pt] h-[10pt] {class}"}}"##)
    };
    let row = |class: &str, items: &[String]| {
        render(&page(
            200.0,
            200.0,
            "",
            &format!(
                r#"{{"t":"view","className":"flex {class}","children":[{}]}}"#,
                items.join(",")
            ),
        ))
    };
    let items = [
        item("#ff0000", ""),
        item("#00ff00", ""),
        item("#0000ff", ""),
    ];
    let gap = row("gap-[10pt]", &items);
    assert_close(gap[0].rect(GREEN).x, 50.0);
    assert_close(gap[0].rect(BLUE).x, 100.0);
    let between = row("justify-between", &items);
    assert_close(between[0].rect(GREEN).x, 80.0);
    assert_close(between[0].rect(BLUE).x, 160.0);
    let grow = row(
        "gap-[10pt]",
        &[item("#ff0000", ""), item("#00ff00", "grow")],
    );
    assert_close(grow[0].rect(GREEN).width, 150.0);
    // Text items sit on one baseline; flex-1 shares the width equally.
    let texts = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"view","className":"flex","children":[
            {"t":"text","text":"Left","className":"flex-1 text-[#ff0000]"},
            {"t":"text","text":"Right","className":"flex-1 text-[#00ff00] text-right"}]}"##,
    ));
    let (left, right) = (texts[0].lines_of(RED)[0], texts[0].lines_of(GREEN)[0]);
    assert_close(left.baseline, right.baseline);
    assert_close(left.x, 0.0);
    assert!(right.x > 150.0 && right.x < 200.0, "{right:?}");
}

#[test]
fn flex_columns_align_and_wrapping_rows_break_into_lines() {
    let column = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"view","className":"flex flex-col items-center gap-[5pt]","children":[
            {"t":"view","className":"bg-[#ff0000] w-[40pt] h-[10pt]"},
            {"t":"view","className":"bg-[#00ff00] w-[60pt] h-[10pt]"}]}"##,
    ));
    assert_rect(column[0].rect(RED), 80.0, 0.0, 40.0, 10.0);
    assert_rect(column[0].rect(GREEN), 70.0, 15.0, 60.0, 10.0);
    let wrap = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"view","className":"flex flex-wrap gap-[10pt]","children":[
            {"t":"view","className":"bg-[#ff0000] w-[120pt] h-[10pt]"},
            {"t":"view","className":"bg-[#00ff00] w-[120pt] h-[10pt]"}]}"##,
    ));
    assert_rect(wrap[0].rect(GREEN), 0.0, 20.0, 120.0, 10.0);
}

#[test]
fn grids_size_tracks_and_place_items() {
    let cell = |color: &str| format!(r##"{{"t":"view","className":"bg-[{color}] h-[20pt]"}}"##);
    let pages = render(&page(
        200.0,
        200.0,
        "",
        &format!(
            r#"{{"t":"view","className":"grid grid-cols-2 gap-[10pt]","children":[{},{},{}]}}"#,
            cell("#ff0000"),
            cell("#00ff00"),
            cell("#0000ff")
        ),
    ));
    assert_rect(pages[0].rect(RED), 0.0, 0.0, 95.0, 20.0);
    assert_rect(pages[0].rect(GREEN), 105.0, 0.0, 95.0, 20.0);
    assert_rect(pages[0].rect(BLUE), 0.0, 30.0, 95.0, 20.0);
    let tracks = render(&page(
        200.0,
        200.0,
        "",
        &format!(
            r#"{{"t":"view","className":"grid grid-cols-[50pt_1fr]","children":[{},{}]}},
               {{"t":"view","className":"grid grid-cols-3","children":[{{"t":"view","className":"col-span-2 bg-[#0000ff] h-[5pt]"}}]}}"#,
            cell("#ff0000"),
            cell("#00ff00")
        ),
    ));
    assert_rect(tracks[0].rect(RED), 0.0, 0.0, 50.0, 20.0);
    assert_rect(tracks[0].rect(GREEN), 50.0, 0.0, 150.0, 20.0);
    assert_close(tracks[0].rect(BLUE).width, 200.0 * 2.0 / 3.0);
}

#[test]
fn grids_without_a_known_width_shrink_to_fit_before_sizing_their_columns() {
    // Each case: the grid (blue) and its two cells (red, green) as x and width.
    let boxes = |children: &str| {
        let pages = render(&page(200.0, 200.0, "", children));
        [BLUE, RED, GREEN].map(|color| {
            let rect = pages[0].rect(color);
            [rect.x.round(), rect.width.round()]
        })
    };
    let text = r#"{"t":"text","text":"a b c d e f g h"}"#;
    // Positioned: max-width applies before the columns divide the width.
    let positioned = boxes(&format!(
        r##"{{"t":"view","className":"relative h-[50pt]","children":[
            {{"t":"view","className":"absolute top-0 left-0 grid grid-cols-2 max-w-[100pt] bg-[#0000ff]","children":[
                {{"t":"view","className":"bg-[#ff0000]","children":[{text}]}},
                {{"t":"view","className":"bg-[#00ff00]","children":[{text}]}}]}}]}}"##
    ));
    assert_eq!(positioned, [[0.0, 100.0], [0.0, 50.0], [50.0, 50.0]]);
    let cells = r##"{"t":"view","className":"bg-[#ff0000] w-[30pt] h-[10pt]"},
        {"t":"view","className":"bg-[#00ff00] w-[30pt] h-[10pt]"}"##;
    let fit = boxes(&format!(
        r##"{{"t":"view","className":"w-fit grid grid-cols-[auto_auto] bg-[#0000ff]","children":[{cells}]}}"##
    ));
    assert_eq!(fit, [[0.0, 60.0], [0.0, 30.0], [30.0, 30.0]]);
    let centered = boxes(&format!(
        r##"{{"t":"view","className":"flex flex-col items-center","children":[
            {{"t":"view","className":"grid grid-cols-2 bg-[#0000ff]","children":[{cells}]}}]}}"##
    ));
    assert_eq!(centered, [[70.0, 60.0], [70.0, 30.0], [100.0, 30.0]]);
}

#[test]
fn only_anywhere_and_break_all_reduce_the_min_content_track_width() {
    use rentnerpdf::text::ParagraphStyle;

    let engine = engine();
    let measure = |text| {
        engine
            .layout_paragraph(text, &ParagraphStyle::default())
            .expect("measure")
            .width()
    };
    let text = "MMMMMMMM";
    for (class, width) in [
        ("wrap-normal", measure(text)),
        ("wrap-break-word", measure(text)),
        ("wrap-anywhere", measure("M")),
        ("break-all", measure("M")),
    ] {
        let children = format!(
            r##"{{"t":"view","className":"grid grid-cols-[min-content_1fr]","children":[
                {{"t":"text","className":"{class}","text":"{text}"}},
                {{"t":"view","className":"bg-[#ff0000] h-[10pt]"}}
            ]}}"##,
        );
        let pages = render_with(&engine, &page(200.0, 200.0, "", &children));
        assert_close(pages[0].rect(RED).x, width);
    }
}

#[test]
fn nowrap_text_keeps_its_whole_width_as_min_content() {
    use rentnerpdf::text::ParagraphStyle;

    let engine = engine();
    let measure = |text| {
        engine
            .layout_paragraph(text, &ParagraphStyle::default())
            .expect("measure")
            .width()
    };
    let text = "net 30 days";
    for (class, width) in [
        ("", measure("days")),
        ("whitespace-nowrap", measure(text)),
        ("text-nowrap", measure(text)),
    ] {
        let children = format!(
            r##"{{"t":"view","className":"grid grid-cols-[min-content_1fr]","children":[
                {{"t":"text","className":"{class}","text":"{text}"}},
                {{"t":"view","className":"bg-[#ff0000] h-[10pt]"}}
            ]}}"##,
        );
        let pages = render_with(&engine, &page(200.0, 200.0, "", &children));
        assert_close(pages[0].rect(RED).x, width);
    }
}

#[test]
fn clipped_grid_items_let_auto_minimum_tracks_shrink() {
    // `truncate` hides overflow, so the text has no content-based minimum
    // and its column shrinks to leave room for the other one, as in
    // browsers. A `min-content` column still fits the whole line.
    let text = "A very long project name that overflows";
    let red_x = |columns: &str| {
        let children = format!(
            r##"{{"t":"view","className":"grid {columns} w-[100pt]","children":[
                {{"t":"text","className":"truncate","text":"{text}"}},
                {{"t":"view","className":"bg-[#ff0000] h-[10pt] w-[20pt]"}}
            ]}}"##,
        );
        let output = engine()
            .render_detailed(page(200.0, 200.0, "", &children).as_bytes())
            .expect("render");
        assert!(output.warnings.is_empty(), "{:?}", output.warnings);
        // The text's clip comes first, before the y-flip.
        let pages: Vec<Page> = common::tagged_page_contents(&output.pdf)
            .iter()
            .map(|content| parse(content))
            .collect();
        pages[0].rect(RED).x
    };
    assert_close(red_x("grid-cols-[1fr_auto]"), 80.0);
    assert_close(red_x("grid-cols-[auto_auto]"), 80.0);
    assert!(red_x("grid-cols-[min-content_auto]") > 100.0);
}

#[test]
fn flex_items_can_shrink_below_their_preferred_width_to_their_content_minimum() {
    let pages = render(&page(
        200.0,
        100.0,
        "",
        r##"{"t":"view","className":"flex w-[70pt]","children":[
            {"t":"view","className":"w-[80pt] bg-[#ff0000]","children":[{"t":"text","text":"A"}]},
            {"t":"view","className":"w-[80pt] bg-[#00ff00]","children":[{"t":"text","text":"B"}]}]}"##,
    ));
    assert_rect(pages[0].rect(RED), 0.0, 0.0, 35.0, 18.0);
    assert_rect(pages[0].rect(GREEN), 35.0, 0.0, 35.0, 18.0);
}

#[test]
fn baseline_groups_share_their_items_baseline_inside_a_taller_container() {
    for (class, y) in [
        ("flex", 10.0),
        ("flex flex-wrap-reverse content-start", 45.0),
        ("grid grid-cols-2", 10.0),
    ] {
        let children = format!(
            r##"{{"t":"view","className":"{class} h-[55pt] items-baseline","children":[
            {{"t":"view","className":"w-[20pt] h-[10pt] bg-[#ff0000]"}},
            {{"t":"view","className":"w-[20pt] h-[20pt] bg-[#00ff00]"}}]}}"##
        );
        let pages = render(&page(100.0, 100.0, "", &children));
        let first = pages[0].rect(RED);
        let second = pages[0].rect(GREEN);
        assert_close(first.y, y);
        assert_close(first.y + first.height, second.y + second.height);
    }
}

#[test]
fn absolute_auto_margins_share_space_between_opposing_insets() {
    let pages = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"view","className":"relative w-[150pt] h-[100pt]","children":[
            {"t":"view","className":"absolute inset-0 m-auto w-[30pt] h-[20pt] bg-[#ff0000]"}]}"##,
    ));
    assert_rect(pages[0].rect(RED), 60.0, 40.0, 30.0, 20.0);
}

#[test]
fn a_baseline_groups_height_includes_margins_on_both_sides_of_the_shared_baseline() {
    for display in ["flex", "grid grid-cols-2"] {
        let children = format!(
            r##"{{"t":"view","className":"{display} items-baseline","children":[
            {{"t":"view","className":"mt-[8pt] h-[20pt] w-[25pt]"}},
            {{"t":"view","className":"mb-[12pt] h-[12pt] w-[25pt]"}}]}},
            {{"t":"view","className":"bg-[#ff0000] h-[1pt] w-[2pt]"}}"##
        );
        let pages = render(&page(100.0, 100.0, "", &children));
        assert_close(pages[0].rect(RED).y, 40.0);
    }
}

#[test]
fn hidden_boxes_take_no_space_and_positioned_boxes_leave_the_flow() {
    let pages = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"text","text":"A","className":"text-[#ff0000]"},
            {"t":"text","text":"hidden","className":"hidden"},
            {"t":"view","className":"relative h-[50pt]","children":[
                {"t":"view","className":"absolute right-0 top-[5pt] w-[10pt] h-[10pt] bg-[#00ff00]"},
                {"t":"view","className":"relative left-[20pt] top-[3pt] w-[10pt] h-[10pt] bg-[#0000ff]"}]}"##,
    ));
    assert_eq!(pages[0].lines.len(), 1, "the hidden text is not drawn");
    assert_rect(pages[0].rect(GREEN), 190.0, 18.0 + 5.0, 10.0, 10.0);
    assert_rect(pages[0].rect(BLUE), 20.0, 18.0 + 3.0, 10.0, 10.0);
}

#[test]
fn absolutely_positioned_page_children_are_measured_from_the_page_edges() {
    let pages = render(&page(
        200.0,
        200.0,
        "p-[20pt]",
        r##"{"t":"text","text":"Body"},
            {"t":"view","className":"absolute top-[5pt] left-[5pt] w-[10pt] h-[10pt] bg-[#ff0000]"},
            {"t":"view","className":"absolute bottom-[5pt] right-[5pt] w-[10pt] h-[10pt] bg-[#00ff00]"},
            {"t":"view","className":"absolute left-[30pt] w-[10pt] h-[10pt] bg-[#0000ff]"}"##,
    ));
    assert_rect(pages[0].rect(RED), 5.0, 5.0, 10.0, 10.0);
    assert_rect(pages[0].rect(GREEN), 185.0, 185.0, 10.0, 10.0);
    // Without vertical insets the box keeps its static position in the flow.
    assert_rect(pages[0].rect(BLUE), 30.0, 20.0 + 18.0, 10.0, 10.0);
}

#[test]
fn absolute_shrink_to_fit_widths_end_at_the_containing_block() {
    // Like CSS 2.1 §10.3.7: the available width leaves out the set inset
    // (or the static position without insets) and the margins.
    let text = r#"{"t":"text","text":"a b c d e f g h i j k l m n o p q r s t"}"#;
    let pages = render(&page(
        200.0,
        200.0,
        "",
        &format!(
            r##"{{"t":"view","className":"relative w-[150pt] h-[100pt] pl-[100pt]","children":[
                {{"t":"view","className":"absolute left-[90pt] ml-[10pt] top-0 bg-[#ff0000]","children":[{text}]}},
                {{"t":"view","className":"absolute right-[100pt] top-0 bg-[#00ff00]","children":[{text}]}},
                {{"t":"view","className":"absolute bg-[#0000ff]","children":[{text}]}}]}}"##
        ),
    ));
    let red = pages[0].rect(RED);
    let green = pages[0].rect(GREEN);
    let blue = pages[0].rect(BLUE);
    assert_eq!(
        [red.x, red.width, green.x, green.width, blue.x, blue.width].map(f32::round),
        [100.0, 50.0, 0.0, 50.0, 100.0, 50.0]
    );
}

#[test]
fn a_flex_column_page_pushes_margin_auto_content_to_the_page_bottom() {
    let pages = render(&page(
        200.0,
        200.0,
        "flex flex-col p-[10pt]",
        r##"{"t":"text","text":"Body"},
            {"t":"view","className":"mt-auto h-[10pt] bg-[#ff0000]"}"##,
    ));
    assert_rect(pages[0].rect(RED), 10.0, 180.0, 180.0, 10.0);
}

#[test]
fn explicit_breaks_start_new_pages() {
    let pages = render(&page(
        200.0,
        200.0,
        "",
        r##"{"t":"text","text":"One","className":"text-[#ff0000] break-after-page"},
            {"t":"text","text":"Two","className":"text-[#00ff00]"},
            {"t":"text","text":"Three","className":"text-[#0000ff] break-before-page"}"##,
    ));
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0].lines_of(RED).len(), 1);
    assert_eq!(pages[1].lines_of(GREEN).len(), 1);
    assert_eq!(pages[2].lines_of(BLUE).len(), 1);
}

#[test]
fn keep_with_next_moves_a_heading_to_the_next_page() {
    // 90 pt pages hold five lines: three lines and the heading leave one
    // line for the paragraph, fewer than its two orphans.
    let children = |heading_class: &str| {
        format!(
            r##"{{"t":"text","text":"1\n2\n3"}},
                {{"t":"text","text":"Heading","className":"text-[#ff0000] {heading_class}"}},
                {{"t":"text","text":"a\nb\nc\nd","className":"text-[#00ff00]"}}"##
        )
    };
    let kept = render(&page(200.0, 90.0, "", &children("keep-with-next")));
    assert_eq!(kept.len(), 2);
    assert!(kept[0].lines_of(RED).is_empty());
    assert_eq!(kept[1].lines_of(RED).len(), 1);
    assert_eq!(kept[1].lines_of(GREEN).len(), 4);
    let plain = render(&page(200.0, 90.0, "", &children("")));
    assert_eq!(plain[0].lines_of(RED).len(), 1);
}

#[test]
fn split_boxes_slice_their_background_and_borders_across_pages() {
    let lines = ["Line"; 8].join("\\n");
    let pages = render(&page(
        200.0,
        100.0,
        "py-[5pt]",
        &format!(
            r##"{{"t":"view","className":"bg-[#ff0000] border-t-[2pt] border-b-[3pt] border-[#0000ff]","children":[{{"t":"text","text":"{lines}"}}]}}"##
        ),
    ));
    assert_eq!(pages.len(), 2);
    // The first fragment reaches the content bottom and has the top border.
    assert_rect(pages[0].rect(RED), 0.0, 5.0, 200.0, 90.0);
    assert_rect(pages[0].rect(BLUE), 0.0, 5.0, 200.0, 2.0);
    assert_eq!(pages[0].lines.len(), 4);
    // The last fragment starts at the content top and has the bottom border.
    assert_eq!(pages[1].lines.len(), 4);
    assert_rect(pages[1].rect(RED), 0.0, 5.0, 200.0, 4.0 * 18.0 + 3.0);
    assert_rect(pages[1].rect(BLUE), 0.0, 5.0 + 72.0, 200.0, 3.0);
}

#[test]
fn generated_pages_count_against_max_pages() {
    let engine = Engine::new(EngineOptions {
        limits: Limits {
            max_pages: 2,
            ..Limits::default()
        },
        ..engine_options()
    })
    .expect("engine");
    let lines = ["Line"; 20].join("\\n");
    let error = engine
        .render(
            page(
                200.0,
                90.0,
                "",
                &format!(r#"{{"t":"text","text":"{lines}"}}"#),
            )
            .as_bytes(),
        )
        .expect_err("more than two pages");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    let fits = render_with(
        &engine,
        &page(200.0, 90.0, "", r#"{"t":"text","text":"a"}"#),
    );
    assert_eq!(fits.len(), 1);
}

/// A table with a blue header row and `rows` green body rows of 12 pt.
fn table_page(height: f32, rows: usize, table: &str) -> String {
    let body: Vec<String> = (0..rows)
        .map(|index| {
            format!(
                r#"{{"t":"row","className":"bg-[#00ff00]","children":[{{"t":"cell","children":[{{"t":"text","text":"Row {index}"}}]}},{{"t":"cell","value":{}}}]}}"#,
                (index + 1) * 100
            )
        })
        .collect();
    let sum = table.contains("runningTotals");
    page(
        200.0,
        height,
        "text-[10pt] leading-[12pt]",
        &format!(
            r#"{{"t":"table","columns":[{{"width":"1fr"}},{{"width":60,"sum":{sum},"align":"right","format":{{"minorUnits":2}}}}]{table},"children":[{{"t":"row","header":true,"className":"bg-[#0000ff]","children":[{{"t":"cell","children":[{{"t":"text","text":"Item"}}]}},{{"t":"cell","children":[{{"t":"text","text":"Amount"}}]}}]}},{}]}}"#,
            body.join(",")
        ),
    )
}

#[test]
fn tables_repeat_their_header_rows_on_every_page() {
    // 100 pt pages hold the header and seven 12 pt rows.
    let pages = render(&table_page(100.0, 15, ""));
    assert_eq!(pages.len(), 3);
    let body: Vec<usize> = pages
        .iter()
        .map(|page| page.rects_of(GREEN).len())
        .collect();
    assert_eq!(body, vec![7, 7, 1]);
    for page in &pages {
        let header = page.rects_of(BLUE);
        assert_eq!(header.len(), 1);
        assert_rect(header[0], 0.0, 0.0, 200.0, 12.0);
        assert_close(page.rects_of(GREEN)[0].y, 12.0);
    }
}

#[test]
fn table_cells_take_their_column_widths_and_alignment() {
    let pages = render(&page(
        300.0,
        200.0,
        "text-[10pt] leading-[12pt]",
        r#"{"t":"table","className":"gap-x-[10pt]","columns":[{"width":80},{"width":"1fr","align":"right"}],"children":[{"t":"row","children":[{"t":"cell","className":"bg-[#ff0000]","children":[{"t":"text","text":"a"}]},{"t":"cell","className":"bg-[#00ff00] px-[5pt]","children":[{"t":"text","text":"b"}]}]}]}"#,
    ));
    let page = &pages[0];
    assert_rect(page.rect(RED), 0.0, 0.0, 80.0, 12.0);
    assert_rect(page.rect(GREEN), 90.0, 0.0, 210.0, 12.0);
    // The right column's text ends at its right padding.
    let right = page.lines[1];
    assert!(right.x > 270.0 && right.x < 295.0, "{right:?}");
}

#[test]
fn table_column_widths_take_calc_lengths_with_negative_parts() {
    let table = |widths: &str| {
        page(
            300.0,
            200.0,
            "text-[10pt] leading-[12pt]",
            &format!(
                r#"{{"t":"table","className":"gap-x-[10pt]","columns":[{widths}],"children":[{{"t":"row","children":[{{"t":"cell","className":"bg-[#ff0000]","children":[{{"t":"text","text":"a"}}]}},{{"t":"cell","className":"bg-[#00ff00]","children":[{{"t":"text","text":"b"}}]}},{{"t":"cell","className":"bg-[#0000ff]","children":[{{"t":"text","text":"c"}}]}}]}}]}}"#
            ),
        )
    };
    let pages = render(&table(
        r#"{"width":"calc(50% - 10pt)"},{"width":"calc(4em - 1pt)"},{"width":"1fr"}"#,
    ));
    let page = &pages[0];
    // Half of the 300 pt table minus 10 pt; 4 em at 10 pt minus 1 pt.
    assert_rect(page.rect(RED), 0.0, 0.0, 140.0, 12.0);
    assert_rect(page.rect(GREEN), 150.0, 0.0, 39.0, 12.0);
    assert_rect(page.rect(BLUE), 199.0, 0.0, 101.0, 12.0);
    // A width below zero for every table and font size stays invalid.
    for width in ["-10pt", "calc(-50% - 1em)"] {
        let output = engine()
            .render_detailed(table(&format!(r#"{{"width":"{width}"}},{{}},{{}}"#)).as_bytes())
            .expect("render");
        let codes: Vec<WarningCode> = output.warnings.iter().map(Warning::code).collect();
        assert_eq!(codes, [WarningCode::InvalidValue], "{width}");
    }
}

#[test]
fn running_totals_close_and_open_the_pages_of_a_table() {
    let totals = r#","runningTotals":{"carryForwardLabel":"Carried forward","broughtForwardLabel":"Brought forward","className":"bg-[#ff0000]"}"#;
    // 100 pt pages hold the header, six rows and the carried-forward row.
    let pages = render(&table_page(100.0, 15, totals));
    assert_eq!(pages.len(), 3);
    let totals: Vec<Vec<f32>> = pages
        .iter()
        .map(|page| page.rects_of(RED).iter().map(|rect| rect.y).collect())
        .collect();
    // Carried forward at the bottom of the first page, brought forward below
    // the header and carried forward again on the second, brought forward on
    // the last.
    assert_eq!(totals[0].len(), 1);
    assert_eq!(totals[1].len(), 2);
    assert_eq!(totals[2].len(), 1);
    assert_close(totals[1][0], 12.0);
    assert_close(totals[2][0], 12.0);
    let body: Vec<usize> = pages
        .iter()
        .map(|page| page.rects_of(GREEN).len())
        .collect();
    assert_eq!(body.iter().sum::<usize>(), 15);
}
