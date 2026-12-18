//! Letterheads in documents with a standard. The PDF writer does not embed pages of
//! other PDFs in PDF/A or PDF/UA, so the engine draws the page again with
//! its drawing API (`src/output/letterhead.rs`). Both outputs are
//! rasterized with hayro and compared: the redrawn page must look like the
//! embedded one. veraPDF validates the redrawn pages in CI
//! (`scripts/validate-pdf.ts`).
mod common;

use common::pdf::{pdf_of, stream};
use common::raster::{Raster, rasterize_page};
use common::{
    assert_error, contains, count, engine, engine_options, fixture, page_count, render,
    tagged_page_contents,
};
use hayro::RenderCache;
use hayro::hayro_syntax::Pdf;
use rentnerpdf::interpreter::syntax as typed;
use rentnerpdf::interpreter::syntax::object::Stream;
use rentnerpdf::interpreter::syntax::object::stream::{
    DecodeFailure, ImageData, ImageDecodeParams,
};
use rentnerpdf::{ErrorCode, RenderInput};

const META: &str =
    r#""meta":{"title":"Letter","lang":"en","creationDate":"2026-12-01T09:30:00+01:00"}"#;

/// A document of `pages` A4 pages with the letterhead in buffer 0 and the
/// given standards (JSON array items).
fn document(standards: &str, pages: usize) -> String {
    let page = r#"{"letterhead":{"asset":0},"children":[{"t":"text","text":"Dear customer"}]}"#;
    let pages = vec![page; pages].join(",");
    format!(r#"{{"v":1,{META},"standards":[{standards}],"pages":[{pages}]}}"#)
}

/// Page 0 of `pdf` at 1 px per point on white, as RGB.
fn rasterize(pdf: Vec<u8>) -> Raster {
    let pdf = Pdf::new(pdf).expect("hayro parses the PDF");
    let page = pdf.pages().first().expect("one page");
    rasterize_page(page, &RenderCache::new(), 1.0)
}

/// The share of pixels of `standard`'s output whose color differs from
/// the output without a standard by more than `tolerance` in a channel.
fn difference(letterhead: Vec<u8>, standard: &str, tolerance: u8) -> f64 {
    let embedded = render(&document("", 1), vec![letterhead.clone()]).expect("embedded");
    let redrawn = render(&document(standard, 1), vec![letterhead]).expect(standard);
    let expected = rasterize(embedded);
    let actual = rasterize(redrawn);
    assert_eq!(
        (expected.width, expected.height),
        (actual.width, actual.height)
    );
    let (expected, _) = expected.rgb.as_chunks::<3>();
    let (actual, _) = actual.rgb.as_chunks::<3>();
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

fn jpeg_letterhead(
    jpeg: &[u8],
    (width, height): (u32, u32),
    color_space: &str,
    entries: &str,
) -> Vec<u8> {
    pdf_of(&[
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</XObject<</Jpeg 5 0 R>>>>/Contents 4 0 R>>".to_vec(),
        stream("", b"q 114 0 0 102 36 500 cm /Jpeg Do Q"),
        stream(
            &format!("/Type/XObject/Subtype/Image/Width {width}/Height {height}/ColorSpace/{color_space}/BitsPerComponent 8/Filter/DCTDecode {entries}"),
            jpeg,
        ),
    ])
}

fn decoded_jpeg(
    pdf: Vec<u8>,
    (width, height): (u32, u32),
    channels: u8,
) -> Result<(Vec<u8>, ImageData), DecodeFailure> {
    let pdf = typed::Pdf::new(pdf).expect("JPEG letterhead parses");
    let stream = pdf.pages()[0]
        .resources()
        .x_objects
        .get::<Stream<'_>>(b"Jpeg")
        .expect("JPEG stream");
    let decoded = stream.decoded_image(&ImageDecodeParams {
        width,
        height,
        num_components: Some(channels),
        ..Default::default()
    })?;
    Ok((
        decoded.data.into_owned(),
        decoded.image_data.expect("image metadata"),
    ))
}

#[test]
fn jpeg_letterhead_filter_matches_reference_samples() {
    // Samples read with libjpeg-turbo 3.1.4.1 at the first, center and last
    // pixels. RGB progressive also carries restart markers in its scans.
    for (name, size, channels, space, transform, reference) in [
        (
            "rgb-progressive",
            (19, 17),
            3,
            "DeviceRGB",
            "",
            [[126, 131, 212, 0], [226, 222, 177, 0], [135, 71, 72, 0]],
        ),
        (
            "raw-ycbcr",
            (19, 17),
            3,
            "DeviceRGB",
            "/DecodeParms<</ColorTransform 0>>",
            [[139, 169, 119, 0], [218, 105, 134, 0], [90, 118, 160, 0]],
        ),
        (
            "adobe-rgb",
            (13, 9),
            3,
            "DeviceRGB",
            "/DecodeParms<</ColorTransform 1>>",
            [[128, 125, 227, 0], [213, 218, 212, 0], [217, 208, 177, 0]],
        ),
        (
            "cmyk",
            (9, 17),
            4,
            "DeviceCMYK",
            "",
            [[127, 130, 28, 251], [66, 32, 77, 235], [31, 80, 177, 215]],
        ),
        (
            "ycck",
            (13, 9),
            4,
            "DeviceCMYK",
            "/DecodeParms<</ColorTransform 0>>",
            [
                [255, 203, 196, 25],
                [255, 179, 215, 49],
                [255, 156, 234, 60],
            ],
        ),
        (
            "gray",
            (9, 17),
            1,
            "DeviceGray",
            "",
            [[128, 0, 0, 0], [189, 0, 0, 0], [224, 0, 0, 0]],
        ),
    ] {
        let jpeg = fixture(&format!("images/jpeg-dct-{name}.jpg"));
        let (pixels, metadata) = decoded_jpeg(
            jpeg_letterhead(&jpeg, size, space, transform),
            size,
            channels,
        )
        .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!((metadata.width, metadata.height), size);
        assert_eq!(metadata.bits_per_component, 8);
        assert!(metadata.color_space.is_some() && metadata.alpha.is_none());
        let (width, height) = (size.0 as usize, size.1 as usize);
        let channels = usize::from(channels);
        assert_eq!(pixels.len(), width * height * channels);
        for (index, expected) in [0, (height / 2) * width + width / 2, width * height - 1]
            .into_iter()
            .zip(reference)
        {
            let pixel = &pixels[index * channels..][..channels];
            assert!(
                pixel
                    .iter()
                    .zip(expected)
                    .all(|(&sample, expected)| sample.abs_diff(expected) <= 3),
                "{name} at pixel {index}: {pixel:?} differs from {expected:?}"
            );
        }
    }
}

#[test]
fn jpeg_letterhead_uses_pdf_dimensions_for_an_oversized_extended_frame() {
    let mut jpeg = fixture("images/jpeg-dct-gray.jpg");
    let decode =
        |jpeg: &[u8]| decoded_jpeg(jpeg_letterhead(jpeg, (9, 17), "DeviceGray", ""), (9, 17), 1);
    let (original, _) = decode(&jpeg).expect("original JPEG");
    let marker = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .expect("SOF0");
    jpeg[marker + 1] = 0xC1;
    jpeg[marker + 5..marker + 9].fill(0xFF);
    let (repaired, metadata) = decode(&jpeg).expect("repaired JPEG");
    assert_eq!(repaired, original);
    assert_eq!((metadata.width, metadata.height), (9, 17));

    assert!(jpeg.ends_with(&[0xFF, 0xD9]));
    jpeg.truncate(jpeg.len() - 2);
    assert_eq!(
        decode(&jpeg).expect("complete scan without EOI").0,
        original
    );
    let scan = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xDA])
        .expect("SOS");
    assert!(matches!(
        decode(&jpeg[..scan + 8]),
        Err(DecodeFailure::ImageDecode)
    ));
}

