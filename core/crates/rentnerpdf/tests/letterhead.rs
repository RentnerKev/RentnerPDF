//! Letterheads: a page of an existing PDF drawn behind page content.
mod common;

use std::io::Write;

use common::{engine, fixture, noto_sans, page_contents, page_count};
use flate2::{Compression, write::ZlibEncoder};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits, RenderInput};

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
        r#"{{"v":1,"pages":[{{"className":"p-[20mm] bg-amber-50","letterhead":{letterhead},"children":[{{"t":"text","text":"{}"}}]}}]}}"#,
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
        r#"{"v":1,"pages":[{"letterhead":{"asset":0},"children":[{"t":"image","asset":0}]}]}"#;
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
    write_pdf_objects(&objects)
}

fn write_pdf_objects(objects: &[impl AsRef<[u8]>]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        write_object(&mut pdf, index + 1, object.as_ref());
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

fn write_object(pdf: &mut Vec<u8>, number: usize, object: &[u8]) -> usize {
    let offset = pdf.len();
    pdf.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
    pdf.extend_from_slice(object);
    pdf.extend_from_slice(b"\nendobj\n");
    offset
}

fn flate_stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(3));
    encoder.write_all(data).expect("write fixture stream");
    let data = encoder.finish().expect("compress fixture stream");
    let mut stream = format!(
        "<< {dictionary} /Filter /FlateDecode /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    stream.extend_from_slice(&data);
    stream.extend_from_slice(b"\nendstream");
    stream
}

fn budget_engine(limits: Limits) -> Engine {
    Engine::new(EngineOptions {
        fonts: vec![noto_sans("NotoSans-Regular.ttf")],
        limits,
        ..EngineOptions::default()
    })
    .expect("engine")
}

fn with_parse_budget(bytes: u64) -> Engine {
    budget_engine(Limits {
        max_letterhead_parse_bytes: bytes,
        ..Limits::default()
    })
}

#[test]
fn letterhead_work_is_per_render_and_cache_hits_use_the_same_budget() {
    let engine = with_parse_budget(13_000);
    let pdf = hand_built_pdf("<<>>", "[3 0 R]");
    let reused = r#"{"v":1,"pages":[{"letterhead":{"asset":0}},{"letterhead":{"asset":0}}]}"#;
    let two = r#"{"v":1,"pages":[{"letterhead":{"asset":0}},{"letterhead":{"asset":1}}]}"#;
    let render_one =
        || engine.render(RenderInput::new(reused.as_bytes()).with_assets(vec![pdf.clone()]));
    render_one().expect("the same embedded page is counted once");
    assert!(engine.stats().image_cache_bytes > 0);
    let error = engine
        .render(RenderInput::new(two.as_bytes()).with_assets(vec![pdf.clone(), pdf.clone()]))
        .expect_err("the cached PDF still counts in each referenced buffer");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[1].letterhead"));
    render_one().expect("the budget starts over on the next render");
}

#[test]
fn decoded_page_content_uses_the_render_budget() {
    let bytes = write_pdf_objects(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R >>".to_vec(),
        flate_stream("", &vec![b' '; 24_000]),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>".to_vec(),
    ]);
    let single = document(r#"{"asset":0}"#, 1);
    let blank = document(r#"{"asset":0,"page":1}"#, 1);
    let draw = |engine: &Engine, doc: &str| {
        engine.render(RenderInput::new(doc.as_bytes()).with_assets(vec![bytes.clone()]))
    };
    let limited = with_parse_budget(20_000);
    draw(&limited, &blank).expect("the selected blank page fits");
    let error = draw(&limited, &single).expect_err("decoded page exceeds the budget");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[0].letterhead"));
    draw(&budget_engine(Limits::unlimited()), &single).expect("trusted input");
}

/// One page stored in a compressed object stream, indexed by a compressed
/// cross-reference stream using a PNG predictor on seven-byte rows.
fn compressed_letterhead() -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let catalog = write_object(&mut pdf, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    let pages = write_object(&mut pdf, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    let mut member = b"3 0 << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Note (".to_vec();
    member.extend(std::iter::repeat_n(b'a', 24_000));
    member.extend_from_slice(b") >>");
    let objects = write_object(
        &mut pdf,
        4,
        &flate_stream("/Type /ObjStm /N 1 /First 4", &member),
    );
    let xref = pdf.len();
    let rows = [
        (0, 0, 65535_u16),
        (1, catalog, 0),
        (1, pages, 0),
        (2, 4, 0),
        (1, objects, 0),
        (1, xref, 0),
    ];
    let mut xref_data = Vec::new();
    for (kind, offset, generation) in rows {
        xref_data.extend_from_slice(&[0, kind]);
        xref_data.extend_from_slice(&u32::try_from(offset).expect("small PDF").to_be_bytes());
        xref_data.extend_from_slice(&generation.to_be_bytes());
    }
    let stream = flate_stream(
        "/Type /XRef /Size 6 /Root 1 0 R /W [1 4 2] /DecodeParms << /Predictor 12 /Columns 7 >>",
        &xref_data,
    );
    write_object(&mut pdf, 5, &stream);
    pdf.extend_from_slice(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    pdf
}

#[test]
fn compressed_cross_references_and_object_streams_are_checked_before_loading() {
    let json = document(r#"{"asset":0}"#, 1);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![compressed_letterhead()]);
    let error = with_parse_budget(20_000)
        .render(input())
        .expect_err("decoded object stream");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[0].letterhead"));
    let pdf = with_parse_budget(1 << 20)
        .render(input())
        .expect("compressed letterhead");
    assert_eq!(forms(&pdf), 1);
}

#[test]
fn page_tree_work_and_fixed_object_depth_are_checked() {
    let root = "<< /Type /Catalog /Pages 2 0 R >>".to_owned();
    let kids = "<< /Type /Page /MediaBox [0 0 200 200] >> ".repeat(48);
    let many = write_pdf_objects(&[root, format!("<< /Type /Pages /Kids [{kids}] /Count 48 >>")]);
    let json = document(r#"{"asset":0,"page":47}"#, 1);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![many.clone()]);
    let error = with_parse_budget(30_000)
        .render(input())
        .expect_err("page tree work");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[0].letterhead"));
    with_parse_budget(1 << 20)
        .render(input())
        .expect("last page");

    let json = document(r#"{"asset":0}"#, 1);
    let nested = format!("{}0{}", "[".repeat(130), "]".repeat(130));
    let pdf = hand_built_pdf(&format!("<< /Properties << /P0 {nested} >> >>"), "[3 0 R]");
    let error = budget_engine(Limits::unlimited())
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![pdf]))
        .expect_err("the fixed recursion cap remains");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[0].letterhead"));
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
