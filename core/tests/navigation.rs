//! Links, anchors, the document outline and metadata, checked in the PDF
//! objects (they are not visible in the rendered pages).
mod common;

use common::{assert_error, contains, engine, page_count};
use rentnerpdf::ErrorCode;

/// A 200 × 200 pt page with the given children (JSON).
fn page(children: &str) -> String {
    format!(r#"{{"size":{{"width":200,"height":200}},"children":[{children}]}}"#)
}

fn document(pages: &[String]) -> String {
    format!(r#"{{"v":1,"pages":[{}]}}"#, pages.join(","))
}

fn render(json: &str) -> Result<Vec<u8>, rentnerpdf::Error> {
    engine().render(json)
}

fn text(pdf: &[u8]) -> String {
    String::from_utf8_lossy(pdf).into_owned()
}

/// The numbers of every `/Rect [...]` entry, in object order.
fn rects(pdf: &[u8]) -> Vec<Vec<f32>> {
    let text = text(pdf);
    text.match_indices("/Rect[")
        .map(|(index, matched)| {
            let rest = &text[index + matched.len()..];
            let end = rest.find(']').expect("closing bracket");
            rest[..end]
                .split_whitespace()
                .map(|number| number.parse().expect("rect number"))
                .collect()
        })
        .collect()
}

fn assert_rect(actual: &[f32], expected: [f32; 4]) {
    assert!(
        actual.len() == 4
            && actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.01),
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn a_link_box_opens_its_uri() {
    let pdf = render(&document(&[page(
        r#"{"t":"view","className":"h-[40pt]"},{"t":"view","href":"https://example.com/invoice?id=42","className":"w-[100pt] h-[20pt]","children":[{"t":"text","text":"Pay online"}]}"#,
    )]))
    .expect("render");
    let pdf_text = text(&pdf);
    assert!(pdf_text.contains("/Subtype/Link"), "a link annotation");
    assert!(pdf_text.contains("/URI(https://example.com/invoice?id=42)"));
    assert!(!pdf_text.contains("/Tabs"));
    // 100 × 20 pt below a 40 pt box; PDF coordinates start at the bottom.
    let rects = rects(&pdf);
    assert_eq!(rects.len(), 1);
    assert_rect(&rects[0], [0.0, 140.0, 100.0, 160.0]);
}

#[test]
fn link_uris_are_written_in_ascii() {
    // ISO 32000-1 (12.6.4.7) wants the URI of a URI action in 7-bit ASCII:
    // UTF-8 bytes beyond it, spaces and control characters are
    // percent-encoded; existing escapes stay as they are.
    let pdf = render(&document(&[page(
        r#"{"t":"view","href":"https://example.com/straße?q=a b%20c","className":"w-[100pt] h-[20pt]"},
           {"t":"text","text":["Mail ",{"t":"span","href":"mailto:jürgen@example.de","text":"Jürgen"}]}"#,
    )]))
    .expect("render");
    let pdf_text = text(&pdf);
    assert!(pdf_text.contains("/URI(https://example.com/stra%C3%9Fe?q=a%20b%20c)"));
    assert!(pdf_text.contains("/URI(mailto:j%C3%BCrgen@example.de)"));
}

#[test]
fn inline_link_rectangles_follow_their_text_across_lines() {
    let pdf = render(&document(&[page(
        r#"{"t":"text","text":["Before ",{"t":"span","href":"https://example.com/inline",
            "text":["first ",{"t":"span","role":"strong","className":"font-bold","text":"part"},"\nsecond"]}," after"]}"#,
    )]))
    .expect("render");
    let pdf_text = text(&pdf);
    assert_eq!(pdf_text.matches("/Subtype/Link").count(), 2);
    assert_eq!(
        pdf_text.matches("/URI(https://example.com/inline)").count(),
        1
    );
    let actions: Vec<_> = pdf_text
        .split("/Subtype/Link")
        .skip(1)
        .map(|annotation| {
            let (_, action) = annotation.split_once("/A ").expect("indirect URI action");
            action.split_once(" 0 R").expect("action reference").0
        })
        .collect();
    assert_eq!(actions[0], actions[1]);

    let mut areas = rects(&pdf);
    areas.sort_by(|a, b| b[1].total_cmp(&a[1]));
    let [first, second] = areas.as_slice() else {
        panic!("expected one clickable rectangle per line, got {areas:?}");
    };
    assert!(
        first[0] > second[0],
        "the first line starts after the prefix"
    );
    assert!(first[1] >= second[3] - 0.01, "the two lines do not overlap");
    assert!(first[2] < 200.0, "the first area ends at the text edge");

    let control = render(&document(&[page(
        r#"{"t":"text","text":[{"t":"span","href":"https://example.com/inline","text":"second"}]}"#,
    )]))
    .expect("render without the suffix");
    let control = rects(&control);
    assert_eq!(control.len(), 1);
    assert!(
        (second[2] - control[0][2]).abs() < 0.01,
        "the second line ends before the suffix"
    );
}

