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

/// A one-page PDF with a correct cross-reference table: `resources` is the
/// page's `/Resources` value, `kids` the page tree node's `/Kids` (object
/// 2 is the node, 3 the page).
fn hand_built_pdf(resources: &str, kids: &str) -> Vec<u8> {
    let content = "0 0 1 rg 10 10 50 50 re f";
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        format!("<</Type/Pages/Kids{kids}/Count 1>>"),
        format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Resources {resources}/Contents 4 0 R>>"
        ),
        format!(
            "<</Length {}>>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// Malformed letterheads render, or fail with a stable error code; never
/// with a panic (`INTERNAL`) or a crash of the process.
fn assert_handled(name: &str, pdf: Vec<u8>) {
    match render(&document(r#"{"asset":0}"#, 1), vec![pdf]) {
        Ok(output) => assert_eq!(page_count(&output), 1, "{name}"),
        Err(error) => {
            assert_ne!(error.code(), ErrorCode::Internal, "{name}: {error}");
            assert_eq!(error.path(), Some("pages[0].letterhead"), "{name}: {error}");
        }
    }
}

#[test]
fn a_hand_built_letterhead_is_embedded() {
    // The base of the malformed cases below is a valid letterhead.
    let pdf = render(
        &document(r#"{"asset":0}"#, 1),
        vec![hand_built_pdf("<<>>", "[3 0 R]")],
    )
    .expect("render");
    assert_eq!(forms(&pdf), 1);
}

#[test]
fn malformed_letterheads_found_by_fuzzing_do_not_panic() {
    // Found by the `letterhead` fuzz target: hayro-syntax 0.7 (krilla's
    // pinned hayro revision) accepted dictionary entries and array items
    // while skipping that it could not read later, and unwrapped them
    // while hayro-write copied the page.
    for name in ["fuzz-dictionary-entry", "fuzz-array-item"] {
        assert_handled(name, fixture(&format!("pdf/malformed/{name}.pdf")));
    }
    // The same defects, minimal: a lone sign is skipped as a number but
    // cannot be read as one.
    assert_handled(
        "sign in a dictionary",
        hand_built_pdf("<</ExtGState<</G0<</CA + >>>>>>", "[3 0 R]"),
    );
    assert_handled(
        "sign in an array",
        hand_built_pdf("<</ColorSpace<</C0[/Indexed + ]>>>>", "[3 0 R]"),
    );
}

#[test]
fn deeply_nested_letterheads_do_not_overflow_the_stack() {
    // hayro-syntax 0.7 skipped nested arrays and dictionaries recursively
    // without a depth limit: the stack overflowed, which aborts the process.
    // 0.9 stops at 512 levels; the page then cannot be read.
    let depth = 100_000;
    let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    assert_handled(
        "nested arrays",
        hand_built_pdf(&format!("<</Properties<</P0 {nested}>>>>"), "[3 0 R]"),
    );
    // Fewer levels: without a readable page, hayro-syntax rebuilds the
    // cross-reference table and probes every dictionary up to that limit.
    let depth = 5_000;
    let nested = format!("{}{}", "<</A ".repeat(depth), ">>".repeat(depth));
    assert_handled(
        "nested dictionaries",
        hand_built_pdf(&format!("<</Properties<</P0 {nested}>>>>"), "[3 0 R]"),
    );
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
