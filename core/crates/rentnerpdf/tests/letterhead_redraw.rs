//! Letterheads in documents with a standard. krilla does not embed pages of
//! other PDFs in PDF/A or PDF/UA, so the engine draws the page again with
//! krilla's drawing API (`src/pdf/letterhead.rs`). Both outputs are
//! rasterized with hayro and compared: the redrawn page must look like the
//! embedded one. veraPDF validates the redrawn pages in CI
//! (`scripts/validate-pdf.ts`).
mod common;

use common::{contains, engine, fixture, page_count, streams};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{
    Level, Pixmap, RasterizerSettings, RenderContext, RenderSettings as RasterSettings, Resources,
    TargetInit,
};
use hayro::{RenderCache, RenderSettings, render_into};
use rentnerpdf::{ErrorCode, RenderInput};

const META: &str =
    r#""meta":{"title":"Letter","lang":"en","creationDate":"2026-12-01T09:30:00+01:00"}"#;

fn render(json: &str, assets: Vec<Vec<u8>>) -> Result<Vec<u8>, rentnerpdf::Error> {
    engine().render(RenderInput::new(json.as_bytes()).with_assets(assets))
}

/// A document of `pages` A4 pages with the letterhead in buffer 0 and the
/// given standards (JSON array items).
fn document(standards: &str, pages: usize) -> String {
    let page = r#"{"letterhead":{"asset":0},"children":[{"t":"text","text":"Dear customer"}]}"#;
    let pages = vec![page; pages].join(",");
    format!(r#"{{"v":1,{META},"standards":[{standards}],"pages":[{pages}]}}"#)
}

/// The content streams of the pages; in tagged documents they start with
/// marked content instead of krilla's y-flip.
fn page_contents(pdf: &[u8]) -> Vec<String> {
    streams(pdf)
        .into_iter()
        .filter(|stream| stream.contains("q 1 0 0 -1 0 "))
        .collect()
}

fn forms(pdf: &[u8]) -> usize {
    String::from_utf8_lossy(pdf)
        .matches("/Subtype/Form")
        .count()
}

/// Page 0 of `pdf` at 1 px per point on white, as RGB.
fn rasterize(pdf: Vec<u8>) -> (u16, u16, Vec<u8>) {
    let pdf = Pdf::new(pdf).expect("hayro parses the PDF");
    let page = pdf.pages().first().expect("one page");
    let (width, height) = page.render_dimensions();
    let (width, height) = (width.round() as u16, height.round() as u16);
    let mut context = RenderContext::new_with(
        width,
        height,
        RasterSettings {
            level: Level::fallback(),
            num_threads: 0,
        },
    );
    render_into(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &mut context,
        page.initial_transform(true).to_kurbo(),
    );
    context.flush();
    let mut pixmap = Pixmap::new(width, height);
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..RasterizerSettings::default()
        },
    );
    let (pixels, _) = pixmap.data_as_u8_slice().as_chunks::<4>();
    let rgb = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    (width, height, rgb)
}

/// The share of pixels of `standard`'s output whose color differs from
/// the output without a standard by more than `tolerance` in a channel.
fn difference(letterhead: Vec<u8>, standard: &str, tolerance: u8) -> f64 {
    let embedded = render(&document("", 1), vec![letterhead.clone()]).expect("embedded");
    let redrawn = render(&document(standard, 1), vec![letterhead]).expect(standard);
    let (width, height, expected) = rasterize(embedded);
    let (redrawn_width, redrawn_height, actual) = rasterize(redrawn);
    assert_eq!((width, height), (redrawn_width, redrawn_height));
    let (expected, _) = expected.as_chunks::<3>();
    let (actual, _) = actual.as_chunks::<3>();
    let different = expected
        .iter()
        .zip(actual)
        .filter(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .any(|(a, b)| a.abs_diff(*b) > tolerance)
        })
        .count();
    different as f64 / expected.len() as f64
}

fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut object = format!("<<{dictionary}/Length {}>>\nstream\n", data.len()).into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream");
    object
}

/// A PDF of the given objects (object 1 first) with a correct
/// cross-reference table.
fn pdf_of(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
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

/// An A4 letterhead with one page of `content` and `resources`.
fn letterhead_of(resources: &str, content: &str) -> Vec<u8> {
    pdf_of(&[
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<<{resources}>>/Contents 4 0 R>>"
        )
        .into_bytes(),
        stream("", content.as_bytes()),
    ])
}

