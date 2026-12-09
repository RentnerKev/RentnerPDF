//! Page templates (D-03, D-10): headers and footers take their space from
//! the content box, variants pick them per page, placeholders show each
//! page's number, the page counts and running markers. Text is 12 pt with
//! line height 1.5, so every line is 18 pt.

use super::super::fields::MarkerValues;
use super::super::paginate::WrapReason;
use super::{Laid, assert_close, lay_out, try_lay_out};
use crate::error::ErrorCode;
use crate::limits::Limits;

/// A text node of `count` lines.
fn lines(count: usize) -> String {
    let lines: Vec<String> = (1..=count).map(|line| format!("Line {line}")).collect();
    format!(r#"{{"t":"text","text":"{}"}}"#, lines.join("\\n"))
}

/// A text node with placeholders, for example `"Page ",{"t":"pageNumber"}`.
fn field(parts: &str) -> String {
    format!(r#"{{"t":"text","text":[{parts}]}}"#)
}

const PAGE_X_OF_Y: &str = r#""Page ",{"t":"pageNumber"}," of ",{"t":"totalPages"}"#;

/// One template 200 pt wide and `height` tall; `extra` adds fields.
fn document(height: f32, extra: &str, children: &[String]) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":{height}}}{extra},"children":[{}]}}]}}"#,
        children.join(",")
    )
}