#[test]
fn a_markdown_paragraph_keeps_code_spaces_and_one_destination_per_link() {
    let pdf = render(&document(&[page(
        r#"{"t":"view","className":"w-[90pt]","children":[{"t":"text","text":[
            "Run ",
            {"t":"span","role":"code","className":"whitespace-pre-wrap bg-slate-100","text":"git  push  --tags"},
            " and follow the ",
            {"t":"span","href":"https://example.com/docs/release-tagging","className":"underline","text":"release tagging guide for maintainers of this project"},
            " before ",
            {"t":"span","className":"whitespace-nowrap","text":"v1.2.1 ships"},
            "."
        ]}]}"#,
    )]))
    .expect("render");
    let lines = common::extract::lines(&pdf);
    assert!(lines.len() > 3, "{lines:?}");
    assert!(
        lines.iter().any(|line| line.contains("git  push")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("v1.2.1 ships")),
        "{lines:?}"
    );

    let pdf_text = text(&pdf);
    let fragments = pdf_text.matches("/Subtype/Link").count();
    assert!(fragments > 1, "the link wraps over {fragments} lines");
    assert_eq!(
        pdf_text
            .matches("/URI(https://example.com/docs/release-tagging)")
            .count(),
        1
    );
    let actions: Vec<_> = pdf_text
        .split("/Subtype/Link")
        .skip(1)
        .map(|annotation| {
            let (_, action) = annotation.split_once("/A ").expect("indirect URI action");
            action.split_once(" 0 R").expect("action reference").0
        })
        .collect();
    assert!(
        actions.iter().all(|action| *action == actions[0]),
        "{actions:?}"
    );
    assert!(
        rects(&pdf).iter().all(|area| area[2] <= 90.01),
        "inside the column"
    );
}

#[test]
fn inline_internal_link_respects_overflow_clipping() {
    let pdf = render(&document(&[page(
        r##"{"t":"view","className":"overflow-hidden w-[40pt]","children":[
            {"t":"text","className":"w-[140pt]","text":[
                {"t":"span","href":"#dest","text":"Clickable content"}
            ]}
        ]},{"t":"text","id":"dest","text":"Destination"}"##,
    )]))
    .expect("render");
    let pdf_text = text(&pdf);
    let (_, destination) = pdf_text.split_once("/Dest ").expect("link destination");
    let (destination_ref, _) = destination
        .split_once(" 0 R")
        .expect("destination reference");
    let (_, named_destination) = pdf_text
        .split_once("/Dests<</Names[(dest)")
        .expect("named destination");
    assert!(
        named_destination
            .trim_start()
            .starts_with(&format!("{destination_ref} 0 R"))
    );
    let areas = rects(&pdf);
    assert_eq!(areas.len(), 1);
    assert!(areas[0][0].abs() < 0.01);
    assert!((areas[0][2] - 40.0).abs() < 0.01, "{areas:?}");
}