/// Stationery with what other programs write and RentnerPDF does not:
/// shadings, patterns, soft masks, blend modes, images, a stencil mask and a
/// Type 3 font (`bun scripts/generate-letterhead-features.ts`).
fn feature_letterhead() -> Vec<u8> {
    fixture("pdf/letterhead-features.pdf")
}

#[test]
fn pdf_a_and_pdf_ua_draw_the_letterhead_again() {
    for standard in [r#""pdf-a-3b""#, r#""pdf-ua-1""#, r#""pdf-a-3u","pdf-ua-1""#] {
        let pdf = render(&document(standard, 3), vec![fixture("pdf/letterhead.pdf")])
            .unwrap_or_else(|error| panic!("{standard}: {error}"));
        assert_eq!(page_count(&pdf), 3, "{standard}");
        let contents = page_contents(&pdf);
        assert_eq!(contents.len(), 3, "{standard}");
        for content in contents {
            assert!(content.contains("Do\n"), "{standard}: letterhead drawn");
        }
    }
}

#[test]
fn the_redrawn_letterhead_is_an_artifact_in_tagged_documents() {
    let pdf = render(
        &document(r#""pdf-ua-1""#, 1),
        vec![fixture("pdf/letterhead.pdf")],
    )
    .expect("render");
    let content = page_contents(&pdf).remove(0);
    let artifact = content.find("/Artifact").expect("artifact");
    let letterhead = content.find("Do\n").expect("letterhead");
    assert!(artifact < letterhead, "{content}");
}

#[test]
fn the_redrawn_page_looks_like_the_embedded_page() {
    for (name, letterhead) in [
        ("letterhead.pdf", fixture("pdf/letterhead.pdf")),
        ("features", feature_letterhead()),
    ] {
        // Text is drawn as outlines without hinting and the edges of
        // textures differ slightly: about 0.1–0.3 % of the pixels.
        let share = difference(letterhead, r#""pdf-a-3b""#, 24);
        assert!(
            share < 0.005,
            "{name}: {:.3} % of the pixels differ",
            share * 100.0
        );
    }
}

#[test]
fn the_redrawn_page_is_written_once() {
    let letterhead = fixture("pdf/letterhead.pdf");
    let one = render(&document(r#""pdf-a-3b""#, 1), vec![letterhead.clone()]).expect("one");
    let three = render(&document(r#""pdf-a-3b""#, 3), vec![letterhead]).expect("three");
    assert!(forms(&one) >= 1);
    assert_eq!(forms(&one), forms(&three));
}

#[test]
fn redrawing_is_deterministic() {
    let json = document(r#""pdf-a-3b""#, 2);
    let first = render(&json, vec![feature_letterhead()]).expect("first");
    let engine = engine();
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![feature_letterhead()]);
    assert!(engine.render(input()).expect("cold") == first);
    assert!(engine.render(input()).expect("cached") == first);
}

#[test]
fn recording_paths_and_outlines_preserves_the_uncached_bytes_across_standards() {
    let cached = engine();
    let uncached = rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
        fonts: vec![common::noto_sans("NotoSans-Regular.ttf")],
        cache: rentnerpdf::CacheOptions {
            max_image_bytes: 0,
            ..Default::default()
        },
        ..Default::default()
    })
    .expect("valid font");
    let paths = letterhead_of(
        "",
        "q 30 35 200 170 re W n 0.3 0.6 0.9 rg 20 25 100 120 re f 1 0 0 RG 2 w [3 4] 1 d 40 40 m 160 160 l S Q",
    );
    for letterhead in [paths, fixture("pdf/letterhead.pdf"), feature_letterhead()] {
        for standard in [r#""pdf-a-3b""#, r#""pdf-ua-1""#] {
            let json = document(standard, 2);
            let input = || RenderInput::new(json.as_bytes()).with_assets(vec![letterhead.clone()]);
            let expected = uncached.render(input()).expect("uncached redraw");
            for _ in 0..2 {
                assert!(cached.render(input()).expect("cached redraw") == expected);
            }
        }
    }
}

/// Two equivalent sources: a one-color stencil and the corresponding RGB
/// image with an image soft mask. Both are painted over a blue rectangle.
fn solid_stencil(width: usize, height: usize, opaque: bool, rgb_reference: bool) -> Vec<u8> {
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</XObject<</Ink 5 0 R>>>>/Contents 4 0 R>>".to_vec(),
        stream("", b"0.1 0.3 0.7 rg 30 380 240 110 re f q 200 0 0 80 40 400 cm 1 0 0.6 rg /Ink Do Q"),
    ];
    if rgb_reference {
        objects.push(stream(
            &format!("/Type/XObject/Subtype/Image/Width {width}/Height {height}/ColorSpace/DeviceRGB/BitsPerComponent 8/SMask 6 0 R"),
            &[255, 0, 153].repeat(width * height),
        ));
        let mut row = vec![255; width];
        if !opaque {
            row[width / 2..].fill(0);
        }
        objects.push(stream(
            &format!("/Type/XObject/Subtype/Image/Width {width}/Height {height}/ColorSpace/DeviceGray/BitsPerComponent 8"),
            &row.repeat(height),
        ));
    } else {
        let mut row = vec![0; width / 8];
        if !opaque {
            row[width / 16..].fill(u8::MAX);
        }
        objects.push(stream(
            &format!("/Type/XObject/Subtype/Image/Width {width}/Height {height}/ImageMask true/BitsPerComponent 1"),
            &row.repeat(height),
        ));
    }
    pdf_of(&objects)
}

#[test]
fn solid_stencils_match_an_rgb_image_with_the_same_coverage() {
    for (width, height, opaque) in [
        (16, 1, false),
        (16, 1, true),
        (1024, 512, false),
        (1024, 512, true),
    ] {
        let doc = document(r#""pdf-a-3b""#, 1);
        let compact =
            render(&doc, vec![solid_stencil(width, height, opaque, false)]).expect("stencil");
        let reference =
            render(&doc, vec![solid_stencil(width, height, opaque, true)]).expect("RGB");
        assert!(!contains(&compact, "/Luminosity"));
        assert_eq!(contains(&compact, "/SMask"), !opaque);
        if opaque && width == 1024 {
            assert!(compact.len() < reference.len());
        }
        let (_, _, actual) = rasterize(compact);
        let (_, _, expected) = rasterize(reference);
        assert!(
            actual == expected,
            "stencil differs from RGB with opaque={opaque}"
        );
        let pdf_a1 = document(r#""pdf-a-1b""#, 1);
        let result = render(&pdf_a1, vec![solid_stencil(width, height, opaque, false)]);
        if opaque {
            result.expect("opaque ink is permitted in PDF/A-1");
        } else {
            assert_eq!(
                result.expect_err("the mask is transparent").code(),
                ErrorCode::StandardViolation
            );
        }
    }
}

#[test]
fn letterhead_fonts_must_be_embedded() {
    let letterhead = letterhead_of(
        "/Font<</F0<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>",
        "BT /F0 24 Tf 40 760 Td (Example Ltd) Tj ET",
    );
    // Embedded as is, the viewer substitutes the font.
    render(&document("", 1), vec![letterhead.clone()]).expect("without a standard");
    for standard in ["pdf-a-3b", "pdf-ua-1"] {
        let error = render(
            &document(&format!(r#""{standard}""#), 1),
            vec![letterhead.clone()],
        )
        .expect_err(standard);
        assert_eq!(error.code(), ErrorCode::StandardViolation, "{error}");
        assert_eq!(error.path(), Some("pages[0].letterhead"), "{error}");
        assert!(error.message().contains(standard), "{error}");
        assert!(error.message().contains("embed"), "{error}");
    }
}

#[test]
fn documents_without_a_standard_still_embed_the_page() {
    let pdf = render(&document("", 1), vec![feature_letterhead()]).expect("render");
    // hayro-write copies the page's resources, the shading function among
    // them, which the redraw evaluates instead.
    assert!(contains(&pdf, "/FunctionType 4"));
    let redrawn = render(&document(r#""pdf-a-3b""#, 1), vec![feature_letterhead()]).expect("a");
    assert!(!contains(&redrawn, "/FunctionType 4"));
}
