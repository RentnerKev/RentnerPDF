//! Page templates, placeholders and wrap diagnostics through the public API.

mod common;

use common::{contains, default_engine, engine, page_count};
use rentnerpdf::{Error, ErrorCode, WrapReason};

fn render_error(input: &str) -> Error {
    engine()
        .render(input.as_bytes())
        .expect_err("invalid input")
}

/// A text node of `count` lines.
fn lines(count: usize) -> String {
    let lines: Vec<String> = (1..=count).map(|line| format!("Line {line}")).collect();
    format!(r#"{{"t":"text","text":"{}"}}"#, lines.join("\\n"))
}

#[test]
fn headers_and_footers_with_placeholders_render_on_every_page() {
    let json = format!(
        r#"{{"v":0,"pages":[{{"size":{{"width":200,"height":120}},
            "header":{{"t":"text","text":["Chapter ",{{"t":"marker","name":"chapter"}}]}},
            "footer":{{"t":"text","text":["Page ",{{"t":"pageNumber"}}," of ",{{"t":"totalPages"}}]}},
            "first":{{"header":null}},
            "children":[{{"t":"text","text":"Intro","markers":[{{"name":"chapter"}}]}},{}]}}]}}"#,
        lines(12)
    );
    let output = default_engine()
        .render_detailed(json.as_bytes())
        .expect("renders");
    // The first page has no header: it holds five lines, the others four.
    assert_eq!(output.page_count, 3);
    assert_eq!(page_count(&output.pdf), 3);
    // No `numbering`: the viewer's page numbers are already right.
    assert!(!contains(&output.pdf, "/PageLabels"));
}

#[test]
fn numbering_writes_page_labels() {
    let json = r#"{"v":0,"pages":[
        {"numbering":{"format":"upper-roman"},"children":[{"t":"text","text":"Preface"}]},
        {"numbering":{"start":5,"format":"lower-alpha"},"children":[{"t":"text","text":"Annex"}]}
    ]}"#;
    let pdf = default_engine().render(json.as_bytes()).expect("renders");
    assert!(contains(&pdf, "/PageLabels"));
    assert!(contains(&pdf, "/S/R"));
    assert!(contains(&pdf, "/S/a"));
    assert!(contains(&pdf, "/St 5"));
}

#[test]
fn render_detailed_reports_wrap_diagnostics() {
    // 120 pt pages hold six 18 pt lines: the keep group moves, the 200 pt
    // box moves and is then forced.
    let json = format!(
        r#"{{"v":0,"pages":[{{"size":{{"width":200,"height":120}},"children":[{},{{"t":"view","className":"break-inside-avoid","children":[{}]}},{{"t":"view","className":"h-[200pt]"}}]}}]}}"#,
        lines(4),
        lines(3)
    );
    let output = default_engine()
        .render_detailed(json.as_bytes())
        .expect("renders");
    let found: Vec<(usize, &str, WrapReason)> = output
        .diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.page_index(),
                diagnostic.path(),
                diagnostic.reason(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (0, "pages[0].children[1]", WrapReason::KeepTogether),
            (1, "pages[0].children[2]", WrapReason::DoesNotFit),
            (2, "pages[0].children[2]", WrapReason::ForcedOversize),
        ]
    );
    let first = &output.diagnostics[0];
    assert_eq!(first.reason().as_str(), "KEEP_TOGETHER");
    assert!(first.message().contains("break-inside-avoid"));
    assert_eq!(
        first.to_string(),
        format!(
            "KEEP_TOGETHER on page 1 at pages[0].children[1]: {}",
            first.message()
        )
    );
}

#[test]
fn invalid_templates_are_rejected_with_their_path() {
    let cases = [
        (
            r#"{"v":0,"pages":[{"numbering":{"start":0}}]}"#,
            "pages[0].numbering.start",
        ),
        (
            r#"{"v":0,"pages":[{"footer":{"t":"text","text":"x","markers":[{"name":"m"}]}}]}"#,
            "pages[0].footer.markers",
        ),
        (
            r#"{"v":0,"pages":[{"last":{"header":{"t":"view","children":[{"t":"view","markers":[{"name":"m","value":"v"}]}]}}}]}"#,
            "pages[0].last.header.children[0].markers",
        ),
        (
            r#"{"v":0,"pages":[{"children":[{"t":"view","markers":[{"name":"m"}]}]}]}"#,
            "pages[0].children[0].markers[0].value",
        ),
        (
            r#"{"v":0,"pages":[{"children":[{"t":"text","text":"x","markers":[{"name":""}]}]}]}"#,
            "pages[0].children[0].markers[0].name",
        ),
        (
            r#"{"v":0,"pages":[{"children":[{"t":"text","text":["a",{"t":"marker","name":""}]}]}]}"#,
            "pages[0].children[0].text[1].name",
        ),
    ];
    for (json, path) in cases {
        let error = render_error(json);
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{json}");
        assert_eq!(error.path(), Some(path), "{error}");
    }
}

#[test]
fn unknown_placeholders_and_fields_are_rejected() {
    let unknown = render_error(
        r#"{"v":0,"pages":[{"children":[{"t":"text","text":["Page ",{"t":"pageCount"}]}]}]}"#,
    );
    assert_eq!(unknown.code(), ErrorCode::InvalidDocument);
    assert!(unknown.message().contains("pageCount"), "{unknown}");

    let field = render_error(
        r#"{"v":0,"pages":[{"children":[{"t":"text","text":[{"t":"pageNumber","style":"roman"}]}]}]}"#,
    );
    assert_eq!(field.code(), ErrorCode::InvalidDocument);
    assert!(field.message().contains("style"), "{field}");

    let variant = render_error(r#"{"v":0,"pages":[{"first":{"background":"red"}}]}"#);
    assert_eq!(variant.code(), ErrorCode::InvalidDocument);
    assert!(variant.message().contains("background"), "{variant}");
}

#[test]
fn header_images_and_letterhead_variants_reference_assets() {
    let error = render_error(r#"{"v":0,"pages":[{"header":{"t":"image","asset":3}}]}"#);
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].header.asset"));

    let letterhead = render_error(r#"{"v":0,"pages":[{"odd":{"letterhead":{"asset":0}}}]}"#);
    assert_eq!(letterhead.code(), ErrorCode::InvalidDocument);
    assert_eq!(letterhead.path(), Some("pages[0].odd.letterhead.asset"));
}

#[test]
fn placeholder_documents_render_the_same_bytes_every_time() {
    let json = format!(
        r#"{{"v":0,"pages":[{{"size":{{"width":200,"height":120}},
            "footer":{{"t":"text","text":["Page ",{{"t":"pageNumber"}}," of ",{{"t":"totalPages"}}]}},
            "children":[{{"t":"text","text":["This document has ",{{"t":"totalPages"}}," pages."]}},{}]}}]}}"#,
        lines(14)
    );
    let engine = default_engine();
    let first = engine.render(json.as_bytes()).expect("renders");
    let second = engine.render(json.as_bytes()).expect("renders");
    assert_eq!(first, second);
}