/// The text of every glyph run per page, joined per page with `|`.
fn page_texts(laid: &mut Laid) -> Vec<String> {
    laid.display()
        .pages
        .iter()
        .map(|page| {
            page.glyph_runs()
                .map(|run| run.text.trim().to_owned())
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect()
}

#[test]
fn header_and_footer_take_their_space_from_the_content_box() {
    let json = document(
        200.0,
        &format!(r#","header":{},"footer":{}"#, lines(1), field(PAGE_X_OF_Y)),
        &[lines(20)],
    );
    let laid = lay_out(&json);
    // 200 pt minus an 18 pt header and an 18 pt footer hold 9 lines.
    let body = laid.node("pages[0].children[0]");
    assert_eq!(laid.line_fragments(body)[0], (0, 0..9));
    assert_eq!(laid.page_count(), 3);
    for page in &laid.pagination.pages {
        assert_close(page.area.top, 18.0);
        assert_close(page.area.bottom, 182.0);
        assert!(page.look.header.is_some() && page.look.footer.is_some());
    }
}

#[test]
fn footers_show_page_x_of_y_on_every_page() {
    let json = document(
        120.0,
        &format!(r#","footer":{}"#, field(PAGE_X_OF_Y)),
        &[lines(12)],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert_eq!(texts.len(), 3);
    for (index, text) in texts.iter().enumerate() {
        assert!(
            text.contains(&format!("Page {} of 3", index + 1)),
            "page {index}: {text}"
        );
    }
}

#[test]
fn reshaped_right_aligned_footers_match_full_layout_across_a_digit_boundary() {
    // Wrapping the same text in a block forces full region layout. The
    // extra wrapper has no style or geometry of its own.
    let footer = r#"{"t":"text","className":"pt-[3pt] text-right","text":["Page ",{"t":"pageNumber"}," of ",{"t":"totalPages"}]}"#;
    let geometries = |region: &str| {
        let json = document(65.0, &format!(r#","footer":{region}"#), &[lines(30)]);
        let mut laid = lay_out(&json);
        laid.display()
            .pages
            .into_iter()
            .map(|page| {
                page.glyph_runs()
                    .map(|run| (run.text.to_owned(), run.x.to_bits(), run.baseline.to_bits()))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let direct = geometries(footer);
    assert!(direct.len() >= 10);
    assert_eq!(
        direct,
        geometries(&format!(r#"{{"t":"view","children":[{footer}]}}"#))
    );
}

#[test]
fn footer_relayouts_when_measurement_and_paint_round_the_content_width_differently() {
    let json = document(
        100.0,
        r#","numbering":{"start":8,"format":"upper-roman"},"footer":{"t":"text","className":"pl-[2.111pt] pr-[168.502pt] text-right","text":["1 ",{"t":"pageNumber"}]}"#,
        &[
            r#"{"t":"text","text":"Hi"}"#.to_owned(),
            r#"{"t":"text","className":"break-before-page","text":"Hi"}"#.to_owned(),
        ],
    );
    let mut laid = lay_out(&json);
    let display = laid.display();
    let footers: Vec<_> = display
        .pages
        .iter()
        .flat_map(|page| page.glyph_runs().filter(|run| run.text.starts_with("1 ")))
        .collect();
    assert_eq!(footers.len(), 2);
    assert_eq!(footers[0].text, "1 VIII");
    assert_eq!(footers[1].text, "1 IX");
    assert_close(footers[1].baseline - footers[0].baseline, 18.0);
}

#[test]
fn the_footer_sits_at_the_bottom_of_the_content_box() {
    let json = document(
        200.0,
        r#","className":"py-[10pt]","footer":{"t":"text","text":"Footer"}"#,
        &[lines(1)],
    );
    let mut laid = lay_out(&json);
    let display = laid.display();
    let baselines: Vec<f32> = display.pages[0]
        .glyph_runs()
        .filter(|run| run.text.contains("Footer"))
        .map(|run| run.baseline)
        .collect();
    // The footer line spans 172–190 pt; its baseline is inside it.
    assert_eq!(baselines.len(), 1);
    assert!(
        baselines[0] > 172.0 && baselines[0] < 190.0,
        "{baselines:?}"
    );
}

#[test]
fn variants_pick_header_footer_and_letterhead_per_page() {
    // First page: no header; odd pages: "Odd" footer; last page: "Last" footer.
    let json = document(
        120.0,
        &format!(
            r#","header":{},"footer":{},"first":{{"header":null}},"odd":{{"footer":{}}},"last":{{"footer":{}}}"#,
            r#"{"t":"text","text":"Header"}"#,
            r#"{"t":"text","text":"Even"}"#,
            r#"{"t":"text","text":"Odd"}"#,
            r#"{"t":"text","text":"Last"}"#
        ),
        &[lines(14)],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    let count = texts.len();
    assert!(count >= 3, "{texts:?}");
    assert!(
        !texts[0].contains("Header") && texts[0].contains("Odd"),
        "{texts:?}"
    );
    assert!(texts[1].contains("Header") && texts[1].contains("Even"));
    assert!(texts[count - 1].contains("Last"));
    for text in &texts[..count - 1] {
        assert!(!text.contains("Last"), "{texts:?}");
    }
}

#[test]
fn content_that_does_not_fit_the_last_pages_area_continues_on_a_new_last_page() {
    // A 3-line last footer: the 5 lines that fit a normal page do not fit
    // the last page's area, so they continue on a new page.
    let json = document(
        108.0,
        &format!(r#","footer":{},"last":{{"footer":{}}}"#, lines(1), lines(3)),
        &[lines(5)],
    );
    let laid = lay_out(&json);
    let body = laid.node("pages[0].children[0]");
    assert_eq!(laid.page_count(), 2);
    // The first page ends where the last page's area (54 pt) would end.
    assert_eq!(laid.line_fragments(body), [(0, 0..3), (1, 3..5)]);
    let last = laid.pagination.pages.last().expect("pages");
    assert_close(last.area.bottom, 108.0 - 54.0);
    assert!(laid.pagination.pages[0].look.footer != last.look.footer);
}

#[test]
fn a_single_page_takes_the_first_and_the_last_variant() {
    let json = document(
        200.0,
        r#","first":{"header":{"t":"text","text":"First"}},"last":{"footer":{"t":"text","text":"Last"}}"#,
        &[lines(2)],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert_eq!(texts.len(), 1);
    assert!(texts[0].contains("First") && texts[0].contains("Last"));
}

#[test]
fn numbering_restarts_and_changes_format_per_template() {
    let json = format!(
        r#"{{"v":1,"pages":[
            {{"size":{{"width":200,"height":120}},"numbering":{{"format":"lower-roman"}},"footer":{},"children":[{}]}},
            {{"size":{{"width":200,"height":120}},"numbering":{{"start":1}},"footer":{},"children":[{}]}}
        ]}}"#,
        field(
            r#"{"t":"pageNumber"},"/",{"t":"totalPages","scope":"section"},"/",{"t":"totalPages"}"#
        ),
        lines(8),
        field(
            r#"{"t":"pageNumber"},"/",{"t":"totalPages","scope":"section"},"/",{"t":"totalPages","format":"upper-roman"}"#
        ),
        lines(8)
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert_eq!(texts.len(), 4, "{texts:?}");
    assert!(texts[0].contains("i/2/4"), "{texts:?}");
    assert!(texts[1].contains("ii/2/4"), "{texts:?}");
    assert!(texts[2].contains("1/2/IV"), "{texts:?}");
    assert!(texts[3].contains("2/2/IV"), "{texts:?}");
    let display = laid_display_labels(&json);
    assert_eq!(
        display,
        [
            (1, "lower-roman"),
            (2, "lower-roman"),
            (1, "decimal"),
            (2, "decimal")
        ]
    );
}

/// Page labels as (number, style) per page.
fn laid_display_labels(json: &str) -> Vec<(u64, &'static str)> {
    let mut laid = lay_out(json);
    laid.display()
        .pages
        .iter()
        .map(|page| {
            let label = page.label.expect("labeled pages");
            let style = match label.style {
                crate::ir::PageNumberFormat::Decimal => "decimal",
                crate::ir::PageNumberFormat::LowerRoman => "lower-roman",
                crate::ir::PageNumberFormat::UpperRoman => "upper-roman",
                crate::ir::PageNumberFormat::LowerAlpha => "lower-alpha",
                crate::ir::PageNumberFormat::UpperAlpha => "upper-alpha",
            };
            (label.number, style)
        })
        .collect()
}

#[test]
fn documents_without_numbering_have_no_page_labels() {
    let mut laid = lay_out(&document(120.0, "", &[lines(8)]));
    assert!(laid.display().pages.iter().all(|page| page.label.is_none()));
}

#[test]
fn page_number_formats() {
    use super::super::fields::format_number;
    use crate::ir::PageNumberFormat;
    let cases = [
        (4, PageNumberFormat::LowerRoman, "iv"),
        (1994, PageNumberFormat::UpperRoman, "MCMXCIV"),
        (4000, PageNumberFormat::UpperRoman, "4000"),
        (1, PageNumberFormat::LowerAlpha, "a"),
        (26, PageNumberFormat::UpperAlpha, "Z"),
        (27, PageNumberFormat::LowerAlpha, "aa"),
        (28, PageNumberFormat::UpperAlpha, "BB"),
        (54, PageNumberFormat::UpperAlpha, "BBB"),
        (12, PageNumberFormat::Decimal, "12"),
    ];
    for (value, style, expected) in cases {
        assert_eq!(format_number(value, style), expected, "{value} {style:?}");
    }
}

/// A heading that sets the `chapter` marker and starts a new page.
fn chapter(title: &str, break_before: bool) -> String {
    let class = if break_before {
        "break-before-page"
    } else {
        ""
    };
    format!(
        r#"{{"t":"text","text":"{title}","className":"{class}","markers":[{{"name":"chapter"}}]}}"#
    )
}

#[test]
fn markers_follow_the_content_with_first_last_start_and_first_except() {
    // Page 1: A (top) and B; page 2: B continues; page 3: C at the top.
    let json = document(
        120.0,
        "",
        &[
            chapter("A", false),
            lines(1),
            chapter("B", false),
            lines(6),
            chapter("C", true),
            lines(1),
        ],
    );
    let laid = lay_out(&json);
    let markers: Vec<&MarkerValues> = laid
        .facts
        .pages
        .iter()
        .map(|page| &page.markers[0])
        .collect();
    assert_eq!(markers.len(), 3);
    let value =
        |value: &Option<std::sync::Arc<str>>| value.as_deref().unwrap_or_default().to_owned();
    assert_eq!(
        (
            value(&markers[0].first),
            value(&markers[0].last),
            value(&markers[0].start)
        ),
        ("A".into(), "B".into(), "A".into())
    );
    assert_eq!(
        (
            value(&markers[1].entry),
            value(&markers[1].first),
            value(&markers[1].last)
        ),
        ("B".into(), String::new(), String::new())
    );
    assert_eq!(
        (value(&markers[2].entry), value(&markers[2].start)),
        ("B".into(), "C".into())
    );
}

#[test]
fn headers_show_running_markers() {
    let json = document(
        120.0,
        &format!(
            r#","header":{}"#,
            field(
                r#"{"t":"marker","name":"chapter"},"/",{"t":"marker","name":"chapter","select":"last"},"/",{"t":"marker","name":"chapter","select":"first-except"}"#
            )
        ),
        &[
            chapter("Alpha", false),
            lines(1),
            chapter("Beta", false),
            lines(8),
            chapter("Gamma", true),
            lines(1),
        ],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert!(texts[0].starts_with("Alpha/Beta/"), "{texts:?}");
    assert!(texts[1].starts_with("Beta/Beta/Beta"), "{texts:?}");
    assert!(
        texts
            .last()
            .is_some_and(|text| text.starts_with("Gamma/Gamma/")),
        "{texts:?}"
    );
}

#[test]
fn views_set_markers_with_a_value() {
    let json = document(
        120.0,
        &format!(
            r#","header":{}"#,
            field(r#""Customer: ",{"t":"marker","name":"customer"}"#)
        ),
        &[
            format!(
                r#"{{"t":"view","markers":[{{"name":"customer","value":"ACME GmbH"}}],"children":[{}]}}"#,
                lines(2)
            ),
            format!(
                r#"{{"t":"view","className":"break-before-page","markers":[{{"name":"customer","value":"Muster AG"}}],"children":[{}]}}"#,
                lines(2)
            ),
        ],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert!(texts[0].starts_with("Customer: ACME GmbH"), "{texts:?}");
    assert!(texts[1].starts_with("Customer: Muster AG"), "{texts:?}");
}

#[test]
fn a_header_that_grows_with_its_values_reserves_the_space_it_needs() {
    // The estimate is the first value ("A"); a later value wraps in the
    // 200 pt header, so the layout runs again with the space it needs.
    let long = "Chapter with a long title that wraps over several lines";
    let json = document(
        120.0,
        &format!(
            r#","header":{}"#,
            field(r#"{"t":"marker","name":"chapter"}"#)
        ),
        &[chapter("A", false), lines(2), chapter(long, true), lines(6)],
    );
    let laid = lay_out(&json);
    let pages = &laid.pagination.pages;
    // The header wraps on page 2; every page keeps the space it needs.
    assert!(pages[0].area.top > 18.0 + 0.01, "{}", pages[0].area.top);
    for (index, page) in pages.iter().enumerate() {
        assert_close(page.area.top, pages[0].area.top);
        for fragment in &page.fragments {
            assert!(fragment.y + 0.01 >= page.area.top, "page {index}");
        }
    }
}

#[test]
fn placeholders_in_the_content_get_the_values_of_their_page() {
    let json = document(
        120.0,
        "",
        &[
            field(r##""This document has ",{"t":"totalPages"}," pages.""##),
            lines(14),
            field(r##""You are on page ",{"t":"pageNumber"},".""##),
        ],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert!(
        texts[0].starts_with("This document has 3 pages."),
        "{texts:?}"
    );
    assert!(texts[2].contains("You are on page 3."), "{texts:?}");
}

#[test]
fn text_reshaped_after_the_pass_limit_keeps_every_line() {
    // "Total VIII" wraps in its 37 pt box and pushes the last of 31 boxes
    // (four per page) onto a ninth page; "Total IX" fits on one line and
    // leaves eight pages. The page count oscillates, so the last pass lays
    // out "IX" and paints "VIII" on two lines.
    let document = |total: &str| {
        let boxes = vec![r#"{"t":"view","className":"h-[10pt]"}"#; 31].join(",");
        format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":120,"height":46}},"className":"text-[10pt] leading-[10pt]","children":[{{"t":"text","className":"w-[37pt]","text":{total}}},{boxes}]}}]}}"#
        )
    };
    let mut wrapped = lay_out(&document(r#""Total VIII""#));
    assert_eq!(wrapped.page_count(), 9);
    assert_eq!(page_texts(&mut wrapped)[0], "Total|VIII");
    assert_eq!(lay_out(&document(r#""Total IX""#)).page_count(), 8);

    let mut laid = lay_out(&document(
        r#"["Total ",{"t":"totalPages","format":"upper-roman"}]"#,
    ));
    assert_eq!(laid.page_count(), 8);
    assert_eq!(page_texts(&mut laid)[0], "Total|VIII");
}

#[test]
fn repeated_table_headers_show_the_page_of_each_repetition() {
    let rows: Vec<String> = (0..12)
        .map(|index| format!(r#"{{"t":"row","children":[{{"t":"cell","children":[{{"t":"text","text":"Row {index}"}}]}}]}}"#))
        .collect();
    let json = document(
        120.0,
        "",
        &[format!(
            r#"{{"t":"table","children":[{{"t":"row","header":true,"children":[{{"t":"cell","children":[{}]}}]}},{}]}}"#,
            field(r#""Items, page ",{"t":"pageNumber"}"#),
            rows.join(",")
        )],
    );
    let mut laid = lay_out(&json);
    let texts = page_texts(&mut laid);
    assert!(texts.len() >= 3, "{texts:?}");
    for (index, text) in texts.iter().enumerate() {
        assert!(
            text.starts_with(&format!("Items, page {}", index + 1)),
            "{texts:?}"
        );
    }
}

#[test]
fn links_in_footers_are_clickable_on_every_page() {
    let json = document(
        120.0,
        r#","footer":{"t":"view","href":"https://example.com","children":[{"t":"text","text":"example.com"}]}"#,
        &[lines(12)],
    );
    let mut laid = lay_out(&json);
    let display = laid.display();
    assert_eq!(display.pages.len(), 3);
    for page in &display.pages {
        assert_eq!(page.links.len(), 1);
    }
}

#[test]
fn forward_destinations_use_the_first_drawn_mirrored_footer_geometry() {
    let extra = r#","className":"pl-[30pt] pr-[10pt]","mirrorMargins":true,
        "first":{"footer":null},
        "footer":{"t":"view","className":"pl-[3pt]","children":[
            {"t":"view","id":"contact","href":"https://example.com","children":[
                {"t":"text","text":["Page ",{"t":"pageNumber"}]}]}]}"#;
    let link = r##"{"t":"view","href":"#contact","children":[{"t":"text","text":"Contact"}]}"##;
    let mut laid = lay_out(&document(100.0, extra, &[link.to_owned(), lines(16)]));
    let display = laid.display();
    let target = &display
        .anchors
        .iter()
        .find(|anchor| anchor.name == "contact")
        .expect("footer destination")
        .position;
    assert_eq!(target.page, 1);
    let footer_link = &display.pages[1].links[0];
    assert_eq!((target.x, target.y), (footer_link.x, footer_link.y));
    assert_close(target.x, 13.0);
}

#[test]
fn a_header_that_leaves_no_room_is_an_error() {
    let json = document(60.0, &format!(r#","header":{}"#, lines(4)), &[lines(1)]);
    let Err(error) = try_lay_out(&json, &Limits::default()) else {
        panic!("a 72 pt header on a 60 pt page");
    };
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].header"));
}

#[test]
fn region_nodes_have_their_own_ir_paths() {
    let json = document(
        120.0,
        r#","first":{"footer":{"t":"view","children":[{"t":"text","text":"First"}]}}"#,
        &[lines(1)],
    );
    let laid = lay_out(&json);
    laid.node("pages[0].first.footer");
    laid.node("pages[0].first.footer.children[0]");
}

#[test]
fn diagnostics_of_content_under_a_header_name_the_content() {
    let json = document(
        100.0,
        &format!(r#","header":{}"#, lines(1)),
        &[
            lines(3),
            r#"{"t":"view","className":"h-[70pt]"}"#.to_owned(),
        ],
    );
    let laid = lay_out(&json);
    let fixed = laid.node("pages[0].children[1]");
    assert!(laid.has_diagnostic(fixed, WrapReason::DoesNotFit));
}

#[test]
fn tables_and_svgs_set_markers_with_a_value() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#;
    // A header row and seven rows of 18 pt do not fit the 102 pt area.
    let rows: Vec<String> = (1..=7)
        .map(|row| {
            format!(r#"{{"t":"row","children":[{{"t":"cell","children":[{{"t":"text","text":"Row {row}"}}]}}]}}"#)
        })
        .collect();
    let table = format!(
        r#"{{"t":"table","className":"break-before-page","markers":[{{"name":"section","value":"Prices"}}],"children":[
        {{"t":"row","header":true,"children":[{{"t":"cell","children":[{{"t":"text","text":"Item"}}]}}]}},
        {}
    ]}}"#,
        rows.join(",")
    );
    let json = document(
        120.0,
        &format!(
            r#","header":{}"#,
            field(r#""Section: ",{"t":"marker","name":"section"}"#)
        ),
        &[
            r#"{"t":"svg","asset":0,"markers":[{"name":"section","value":"Logo"}]}"#.to_owned(),
            table.replace('\n', ""),
        ],
    );
    let mut laid = super::try_lay_out_with_assets(&json, vec![svg.into()], &Limits::default())
        .expect("layout");
    let texts = page_texts(&mut laid);
    assert_eq!(texts.len(), 3, "{texts:?}");
    assert!(texts[0].starts_with("Section: Logo"), "{texts:?}");
    assert!(texts[1].starts_with("Section: Prices"), "{texts:?}");
    // The table continues: its marker is still the one in effect.
    assert!(texts[2].starts_with("Section: Prices"), "{texts:?}");
}

/// The left edge of every glyph run showing `text`, per page.
fn glyph_x(list: &crate::display::DisplayList, text: &str) -> Vec<(usize, f32)> {
    let mut found = Vec::new();
    for (index, page) in list.pages.iter().enumerate() {
        for run in page.glyph_runs() {
            if run.text.trim() == text {
                found.push((index, run.x));
            }
        }
    }
    found
}

#[test]
fn mirrored_margins_swap_the_side_margins_on_even_pages() {
    // 30 pt inner margin on the left of odd pages; 10 pt lines, 12 pt high.
    let page = |children: &str, mirror: bool| {
        format!(
            r#"{{"size":{{"width":200,"height":100}},"className":"pl-[30pt] pr-[10pt] text-[10pt] leading-[12pt]","mirrorMargins":{mirror},"header":{{"t":"text","text":"Head"}},"children":[{children}]}}"#
        )
    };
    let lines: Vec<String> = (1..=10).map(|line| format!("Line {line}")).collect();
    let content = format!(
        r#"{{"t":"view","className":"absolute left-0 top-0 w-[5pt]","children":[{{"t":"text","text":"L"}}]}},
        {{"t":"view","className":"absolute w-[5pt]","children":[{{"t":"text","text":"S"}}]}},
        {{"t":"view","className":"flex flex-wrap","dir":"rtl","children":[
            {{"t":"view","className":"w-[40pt]","children":[{{"t":"text","text":"A"}}]}},
            {{"t":"view","className":"w-[40pt]","children":[{{"t":"text","text":"B"}}]}}
        ]}},
        {{"t":"text","text":"{}"}}"#,
        lines.join("\\n")
    );
    let json = format!(
        r#"{{"v":1,"pages":[{},{}]}}"#,
        page(r#"{"t":"text","text":"Cover"}"#, false),
        page(&content, true),
    )
    .replace('\n', "");
    let mut laid = lay_out(&json);
    assert_eq!(laid.page_count(), 3);
    assert_close(laid.pagination.pages[0].shift, 0.0);
    assert_close(laid.pagination.pages[1].shift, -20.0);
    assert_close(laid.pagination.pages[2].shift, 0.0);
    // The second template starts on page 2, an even page: its content and
    // header move 20 pt to the left, the content box spans 10 to 170 pt.
    let list = laid.display();
    let head = glyph_x(&list, "Head");
    assert_eq!(head.len(), 3);
    assert_close(head[0].1, 30.0);
    assert_close(head[1].1, 10.0);
    assert_close(head[2].1, 30.0);
    let line_1 = glyph_x(&list, "Line 1");
    assert_eq!(line_1[0].0, 1);
    assert_close(line_1[0].1, 10.0);
    // The rest continues on an odd page.
    let line_10 = glyph_x(&list, "Line 10");
    assert_eq!(line_10[0].0, 2);
    assert_close(line_10[0].1, 30.0);
    // A box with a `left` inset is placed against the page and stays; one
    // at its static position moves with the content.
    let l = glyph_x(&list, "L");
    assert_eq!(l, [(1, 0.0)]);
    let s = glyph_x(&list, "S");
    assert_eq!(s.len(), 1);
    assert_close(s[0].1, 10.0);
    // The right-to-left row starts at the content box's right edge.
    let row = |index: usize| {
        let id = laid.node(&format!("pages[1].children[2].children[{index}]"));
        laid.pagination.pages[1]
            .fragments
            .iter()
            .find(|fragment| fragment.node == id)
            .map(|fragment| fragment.x)
            .expect("placed on the second page")
    };
    assert_close(row(0), 130.0);
    assert_close(row(1), 90.0);
}