#[test]
fn pdf_a_redraw_preserves_the_ycck_letterhead_and_decode_array() {
    let jpeg = fixture("images/jpeg-dct-ycck.jpg");
    let letterhead = jpeg_letterhead(&jpeg, (13, 9), "DeviceCMYK", "/Decode[1 0 1 0 1 0 1 0]");
    let result = engine()
        .render_detailed(
            RenderInput::new(document(r#""pdf-a-3b""#, 1).as_bytes())
                .with_assets(vec![letterhead.clone()]),
        )
        .expect("PDF/A redraw");
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(difference(letterhead, r#""pdf-a-3b""#, 8) < 0.001);
}

#[test]
fn pdf_a_and_pdf_ua_draw_the_letterhead_again() {
    for standard in [r#""pdf-a-3b""#, r#""pdf-ua-1""#, r#""pdf-a-3u","pdf-ua-1""#] {
        let pdf = render(&document(standard, 3), vec![fixture("pdf/letterhead.pdf")])
            .unwrap_or_else(|error| panic!("{standard}: {error}"));
        assert_eq!(page_count(&pdf), 3, "{standard}");
        let contents = tagged_page_contents(&pdf);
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
    let content = tagged_page_contents(&pdf).remove(0);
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
    assert!(count(&one, "/Subtype/Form") >= 1);
    assert_eq!(count(&one, "/Subtype/Form"), count(&three, "/Subtype/Form"));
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
fn recording_paths_and_outlines_preserves_the_uncached_bytes_across_standards()
-> Result<(), rentnerpdf::Error> {
    let cached = engine();
    let uncached = rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
        cache: rentnerpdf::CacheOptions {
            max_image_bytes: 0,
            ..Default::default()
        },
        ..engine_options()
    })?;
    let paths = letterhead_of(
        "",
        "q 30 35 200 170 re W n 0.3 0.6 0.9 rg 20 25 100 120 re f 1 0 0 RG 2 w [3 4] 1 d 40 40 m 160 160 l S Q",
    );
    for letterhead in [paths, fixture("pdf/letterhead.pdf"), feature_letterhead()] {
        for standard in [r#""pdf-a-3b""#, r#""pdf-ua-1""#] {
            let json = document(standard, 2);
            let input = || RenderInput::new(json.as_bytes()).with_assets(vec![letterhead.clone()]);
            let expected = uncached.render(input())?;
            for _ in 0..2 {
                assert!(cached.render(input())? == expected);
            }
        }
    }
    Ok(())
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
fn solid_stencils_match_an_rgb_image_with_the_same_coverage() -> Result<(), rentnerpdf::Error> {
    for (width, height, opaque) in [
        (16, 1, false),
        (16, 1, true),
        (1024, 512, false),
        (1024, 512, true),
    ] {
        let doc = document(r#""pdf-a-3b""#, 1);
        let compact = render(&doc, vec![solid_stencil(width, height, opaque, false)])?;
        let reference = render(&doc, vec![solid_stencil(width, height, opaque, true)])?;
        assert!(!contains(&compact, "/Luminosity"));
        assert_eq!(contains(&compact, "/SMask"), !opaque);
        if opaque && width == 1024 {
            assert!(compact.len() < reference.len());
        }
        let actual = rasterize(compact).rgb;
        let expected = rasterize(reference).rgb;
        assert!(
            actual == expected,
            "stencil differs from RGB with opaque={opaque}"
        );
        let pdf_a1 = document(r#""pdf-a-1b""#, 1);
        let result = render(&pdf_a1, vec![solid_stencil(width, height, opaque, false)]);
        if opaque {
            result?;
        } else {
            assert_eq!(
                result.as_ref().err().map(rentnerpdf::Error::code),
                Some(ErrorCode::StandardViolation)
            );
        }
    }
    Ok(())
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
        assert_error(&error, ErrorCode::StandardViolation, "pages[0].letterhead");
        assert!(error.message().contains(standard), "{error}");
        assert!(error.message().contains("embed"), "{error}");
    }
}

#[test]
fn documents_without_a_standard_still_embed_the_page() {
    let pdf = render(&document("", 1), vec![feature_letterhead()]).expect("render");
    // the importer copies the page's resources, the shading function among
    // them, which the redraw evaluates instead.
    assert!(contains(&pdf, "/FunctionType 4"));
    let redrawn = render(&document(r#""pdf-a-3b""#, 1), vec![feature_letterhead()]).expect("a");
    assert!(!contains(&redrawn, "/FunctionType 4"));
}