#[test]
fn internal_links_jump_to_named_destinations() {
    let pdf = render(&document(&[
        page(
            r##"{"t":"view","href":"#terms","children":[{"t":"text","text":"See the terms"}]},{"t":"view","id":"unused","className":"h-4"}"##,
        ),
        page(r#"{"t":"text","text":"Terms","id":"terms","className":"mt-[30pt]"}"#),
    ]))
    .expect("render");
    let pdf_text = text(&pdf);
    assert!(
        pdf_text.contains("/Dest(terms)"),
        "the link names its target"
    );
    // Every id is a named destination, linked or not.
    assert!(pdf_text.contains("/Dests<</Names[(terms)"));
    assert!(pdf_text.contains("(unused)"));
    // The destination is the top of the text on page 2: 200 - 30 = 170.
    assert!(pdf_text.contains("/XYZ 0 170 0]"));
}

#[test]
fn a_link_split_over_pages_is_clickable_on_each() {
    let lines: Vec<String> = (1..=30).map(|line| format!("Line {line}")).collect();
    let pdf = render(&document(&[page(&format!(
        r#"{{"t":"view","href":"mailto:office@example.com","children":[{{"t":"text","text":"{}"}}]}}"#,
        lines.join("\\n")
    ))]))
    .expect("render");
    assert_eq!(page_count(&pdf), 3);
    assert_eq!(text(&pdf).matches("/Subtype/Link").count(), 3);
}

#[test]
fn links_to_hidden_nodes_are_left_out() {
    let pdf = render(&document(&[page(
        r##"{"t":"view","href":"#gone","children":[{"t":"text","text":"x"}]},{"t":"text","text":"y","id":"gone","className":"hidden"}"##,
    )]))
    .expect("render");
    assert!(!contains(&pdf, "/Subtype/Link"));
}

#[test]
fn ids_and_link_targets_are_validated_with_paths() {
    let cases = [
        (
            r#"{"t":"text","text":"a","id":"x"},{"t":"view","children":[{"t":"text","text":"b","id":"x"}]}"#,
            "pages[0].children[1].children[0].id",
            "already used at pages[0].children[0]",
        ),
        (
            r#"{"t":"text","text":"a","id":""}"#,
            "pages[0].children[0].id",
            "must not be empty",
        ),
        (
            r##"{"t":"view","href":"#missing"}"##,
            "pages[0].children[0].href",
            "#missing does not exist",
        ),
        (
            r#"{"t":"text","text":["See ",{"t":"pageReference","target":"missing"}]}"#,
            "pages[0].children[0].text[1].target",
            "#missing does not exist",
        ),
        (
            r#"{"t":"text","text":[{"t":"pageReference","target":""}]}"#,
            "pages[0].children[0].text[0].target",
            "needs a target id",
        ),
        (
            r#"{"t":"view","href":"javascript:alert(1)"}"#,
            "pages[0].children[0].href",
            "http, https, mailto or tel",
        ),
        (
            r#"{"t":"view","href":"terms.pdf"}"#,
            "pages[0].children[0].href",
            "http, https, mailto or tel",
        ),
        (
            r#"{"t":"view","bookmark":{"level":2}}"#,
            "pages[0].children[0].bookmark.title",
            "needs a title",
        ),
        (
            r#"{"t":"text","text":"Draft","role":"h2","bookmark":{"level":0}}"#,
            "pages[0].children[0].bookmark.level",
            "`bookmark: false` keeps a node out of the outline",
        ),
    ];
    for (children, path, message) in cases {
        let error = render(&document(&[page(children)])).expect_err(children);
        assert_error(&error, ErrorCode::InvalidDocument, path);
        assert!(error.message().contains(message), "{error}");
    }
    // `false` is the only boolean a bookmark takes.
    let error = render(&document(&[page(
        r#"{"t":"text","text":"a","bookmark":true}"#,
    )]))
    .expect_err("bookmark: true");
    assert_eq!(error.code(), ErrorCode::InvalidDocument, "{error}");
    assert!(
        error.message().contains("expected false or a bookmark"),
        "{error}"
    );
    // Scheme names are case-insensitive.
    render(&document(&[page(
        r#"{"t":"view","href":"HTTPS://example.com"}"#,
    )]))
    .expect("upper-case scheme");
}

#[test]
fn an_unplaced_destination_fails_only_for_a_visible_reference() {
    let destination = r#"{"t":"view","id":"gone","className":"hidden"}"#;
    let reference = r#"{"t":"text","text":[{"t":"pageReference","target":"gone"}]}"#;
    let error = render(&document(&[page(&format!("{reference},{destination}"))]))
        .expect_err("the destination has no page");
    assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].children[0].text[0].target",
    );
    assert!(error.message().contains("#gone has no placed destination"));

    render(&document(&[page(&format!(
        r#"{{"t":"view","className":"hidden","children":[{reference}]}},{destination}"#
    ))]))
    .expect("an unplaced reference needs no page number");
}

#[test]
fn headings_and_bookmarks_build_the_outline() {
    let pdf = render(&document(&[
        page(
            r#"{"t":"text","text":"Report","role":"h1"},{"t":"text","text":"Summary\n  of results","role":"h2"},{"t":"text","text":"Draft note","role":"h2","bookmark":false},{"t":"image","asset":0,"bookmark":{"title":"Logo","level":3}}"#,
        ),
        page(
            r#"{"t":"text","text":"Appendix","role":"h1","bookmark":{"title":"Appendix A"}},{"t":"view","bookmark":{"title":"Tables"},"className":"h-4"}"#,
        ),
    ]))
    .expect_err("asset 0 is missing");
    assert_eq!(pdf.code(), ErrorCode::InvalidDocument);

    let png = common::fixture("images/rgb.png");
    let json = document(&[
        page(
            r#"{"t":"text","text":"Report","role":"h1"},{"t":"text","text":"Summary\n  of results","role":"h2"},{"t":"text","text":"Draft note","role":"h2","bookmark":false},{"t":"image","asset":0,"bookmark":{"title":"Logo","level":3}}"#,
        ),
        page(
            r#"{"t":"text","text":"Appendix","role":"h1","bookmark":{"title":"Appendix A"}},{"t":"view","bookmark":{"title":"Tables"},"className":"h-4"}"#,
        ),
    ]);
    let pdf = engine()
        .render(rentnerpdf::RenderInput::new(json.as_bytes()).with_assets(vec![png]))
        .expect("render");
    let pdf_text = text(&pdf);
    assert!(pdf_text.contains("/Type/Outlines"));
    for title in [
        "(Report)",
        "(Summary of results)",
        "(Logo)",
        "(Appendix A)",
        "(Tables)",
    ] {
        assert!(pdf_text.contains(&format!("/Title{title}")), "{title}");
    }
    assert!(
        !pdf_text.contains("(Draft note)"),
        "level 0 removes a heading"
    );
    // Report > Summary > Logo, then Appendix A and Tables at the top level.
    assert_eq!(pdf_text.matches("/Title(").count(), 5);
}

