//! Letterheads: a page of an existing PDF drawn behind page content.
mod common;

use common::{engine, fixture, page_contents, page_count};
use rentnerpdf::{ErrorCode, RenderInput};

fn letterhead() -> Vec<u8> {
    fixture("pdf/letterhead.pdf")
}

fn render(json: &str, assets: Vec<Vec<u8>>) -> Result<Vec<u8>, rentnerpdf::Error> {
    engine().render(RenderInput::new(json.as_bytes()).with_assets(assets))
}

/// An A4 page template with the given letterhead (JSON) and text lines.
fn document(letterhead: &str, lines: usize) -> String {
    let text: Vec<String> = (1..=lines).map(|line| format!("Line {line}")).collect();
    format!(
        r#"{{"v":0,"pages":[{{"className":"p-[20mm] bg-amber-50","letterhead":{letterhead},"children":[{{"t":"text","text":"{}"}}]}}]}}"#,
        text.join("\\n")
    )
}

fn forms(pdf: &[u8]) -> usize {
    String::from_utf8_lossy(pdf)
        .matches("/Subtype/Form")
        .count()
}

#[test]
fn the_page_is_drawn_behind_the_content_of_every_page() {
    let pdf = render(&document(r#"{"asset":0}"#, 90), vec![letterhead()]).expect("render");
    assert_eq!(page_count(&pdf), 3);
    // One form XObject, drawn on every page of the template.
    assert!(forms(&pdf) >= 1);
    let contents = page_contents(&pdf);
    assert_eq!(contents.len(), 3);
    for content in &contents {
        let background = content.find("\nf\n").expect("page background");
        let letterhead = content.find("Do\n").expect("letterhead");
        let text = content.find("BT").expect("text");
        assert!(
            background < letterhead && letterhead < text,
            "background, then letterhead, then content: {content}"
        );
    }
}

#[test]
fn the_embedded_page_is_copied_once() {
    let one = render(&document(r#"{"asset":0}"#, 1), vec![letterhead()]).expect("one page");
    let three = render(&document(r#"{"asset":0}"#, 90), vec![letterhead()]).expect("three");
    assert_eq!(forms(&one), forms(&three));
}

#[test]
fn letterhead_errors_point_at_the_letterhead() {
    let error = render(&document(r#"{"asset":0,"page":1}"#, 1), vec![letterhead()])
        .expect_err("one page only");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].letterhead.page"));
    assert!(error.message().contains("has 1 page"), "{error}");

    for bytes in [b"not a pdf".to_vec(), b"%PDF-1.7\n%%EOF".to_vec()] {
        let error = render(&document(r#"{"asset":0}"#, 1), vec![bytes]).expect_err("invalid");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage, "{error}");
        assert_eq!(error.path(), Some("pages[0].letterhead"));
    }

    let error = render(&document(r#"{"asset":1}"#, 1), vec![letterhead()]).expect_err("asset");
    assert_eq!(error.path(), Some("pages[0].letterhead.asset"));

    // A buffer is a letterhead or an image, not both.
    let json =
        r#"{"v":0,"pages":[{"letterhead":{"asset":0},"children":[{"t":"image","asset":0}]}]}"#;
    let error = render(json, vec![letterhead()]).expect_err("two kinds");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].children[0].asset"));
}

#[test]
fn rendering_with_a_letterhead_is_deterministic() {
    let json = document(r#"{"asset":0}"#, 30);
    let first = render(&json, vec![letterhead()]).expect("first");
    // The second render finds the parsed PDF in the engine's cache.
    let engine = engine();
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![letterhead()]);
    assert!(engine.render(input()).expect("cold") == first);
    assert!(engine.render(input()).expect("cached") == first);
}
