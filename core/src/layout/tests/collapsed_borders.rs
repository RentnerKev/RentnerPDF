//! Tables with `border-collapse`: which border the line between two cells
//! gets, where the lines are and how much room they take, also on the pages
//! of a long table. The rules are those of Chromium.

use std::cmp::Ordering;

use super::paint::prepared;
use super::view;
use crate::display::{
    ArtifactKind, DisplayItem, DisplayList, DisplayPage, LineCap, Mark, Segment, StrokedPath,
};

const RED: u32 = 0xff_00_00;
const BLUE: u32 = 0x00_00_ff;

/// A cell 20 pt high.
fn cell(class: &str) -> String {
    cell_with(class, "")
}

fn cell_with(class: &str, props: &str) -> String {
    format!(r#"{{"t":"cell","className":"h-[20pt] {class}"{props},"children":[]}}"#)
}

fn row(class: &str, cells: &[String]) -> String {
    row_with(class, "", cells)
}

fn row_with(class: &str, props: &str, cells: &[String]) -> String {
    format!(
        r#"{{"t":"row","className":"{class}"{props},"children":[{}]}}"#,
        cells.join(",")
    )
}

/// A table with collapsed borders and `columns` columns of 40 pt.
fn table(class: &str, columns: usize, rows: &[String]) -> String {
    table_with(class, "", columns, rows)
}

fn table_with(class: &str, props: &str, columns: usize, rows: &[String]) -> String {
    format!(
        r#"{{"t":"table","className":"border-collapse {class}"{props},"columns":[{}],"children":[{}]}}"#,
        vec![r#"{"width":40}"#; columns].join(","),
        rows.join(",")
    )
}

/// The display list of a tagged document 200 pt wide.
fn paint(height: f32, content: &str) -> DisplayList {
    prepared(&format!(
        r#"{{"v":1,"tagged":true,"meta":{{"lang":"en"}},"pages":[{{"size":{{"width":200,"height":{height}}},"children":[{content}]}}]}}"#
    ))
}

/// The left, top, right and bottom edge of an area and its color.
type Area = ([f32; 4], u32);

fn color(fill: crate::display::Fill) -> u32 {
    [fill.r, fill.g, fill.b]
        .into_iter()
        .fold(0, |color, value| {
            color << 8 | (value * 255.0).round() as u32
        })
}

/// The areas that a page fills, in the order they are painted.
fn areas(page: &DisplayPage) -> Vec<Area> {
    let round = |value: f32| (value * 100.0).round() / 100.0;
    let areas = page.items.iter().filter_map(|item| match item {
        DisplayItem::Rect(rect) => Some((
            [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height].map(round),
            color(rect.fill),
        )),
        _ => None,
    });
    areas.collect()
}

fn sorted(mut areas: Vec<Area>) -> Vec<Area> {
    areas.sort_by(|a, b| {
        let edges = a.0.iter().zip(&b.0).map(|(a, b)| a.total_cmp(b));
        edges.fold(Ordering::Equal, Ordering::then)
    });
    areas
}

/// The areas of the only page with `table`, which is as wide as its columns.
fn lines(table: &str) -> Vec<Area> {
    let list = paint(600.0, &view("flex items-start", &[table.to_owned()]));
    assert_eq!(list.pages.len(), 1);
    areas(&list.pages[0])
}

fn strokes(page: &DisplayPage) -> Vec<&StrokedPath> {
    let strokes = page.items.iter().filter_map(|item| match item {
        DisplayItem::Stroke(stroke) => Some(&**stroke),
        _ => None,
    });
    strokes.collect()
}

/// The color of the last area at a point.
fn color_at(areas: &[Area], x: f32, y: f32) -> Option<u32> {
    let is_there = |([left, top, right, bottom], _): &&Area| {
        *left < x && x < *right && *top < y && y < *bottom
    };
    areas.iter().rfind(is_there).map(|&(_, color)| color)
}

#[test]
fn neighbors_share_one_line_in_the_middle_of_both() {
    let cells = vec![cell("border-[2pt] border-[#ff0000]"); 2];
    let areas = lines(&table("", 2, &vec![row("", &cells); 2]));
    let expected = [
        // Equal lines of several cells are one area.
        [0.0, 0.0, 2.0, 42.0],
        [0.0, 0.0, 82.0, 2.0],
        [0.0, 20.0, 82.0, 22.0],
        [0.0, 40.0, 82.0, 42.0],
        [40.0, 0.0, 42.0, 42.0],
        [80.0, 0.0, 82.0, 42.0],
    ];
    assert_eq!(sorted(areas), expected.map(|area| (area, RED)));
}

#[test]
fn separate_borders_are_the_default() {
    let cells = vec![cell("border-[2pt] border-[#ff0000]"); 2];
    let separate = |class: &str| {
        let table = table(class, 2, &[row("", &cells)]);
        lines(&table.replace("border-collapse ", ""))
    };
    assert_eq!(separate(""), separate("border-separate"));
    // The last class wins, as everywhere.
    let collapsed = lines(&table("", 2, &[row("", &cells)]));
    assert_eq!(separate("border-separate border-collapse"), collapsed);
    assert_ne!(separate(""), collapsed);
}

/// The width and the color of the line between two cells, at 40 pt.
fn between(left: &str, right: &str) -> Option<(f32, u32)> {
    let cells = [
        cell(&format!("border-r border-[#ff0000] {left}")),
        cell(&format!("border-l border-[#0000ff] {right}")),
    ];
    let content = view("flex items-start", &[table("", 2, &[row("", &cells)])]);
    let list = paint(600.0, &content);
    let page = &list.pages[0];
    let filled = areas(page)
        .into_iter()
        .map(|([left, _, right, _], color)| (right - left, color));
    let stroked = strokes(page)
        .into_iter()
        .map(|stroke| (stroke.width, color(stroke.fill)));
    filled.chain(stroked).next()
}

#[test]
fn the_strongest_border_wins() {
    for (left, right, expected) in [
        ("border-r-[3pt]", "border-l-[2pt]", Some((3.0, RED))),
        ("border-r-[2pt]", "border-l-[3pt]", Some((3.0, BLUE))),
        // The width comes before the style.
        (
            "border-r-[3pt] border-dotted",
            "border-l-[2pt] border-double",
            Some((3.0, RED)),
        ),
        ("border-dotted", "border-dashed", Some((0.75, BLUE))),
        ("border-dashed", "border-dotted", Some((0.75, RED))),
        ("border-dashed", "", Some((0.75, BLUE))),
        ("", "border-double", Some((0.75, BLUE))),
        // Of equal ones, the first cell wins.
        ("", "", Some((0.75, RED))),
        ("border-none", "", Some((0.75, BLUE))),
        ("border-r-0", "", Some((0.75, BLUE))),
        // `border-hidden` leaves no line, however strong the other one is.
        ("border-hidden", "border-l-[9pt]", None),
        ("border-r-[9pt]", "border-hidden", None),
    ] {
        assert_eq!(between(left, right), expected, "{left} | {right}");
    }
}

#[test]
fn cells_win_over_rows_and_rows_over_the_table() {
    let top = |table_class: &str, row_class: &str, cell_class: &str| {
        let rows = [row(row_class, &[cell(cell_class)])];
        let areas = lines(&table(table_class, 1, &rows));
        areas
            .first()
            .map(|&([_, top, _, bottom], color)| (bottom - top, color))
    };
    let green = 0x00_ff_00;
    let borders = [
        "border-t-[2pt] border-[#ff0000]",
        "border-t-[2pt] border-[#0000ff]",
        "border-t-[2pt] border-[#00ff00]",
    ];
    assert_eq!(top(borders[0], borders[1], borders[2]), Some((2.0, green)));
    assert_eq!(top(borders[0], borders[1], ""), Some((2.0, BLUE)));
    assert_eq!(top(borders[0], "", ""), Some((2.0, RED)));
    let wide = "border-t-[4pt] border-[#ff0000]";
    assert_eq!(top(wide, borders[1], borders[2]), Some((4.0, RED)));
    assert_eq!(top(wide, "border-hidden", borders[2]), None);
}

#[test]
fn lines_of_rows_go_on_where_cells_are_missing() {
    let line = "border-b-[2pt] border-[#ff0000]";
    let rows = [row(line, &[cell("")]), row("", &[cell(""), cell("hidden")])];
    assert_eq!(
        lines(&table("", 2, &rows)),
        [([0.0, 19.0, 80.0, 21.0], RED)]
    );
}

#[test]
fn strong_lines_go_through_crossings() {
    // Two columns and two rows meet at (41, 21).
    let at_crossing = |across: &str, down: &str| {
        let class = |right: bool, bottom: bool| {
            let mut class = String::from("border-[0pt]");
            if right {
                class = format!("{class} border-r-[2pt] {down}");
            }
            if bottom {
                class = format!("{class} border-b-[2pt] {across}");
            }
            cell(&class)
        };
        let rows = [
            row("", &[class(true, false), class(false, true)]),
            row("", &[class(true, false), class(false, false)]),
        ];
        color_at(&lines(&table("", 2, &rows)), 40.5, 20.5)
    };
    let [red, blue] = ["border-r-[#ff0000]", "border-b-[#0000ff]"];
    // The line on the right belongs to the first cell.
    assert_eq!(at_crossing(blue, red), Some(RED));
    assert_eq!(
        at_crossing(&format!("{blue} border-double"), red),
        Some(BLUE)
    );
}

#[test]
fn sides_of_a_box_meet_at_its_corners_as_in_browsers() {
    let green = 0x00_ff_00;
    let class =
        "border-[4pt] border-t-[#ff0000] border-r-[#0000ff] border-b-[#00ff00] border-l-[#000000]";
    let corners = |props: &str| {
        let table = table_with("", props, 1, &[row("", &[cell(class)])]);
        let areas = lines(&table);
        [(2.0, 2.0), (42.0, 2.0), (2.0, 22.0), (42.0, 22.0)]
            .map(|(x, y)| color_at(&areas, x, y).expect("a line"))
    };
    assert_eq!(corners(""), [RED, BLUE, green, green]);
    assert_eq!(corners(r#","dir":"rtl""#), [0, RED, green, green]);
}

#[test]
fn spanning_cells_have_no_line_inside() {
    let class = "border-[2pt] border-[#ff0000]";
    let rows = [
        row("", &[cell_with(class, r#","colSpan":2"#), cell(class)]),
        row(
            "",
            &[
                cell_with(class, r#","rowSpan":2"#),
                cell(class),
                cell(class),
            ],
        ),
        row("", &[cell(class), cell(class)]),
    ];
    for (dir, mirrored) in [("ltr", false), ("rtl", true)] {
        let table = table_with("", &format!(r#","dir":"{dir}""#), 3, &rows);
        let areas = lines(&table);
        let color_at = |x: f32, y: f32| color_at(&areas, if mirrored { 122.0 - x } else { x }, y);
        assert_eq!(color_at(41.0, 11.0), None, "inside of two columns, {dir}");
        assert_eq!(color_at(81.0, 11.0), Some(RED), "{dir}");
        assert_eq!(color_at(21.0, 41.0), None, "inside of two rows, {dir}");
        assert_eq!(color_at(61.0, 41.0), Some(RED), "{dir}");
        assert_eq!(color_at(41.0, 31.0), Some(RED), "{dir}");
    }
}

#[test]
fn cells_and_the_table_keep_room_for_half_a_line() {
    let content = |class: &str| {
        let text = r#"{"t":"view","className":"h-[10pt] bg-[#0000ff]","children":[]}"#;
        format!(r#"{{"t":"cell","className":"align-top {class}","children":[{text}]}}"#)
    };
    let rows = [
        row(
            "",
            &[
                content("border-[4pt] border-[#ff0000] p-[1pt]"),
                content(""),
            ],
        ),
        row("", &[content(""), content("")]),
    ];
    // Neither the padding of the table and its rows nor gaps apply.
    for class in ["", "p-[5pt] gap-[7pt]"] {
        let areas = lines(&table(class, 2, &rows));
        let boxes: Vec<_> = areas.iter().filter(|area| area.1 == BLUE).collect();
        assert_eq!(
            boxes.iter().map(|area| area.0).collect::<Vec<_>>(),
            [
                // 2 pt of the table, half of the line and the padding.
                [5.0, 5.0, 39.0, 15.0],
                // Only the left side has a line.
                [44.0, 2.0, 82.0, 12.0],
                // Half of the line above the first cell.
                [2.0, 20.0, 42.0, 30.0],
                [42.0, 18.0, 82.0, 28.0],
            ],
            "{class}"
        );
    }
}

#[test]
fn dashes_dots_and_double_lines_keep_their_style() {
    let page = |class: &str| {
        let class = format!("border-t-[6pt] border-[#ff0000] {class}");
        let mut list = paint(600.0, &table("", 1, &[row("", &[cell(&class)])]));
        list.pages.remove(0)
    };
    let double = page("border-double");
    let double: Vec<_> = areas(&double)
        .iter()
        .map(|area| area.0[1..].to_vec())
        .collect();
    assert_eq!(double, [[0.0, 40.0, 2.0], [4.0, 40.0, 6.0]]);
    for (class, cap) in [
        ("border-dashed", LineCap::Butt),
        ("border-dotted", LineCap::Round),
    ] {
        let page = page(class);
        let strokes = strokes(&page);
        assert_eq!(strokes.len(), 1, "{class}");
        assert_eq!(strokes[0].cap, cap, "{class}");
        assert!(strokes[0].dash.is_some(), "{class}");
        let on_the_middle = |segment: &Segment| matches!(*segment, Segment::MoveTo(_, y) | Segment::LineTo(_, y) if (y - 3.0).abs() < 0.01);
        assert!(
            strokes[0].path.segments.iter().all(on_the_middle),
            "{class}"
        );
    }
}

#[test]
fn invisible_cells_keep_their_lines_and_hidden_ones_do_not() {
    let class = "border-[2pt] border-[#ff0000]";
    let with = |other: &str| {
        let cells = [
            cell(class),
            cell(&format!("border-[2pt] border-[#0000ff] {other}")),
        ];
        lines(&table("", 2, &[row("", &cells)]))
    };
    assert_eq!(with("invisible"), with(""));
    assert_eq!(color_at(&with("hidden"), 81.0, 11.0), None);
    let rows = [row("", &[cell(class)])];
    assert_eq!(lines(&table("invisible", 1, &rows)), []);
    // A hidden row leaves its neighbors next to each other.
    let rows = [
        row("", &[cell(class)]),
        row("hidden", &[cell("border-[9pt]")]),
        row("", &[cell(class)]),
    ];
    let shown = [rows[0].clone(), rows[2].clone()];
    assert_eq!(lines(&table("", 1, &rows)), lines(&table("", 1, &shown)));
}

/// Ten rows of 20 pt with lines of 2 pt on pages of 100 pt.
fn long_table(class: &str, props: &str, sections: bool) -> Vec<Vec<Area>> {
    let line = "border-y-[2pt] border-[#ff0000]";
    let mut rows = vec![row("", &[cell(line)]); 10];
    if sections {
        rows[0] = row_with("", r#","header":true"#, &[cell(line)]);
        rows[9] = row_with("", r#","footer":true"#, &[cell(line)]);
    }
    let list = paint(100.0, &table_with(class, props, 1, &rows));
    list.pages.iter().map(areas).collect()
}

fn horizontal(page: &[Area]) -> Vec<(f32, f32, u32)> {
    let lines = page.iter().filter(|(edges, _)| edges[2] - edges[0] > 20.0);
    let mut lines: Vec<_> = lines
        .map(|&([_, top, _, bottom], color)| (top, bottom, color))
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
}

#[test]
fn both_pages_of_a_break_have_the_whole_line() {
    let pages = long_table("", "", false);
    // Four rows and a line of 2 pt leave no room for a fifth row.
    let four: Vec<_> = (0..5)
        .map(|index| (index as f32 * 20.0, index as f32 * 20.0 + 2.0, RED))
        .collect();
    assert_eq!(pages.len(), 3);
    assert_eq!(horizontal(&pages[0]), four);
    assert_eq!(horizontal(&pages[1]), four);
    assert_eq!(horizontal(&pages[2]), four[..3]);
}

#[test]
fn repeated_rows_have_the_lines_of_the_table() {
    let pages = long_table("border-[4pt] border-[#0000ff]", "", true);
    assert!(pages.len() > 2);
    for page in &pages {
        let lines = horizontal(page);
        let (first, last) = (lines[0], lines[lines.len() - 1]);
        assert_eq!(first, (0.0, 4.0, BLUE));
        assert_eq!(last.2, BLUE);
        assert!((last.1 - last.0 - 4.0).abs() < 0.01);
        assert!(lines[1..lines.len() - 1].iter().all(|line| line.2 == RED));
    }
    // Without repeating them, the table's own line is only at its ends.
    let props = r#","repeatHeader":false,"repeatFooter":false"#;
    let pages = long_table("border-[4pt] border-[#0000ff]", props, true);
    let colors = |page: &[Area]| {
        let lines = horizontal(page);
        [lines[0].2, lines[lines.len() - 1].2]
    };
    assert_eq!(colors(&pages[0]), [BLUE, RED]);
    assert_eq!(colors(&pages[1]), [RED, RED]);
    assert_eq!(colors(&pages[pages.len() - 1]), [RED, BLUE]);
}

#[test]
fn split_rows_have_no_line_where_they_go_on() {
    let text = vec!["word"; 14].join("\\n");
    let tall = format!(
        r#"{{"t":"cell","className":"border-[2pt] border-[#ff0000] text-[8pt] leading-[10pt] whitespace-pre-line","children":[{{"t":"text","text":"{text}"}}]}}"#
    );
    let props = r#","splitRows":true"#;
    let list = paint(100.0, &table_with("", props, 1, &[row("", &[tall])]));
    assert_eq!(list.pages.len(), 2);
    let pages: Vec<_> = list
        .pages
        .iter()
        .map(|page| horizontal(&areas(page)).len())
        .collect();
    assert_eq!(pages, [1, 1]);
    let first = horizontal(&areas(&list.pages[0]));
    assert_eq!(first, [(0.0, 2.0, RED)]);
}

#[test]
fn running_totals_have_lines_too() {
    let cell = r##"{"t":"cell","className":"h-[20pt] border-[2pt] border-[#ff0000]","value":1}"##;
    let rows = vec![row("", &[cell.to_owned()]); 10].join(",");
    let table = format!(
        r##"{{"t":"table","className":"border-collapse","columns":[{{"width":40,"sum":true}}],"runningTotals":{{"carryForwardLabel":"","broughtForwardLabel":"","className":"h-[20pt] border-[4pt] border-[#0000ff]"}},"children":[{rows}]}}"##
    );
    let list = paint(120.0, &table);
    let pages: Vec<_> = list
        .pages
        .iter()
        .map(|page| horizontal(&areas(page)))
        .collect();
    assert!(pages.len() > 2);
    let ends = |page: &[(f32, f32, u32)]| [page[0], page[page.len() - 1]].map(|line| line.2);
    assert_eq!(ends(&pages[0]), [RED, BLUE]);
    assert_eq!(ends(&pages[1]), [BLUE, BLUE]);
    assert_eq!(ends(&pages[pages.len() - 1]), [BLUE, RED]);
    for page in &pages {
        assert!(page[page.len() - 1].1 <= 120.0, "inside the page: {page:?}");
        assert!(page[0].0 >= -0.01, "inside the page: {page:?}");
    }
}

#[test]
fn whole_and_split_tables_look_alike() {
    let class = "border-[2pt] border-[#ff0000]";
    let rows = [
        row("bg-[#eeeeee]", &[cell(class), cell("bg-[#0000ff]")]),
        row("border-[3pt]", &[cell(""), cell(class)]),
    ];
    let table = table("border-[4pt] w-[84pt]", 2, &rows);
    let split = areas(&paint(600.0, &table).pages[0]);
    assert_eq!(split, lines(&table));
}

#[test]
fn lines_are_artifacts_outside_of_the_clip() {
    let rows = [row("", &[cell("border-[2pt] border-[#ff0000]")])];
    let table = table("overflow-hidden", 1, &rows);
    for content in [table.clone(), view("flex items-start", &[table])] {
        let list = paint(600.0, &content);
        let page = &list.pages[0];
        let (mut depth, mut count) = (0, 0);
        for (index, item) in page.items.iter().enumerate() {
            match item {
                DisplayItem::PushClip(_) => depth += 1,
                DisplayItem::PopClip => depth -= 1,
                DisplayItem::Rect(_) => {
                    count += 1;
                    assert_eq!(depth, 0);
                    let mark = page.marks.iter().rfind(|span| span.start <= index);
                    assert_eq!(
                        mark.map(|span| span.mark),
                        Some(Mark::Artifact(ArtifactKind::Layout))
                    );
                }
                _ => {}
            }
        }
        assert_eq!((count, depth), (4, 0));
    }
}

#[test]
fn rounded_corners_apply_to_the_background_only() {
    let rows = [row("", &[cell("border-[2pt] border-[#ff0000]")])];
    let areas = |class: &str| lines(&table(class, 1, &rows));
    assert_eq!(areas("rounded-[6pt]"), areas(""));
}

#[test]
fn pages_of_tables_with_spans_find_the_cells_above() {
    let class = "border-[2pt] border-[#ff0000]";
    let rows = |pair: usize| {
        let blue = "border-[2pt] border-[#0000ff]";
        let first = if pair.is_multiple_of(2) { class } else { blue };
        [
            row("", &[cell_with(first, r#","rowSpan":2"#), cell(class)]),
            row("", &[cell(class)]),
        ]
    };
    let rows: Vec<_> = (0..10).flat_map(rows).collect();
    let list = paint(90.0, &table("", 2, &rows));
    assert_eq!(list.pages.len(), 5);
    for page in &list.pages {
        let areas = areas(page);
        let color_at = |x: f32, y: f32| color_at(&areas, x, y);
        // Two pairs: the line above the second one belongs to the first.
        assert_eq!(color_at(1.0, 30.0), Some(RED));
        assert_eq!(color_at(1.0, 70.0), Some(BLUE));
        assert_eq!(color_at(20.0, 21.0), None);
        assert_eq!(color_at(20.0, 41.0), Some(RED));
        assert_eq!(color_at(60.0, 21.0), Some(RED));
        assert_eq!(color_at(20.0, 81.0), Some(BLUE));
    }
}

#[test]
fn lines_are_part_of_the_group_of_a_table_with_opacity() {
    let rows = [row("", &[cell("border-[2pt] border-[#ff0000]")])];
    let table = table("opacity-50", 1, &rows);
    for content in [table.clone(), view("flex items-start", &[table])] {
        let list = paint(600.0, &content);
        let mut depth = 0;
        for item in &list.pages[0].items {
            match item {
                DisplayItem::PushOpacity(_) => depth += 1,
                DisplayItem::PopOpacity => depth -= 1,
                DisplayItem::Rect(_) => assert_eq!(depth, 1),
                _ => {}
            }
        }
        assert_eq!((areas(&list.pages[0]).len(), depth), (4, 0));
    }
}

#[test]
fn lines_belong_to_the_table_and_not_to_a_faded_or_moved_cell() {
    let line = "border-[2pt] border-[#ff0000]";
    let rows = |row_class: &str, class: &str| {
        [
            row(row_class, &[cell(&format!("{line} {class}")), cell(line)]),
            row("", &[cell(line), cell(line)]),
        ]
    };
    let plain = lines(&table("", 2, &rows("", "")));
    for class in ["opacity-0", "opacity-50", "scale-0", "translate-x-4"] {
        for (row_class, class) in [(class, ""), ("", class)] {
            let changed = lines(&table("", 2, &rows(row_class, class)));
            assert_eq!(changed, plain, "row `{row_class}`, cell `{class}`");
        }
    }
}

#[test]
fn faded_rows_next_to_others_keep_their_lines_on_pages() {
    let line = "border-[2pt] border-[#ff0000]";
    let pages = |class: &str| {
        let joined = [
            row(class, &[cell_with(line, r#","rowSpan":2"#), cell(line)]),
            row("", &[cell(line)]),
        ];
        let rows: Vec<String> = (0..4).flat_map(|_| joined.clone()).collect();
        let list = paint(100.0, &table("", 2, &rows));
        list.pages.iter().map(areas).collect::<Vec<_>>()
    };
    let plain = pages("");
    assert!(plain.len() > 1);
    assert_eq!(pages("opacity-50"), plain);
}

#[test]
fn rows_have_no_padding_even_with_the_classes_of_their_cells() {
    let class = "h-[20pt] p-[6pt]";
    let height = |row_class: &str| {
        let rows = [
            row(row_class, &[cell("p-[6pt]")]),
            row("", &[cell("")]),
            row("", &[cell("border-t-[2pt] border-[#ff0000]")]),
        ];
        lines(&table("", 1, &rows))
    };
    assert_eq!(height(class), height("h-[20pt]"));
}