#[test]
fn tables_and_their_cells_take_part_in_navigation() {
    let pdf = render(&document(&[page(
        r##"{"t":"view","href":"#prices","className":"h-4"},{"t":"table","id":"prices","bookmark":{"title":"Prices"},"children":[{"t":"row","children":[{"t":"cell","children":[{"t":"view","href":"https://example.com/a","children":[{"t":"text","text":"A"}]}]},{"t":"cell","children":[{"t":"text","text":"B","id":"cell-b"}]}]}]}"##,
    )]))
    .expect("render");
    let pdf_text = text(&pdf);
    assert!(pdf_text.contains("/Dest(prices)"));
    assert!(pdf_text.contains("/URI(https://example.com/a)"));
    assert!(
        pdf_text.contains("(cell-b)"),
        "ids inside cells are anchors"
    );
    assert!(pdf_text.contains("/Title(Prices)"));

    let error = render(&document(&[page(
        r##"{"t":"table","children":[{"t":"row","children":[{"t":"cell","children":[{"t":"view","href":"#nowhere"}]}]}]}"##,
    )]))
    .expect_err("broken link in a cell");
    assert_eq!(
        error.path(),
        Some("pages[0].children[0].children[0].children[0].children[0].href")
    );
}

#[test]
fn invalid_bookmarks_in_variants_keep_their_region_path() {
    let error = render(
        r#"{"v":1,"pages":[{"first":{"header":{"t":"view","children":[{"t":"text","text":"Heading","bookmark":{"level":0}}]}}}]}"#,
    )
    .expect_err("zero bookmark level");
    assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].first.header.children[0].bookmark.level",
    );
}

#[test]
fn documents_without_headings_or_bookmarks_have_no_outline() {
    let pdf = render(&document(&[page(r#"{"t":"text","text":"Plain"}"#)])).expect("render");
    assert!(!contains(&pdf, "/Outlines"));
}

#[test]
fn creator_and_creation_date_are_opt_in_metadata() {
    let pdf = render(&format!(
        r#"{{"v":1,"meta":{{"title":"Invoice","creator":"Billing 4.2","creationDate":"2026-12-01T09:30:00+01:00"}},"pages":[{}]}}"#,
        page("")
    ))
    .expect("render");
    let pdf_text = text(&pdf);
    assert!(pdf_text.contains("/Creator(Billing 4.2)"));
    assert!(pdf_text.contains("/CreationDate(D:20261201093000+01'00)"));
    assert!(pdf_text.contains("<xmp:CreateDate>2026-12-01T09:30:00+01:00</xmp:CreateDate>"));
    assert!(pdf_text.contains("/Producer(RentnerPDF"));

    // Without a date the PDF has none: the same input gives the same bytes.
    let plain = render(r#"{"v":1,"meta":{"title":"Invoice"},"pages":[{}]}"#).expect("render");
    assert!(contains(&plain, "/Title(Invoice)"));
    assert!(!contains(&plain, "/CreationDate") && !contains(&plain, "CreateDate"));
    assert!(!contains(&plain, "/Metadata"));

    let error = render(&format!(
        r#"{{"v":1,"meta":{{"creationDate":"01.12.2026"}},"pages":[{}]}}"#,
        page("")
    ))
    .expect_err("German date format");
    assert_error(&error, ErrorCode::InvalidDocument, "meta.creationDate");
}

#[test]
fn offsets_under_an_hour_behind_utc_keep_their_instant() {
    // A PDF date carries the offset's sign on its hours, so -00:30 cannot
    // be written as such; the date is written in UTC instead of +00:30.
    let pdf = render(&format!(
        r#"{{"v":1,"meta":{{"title":"Invoice","creationDate":"2026-12-01T09:30:00-00:30"}},"pages":[{}]}}"#,
        page("")
    ))
    .expect("render");
    let pdf_text = text(&pdf);
    assert!(pdf_text.contains("/CreationDate(D:20261201100000Z)"));
    assert!(pdf_text.contains("<xmp:CreateDate>2026-12-01T10:00:00+00:00</xmp:CreateDate>"));
}
