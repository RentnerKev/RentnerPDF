//! Letterheads: a page of an existing PDF drawn behind page content.
mod common;

use common::pdf::{flate_stream, pdf_of, write_object};
use common::{
    assert_error, count, engine, engine_options, fixture, page_contents, page_count, render,
};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits, RenderInput};

fn letterhead() -> Vec<u8> {
    fixture("pdf/letterhead.pdf")
}

/// An A4 page template with the given letterhead (JSON) and text lines.
fn document(letterhead: &str, lines: usize) -> String {
    let text: Vec<String> = (1..=lines).map(|line| format!("Line {line}")).collect();
    format!(
        r#"{{"v":1,"pages":[{{"className":"p-[20mm] bg-amber-50","letterhead":{letterhead},"children":[{{"t":"text","text":"{}"}}]}}]}}"#,
        text.join("\\n")
    )
}

#[test]
fn the_page_is_drawn_behind_the_content_of_every_page() {
    let pdf = render(&document(r#"{"asset":0}"#, 90), vec![letterhead()]).expect("render");
    assert_eq!(page_count(&pdf), 3);
    // One form XObject, drawn on every page of the template.
    assert!(count(&pdf, "/Subtype/Form") >= 1);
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
    assert_eq!(count(&one, "/Subtype/Form"), count(&three, "/Subtype/Form"));
}

#[test]
fn letterhead_errors_point_at_the_letterhead() {
    let error = render(&document(r#"{"asset":0,"page":1}"#, 1), vec![letterhead()])
        .expect_err("one page only");
    assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].letterhead.page",
    );
    assert!(error.message().contains("has 1 page"), "{error}");

    for bytes in [b"not a pdf".to_vec(), b"%PDF-1.7\n%%EOF".to_vec()] {
        let error = render(&document(r#"{"asset":0}"#, 1), vec![bytes]).expect_err("invalid");
        assert_error(&error, ErrorCode::UnsupportedImage, "pages[0].letterhead");
    }

    let error = render(&document(r#"{"asset":1}"#, 1), vec![letterhead()]).expect_err("asset");
    assert_eq!(error.path(), Some("pages[0].letterhead.asset"));

    // A buffer is a letterhead or an image, not both.
    let json =
        r#"{"v":1,"pages":[{"letterhead":{"asset":0},"children":[{"t":"image","asset":0}]}]}"#;
    let error = render(json, vec![letterhead()]).expect_err("two kinds");
    assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].children[0].asset",
    );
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
    pdf_of(&objects)
}

fn pages_with_shared_resources() -> Vec<u8> {
    use common::pdf::stream;

    let inherited = "<</XObject<</Mark 7 0 R/Alias 7 0 R/Absent 99 0 R>>>>";
    let tree = format!(
        "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2/MediaBox[0 0 200 200]/Resources{inherited}>>"
    );
    let mark = rentnerpdf::deflate::encode_zlib(b"1 0 0 rg 0 0 10 10 re f");
    pdf_of(&[
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        tree.into_bytes(),
        b"<</Type/Page/Parent 2 0 R/CropBox[10 20 110 70]/Rotate 90/Group 8 0 R/Contents 5 0 R>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/CropBox[30 20 170 100]/Rotate 270/Group 8 0 R/Contents[5 0 R 6 0 R]>>".to_vec(),
        stream("", b"q 1 0 0 1 40 30 cm /Mark Do Q"),
        stream("", b"q 1 0 0 1 55 35 cm /Alias Do Q"),
        stream(
            "/Type/XObject/Subtype/Form/BBox[0 0 10 10]/Resources<<>>/Filter[/Crypt/FlateDecode]/DecodeParms[<</Name/Identity>> null]",
            &mark,
        ),
        b"<</S/Transparency/CS/DeviceRGB/I true/K false>>".to_vec(),
    ])
}

#[test]
fn imported_pages_keep_the_order_and_share_reachable_objects() {
    use std::sync::Arc;

    use rentnerpdf::geometry::Size;
    use rentnerpdf::interpreter::syntax::object::{Dict, MaybeRef, Object, Rect, Stream};
    use rentnerpdf::pdf::{Document, PageSettings};
    use rentnerpdf::pdf::{PdfDocument, syntax::Pdf};

    let source = PdfDocument::new(Arc::new(
        Pdf::new(pages_with_shared_resources()).expect("source pages"),
    ));
    let mut document = Document::new();
    // The sizes of page 1 and page 0 after their crop box and rotation.
    for (index, size) in [(1, (80.0, 140.0)), (0, (50.0, 100.0)), (1, (80.0, 140.0))] {
        let mut page =
            document.start_page_with(PageSettings::from_wh(size.0, size.1).expect("page size"));
        let mut surface = page.surface();
        surface.draw_pdf_page(&source, Size::new(size.0, size.1), index);
        surface.finish();
        page.finish();
    }
    let imported =
        rentnerpdf::interpreter::syntax::Pdf::new(document.finish().expect("import pages"))
            .expect("imported PDF");
    let pages = imported.pages();
    assert_eq!(pages.len(), 3);
    let forms: Vec<_> = pages
        .iter()
        .map(|page| {
            let objects = &page.resources().x_objects;
            let name = objects.keys().next().expect("a form on the page");
            (
                objects.get_ref(&name).expect("form reference"),
                objects.get::<Stream<'_>>(&name).expect("form"),
            )
        })
        .collect();

    // The page is a form, drawn in its page order; the same page is one form.
    let [(first_ref, first), (middle_ref, middle), (last_ref, last)] = &forms[..] else {
        panic!("three pages");
    };
    assert_eq!(first_ref, last_ref);
    assert_ne!(first_ref, middle_ref);
    let bbox = |form: &Stream<'_>| {
        let crop = form.dict().get::<Rect>(b"BBox").expect("bounding box");
        [crop.x0, crop.y0, crop.x1, crop.y1]
    };
    assert_eq!(bbox(first), bbox(last));
    assert_ne!(bbox(first), bbox(middle));

    // Both pages inherit one resource dictionary and one transparency group.
    let group = first.dict().get_ref(b"Group").expect("transparency group");
    assert_eq!(middle.dict().get_ref(b"Group"), Some(group));
    fn mark<'a>(form: &Stream<'a>) -> Dict<'a> {
        form.dict()
            .get::<Dict<'_>>(b"Resources")
            .and_then(|resources| resources.get::<Dict<'_>>(b"XObject"))
            .expect("form resources")
    }
    let mark_ref = mark(first).get_ref(b"Mark").expect("form");
    for form in [first, middle, last] {
        let objects = mark(form);
        assert_eq!(objects.get_ref(b"Mark"), Some(mark_ref));
        assert_eq!(objects.get_ref(b"Alias"), Some(mark_ref));
        assert!(matches!(
            objects.get_raw::<Object<'_>>(b"Absent"),
            Some(MaybeRef::NotRef(Object::Null(_)))
        ));
    }
    let stream = imported
        .xref()
        .get::<Stream<'_>>(mark_ref.into())
        .expect("imported form");
    assert_eq!(
        stream.filters().as_slice(),
        [rentnerpdf::interpreter::syntax::Filter::FlateDecode]
    );
    assert_eq!(
        stream.decoded().expect("form content").as_ref(),
        b"1 0 0 rg 0 0 10 10 re f"
    );
}

#[test]
fn the_letterhead_form_keeps_the_selected_pages_crop_and_resources() {
    use rentnerpdf::interpreter::syntax::Pdf;
    use rentnerpdf::interpreter::syntax::object::{Dict, Rect, Stream};

    let bytes = render(
        &document(r#"{"asset":0,"page":1}"#, 1),
        vec![pages_with_shared_resources()],
    )
    .expect("render with second page as letterhead");
    let pdf = Pdf::new(bytes).expect("rendered PDF");
    let page = pdf.page(0).expect("first page");
    let objects = &page.resources().x_objects;
    let (form, resources) = objects
        .keys()
        .filter_map(|name| objects.get::<Stream<'_>>(&name))
        .find_map(|form| {
            let resources = form.dict().get::<Dict<'_>>(b"Resources")?;
            let objects = resources.get::<Dict<'_>>(b"XObject")?;
            objects.get_ref(b"Mark")?;
            Some((form, objects))
        })
        .expect("letterhead form with the inherited resources");
    let crop = form.dict().get::<Rect>(b"BBox").expect("crop box");
    assert_eq!(
        [crop.x0, crop.y0, crop.x1, crop.y1],
        [30.0, 20.0, 170.0, 100.0]
    );
    assert_eq!(resources.get_ref(b"Mark"), resources.get_ref(b"Alias"));
    assert!(form.dict().get_ref(b"Group").is_some());
    let data = form.decoded().expect("letterhead content");
    assert!(
        data.windows(b"/Alias Do".len())
            .any(|bytes| bytes == b"/Alias Do")
    );
}

#[test]
fn encrypted_letterheads_are_refused_by_the_engine_and_pdf_reader() {
    let mut encrypted = hand_built_pdf("<<>>", "[3 0 R]");
    let trailer_end = b">>\nstartxref";
    let at = encrypted
        .windows(trailer_end.len())
        .rposition(|window| window == trailer_end)
        .expect("trailer dictionary");
    encrypted.splice(at..at, b"/Encrypt<</Filter/Standard>>".iter().copied());

    assert!(matches!(
        rentnerpdf::interpreter::syntax::Pdf::new(encrypted.clone()),
        Err(rentnerpdf::interpreter::syntax::LoadPdfError::Encrypted)
    ));
    let error =
        render(&document(r#"{"asset":0}"#, 1), vec![encrypted]).expect_err("encrypted letterhead");
    assert_error(&error, ErrorCode::UnsupportedImage, "pages[0].letterhead");
    assert!(error.message().contains("encrypted"), "{error}");
}

fn budget_engine(limits: Limits) -> Engine {
    Engine::new(EngineOptions {
        limits,
        ..engine_options()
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
    assert_error(&error, ErrorCode::LimitExceeded, "pages[1].letterhead");
    render_one().expect("the budget starts over on the next render");
}

#[test]
fn decoded_page_content_uses_the_render_budget() {
    let bytes = pdf_of(&[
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
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].letterhead");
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
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].letterhead");
    let pdf = with_parse_budget(1 << 20)
        .render(input())
        .expect("compressed letterhead");
    assert_eq!(count(&pdf, "/Subtype/Form"), 1);
}

#[test]
fn page_tree_work_and_fixed_object_depth_are_checked() {
    let root = "<< /Type /Catalog /Pages 2 0 R >>".to_owned();
    let kids = "<< /Type /Page /MediaBox [0 0 200 200] >> ".repeat(48);
    let many = pdf_of(&[root, format!("<< /Type /Pages /Kids [{kids}] /Count 48 >>")]);
    let json = document(r#"{"asset":0,"page":47}"#, 1);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![many.clone()]);
    let error = with_parse_budget(30_000)
        .render(input())
        .expect_err("page tree work");
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].letterhead");
    with_parse_budget(1 << 20)
        .render(input())
        .expect("last page");

    let json = document(r#"{"asset":0}"#, 1);
    let nested = format!("{}0{}", "[".repeat(130), "]".repeat(130));
    let pdf = hand_built_pdf(&format!("<< /Properties << /P0 {nested} >> >>"), "[3 0 R]");
    let error = budget_engine(Limits::unlimited())
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![pdf]))
        .expect_err("the fixed recursion cap remains");
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].letterhead");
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
    assert_eq!(count(&pdf, "/Subtype/Form"), 1);
}

#[test]
fn malformed_letterheads_found_by_fuzzing_do_not_panic() {
    // Found by the `letterhead` fuzz target: hayro-syntax 0.7 accepted dictionary entries and array items
    // while skipping that it could not read later, and unwrapped them
    // while copying the page.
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
