#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Output tests: documents are written and read back with the crate's own reader and
//! searched for the structure that matters.

use std::sync::Arc;

use super::*;
use crate::geometry::{Affine, BezPath, Rect, Size};
use crate::pdf::configure::{Archival, ConfigurationBuilder, ValidationError};
use crate::pdf::syntax::Pdf;
use crate::pdf::{
    BlendMode, Error, Fill, FillRule, Graphic, Image, LinearGradient, Location, Mask, MaskType,
    NormalizedF32, Paint, PdfDocument, RadialGradient, SpreadMethod, Stop, Stroke, Surface, rgb,
};

fn settings() -> SerializeSettings {
    SerializeSettings {
        compress_content_streams: false,
        xmp_metadata: false,
        ..SerializeSettings::default()
    }
}

fn count(haystack: &[u8], needle: &str) -> usize {
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle.as_bytes())
        .count()
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    count(haystack, needle) > 0
}

fn triangle() -> BezPath {
    let mut path = BezPath::new();
    path.move_to((10.0, 10.0));
    path.line_to((60.0, 20.0));
    path.line_to((30.0, 50.0));
    path.close_path();
    path
}

fn color(r: u8, g: u8, b: u8) -> Paint {
    rgb::Color::new(r, g, b).into()
}

fn stops(opacity: f32) -> Vec<Stop> {
    vec![
        Stop {
            offset: NormalizedF32::ZERO,
            color: rgb::Color::new(255, 0, 0).into(),
            opacity: NormalizedF32::ONE,
        },
        Stop {
            offset: NormalizedF32::ONE,
            color: rgb::Color::new(0, 0, 255).into(),
            opacity: NormalizedF32::new(opacity).unwrap(),
        },
    ]
}

fn document_with(draw: impl Fn(&mut Surface<'_>)) -> Vec<u8> {
    let mut document = Document::new_with(settings());
    let mut page = document.start_page_with(PageSettings::from_wh(100.0, 80.0).unwrap());
    let mut surface = page.surface();
    draw(&mut surface);
    surface.finish();
    page.finish();
    document.finish().unwrap()
}

#[test]
fn a_page_has_its_size_and_a_flipped_surface() {
    let bytes = document_with(|surface| {
        surface.set_fill(Some(Fill {
            paint: color(255, 0, 0),
            ..Fill::default()
        }));
        surface.draw_rect(Rect::new(10.0, 10.0, 40.0, 30.0));
    });
    assert!(bytes.starts_with(b"%PDF-1.7"));
    let pdf = Pdf::new(bytes.clone()).unwrap();
    assert_eq!(pdf.pages().len(), 1);
    assert_eq!(pdf.pages()[0].render_dimensions(), (100.0, 80.0));
    // The root transform flips y; the solid RGB rectangle takes the fast path.
    assert!(contains(&bytes, "1 0 0 -1 0 80 cm"));
    assert!(contains(&bytes, "1 0 0 rg"));
    assert!(contains(&bytes, "10 10 m 40 10 l 40 30 l 10 30 l"));
    assert!(contains(&bytes, "/ProcSet[/PDF/Text/ImageC/ImageB]"));
}

#[test]
fn an_empty_document_has_one_page() {
    let bytes = Document::new_with(settings()).finish().unwrap();
    assert_eq!(Pdf::new(bytes).unwrap().pages().len(), 1);
}

#[test]
fn equal_resources_are_written_once() {
    let bytes = document_with(|surface| {
        for _ in 0..3 {
            surface.set_fill(Some(Fill {
                paint: LinearGradient {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 50.0,
                    y2: 0.0,
                    transform: Affine::IDENTITY,
                    spread_method: SpreadMethod::Pad,
                    stops: stops(1.0),
                    anti_alias: false,
                }
                .into(),
                opacity: NormalizedF32::new(0.5).unwrap(),
                rule: FillRule::NonZero,
            }));
            surface.draw_path(&triangle());
        }
    });
    // One shading function, one pattern, one graphics state for the three draws.
    assert_eq!(count(&bytes, "/PatternType 2"), 1);
    assert_eq!(count(&bytes, "/FunctionType 2"), 1);
    assert_eq!(count(&bytes, "/Type/ExtGState"), 1);
    assert_eq!(count(&bytes, " gs"), 3);
}

#[test]
fn clip_transform_and_opacity_write_nested_state() {
    let bytes = document_with(|surface| {
        surface.set_fill(Some(Fill {
            paint: color(0, 128, 0),
            ..Fill::default()
        }));
        surface.push_transform(&Affine::new([2.0, 0.0, 0.0, 2.0, 5.0, 6.0]));
        surface.push_clip_path(&triangle(), &FillRule::EvenOdd);
        surface.push_blend_mode(BlendMode::Multiply);
        surface.draw_rect(Rect::new(0.0, 0.0, 20.0, 20.0));
        surface.pop();
        surface.push_opacity(NormalizedF32::new(0.5).unwrap());
        surface.draw_rect(Rect::new(1.0, 1.0, 5.0, 5.0));
        surface.pop();
        surface.pop();
        surface.pop();
        assert_eq!(surface.ctm(), Affine::IDENTITY);
    });
    // The clip path is mapped to the page: scale 2, translate (5, 6), flip y.
    assert!(contains(&bytes, "25 54 m 125 34 l 65 -26 l"));
    assert!(contains(&bytes, "/BM/Multiply"));
    // A layer with an opacity is a form XObject drawn with CA and ca.
    assert!(contains(&bytes, "/Subtype/Form"));
    assert!(contains(&bytes, "/CA 0.5"));
    assert!(contains(&bytes, "/ca 0.5"));
    assert!(contains(&bytes, "/I true"));
}

#[test]
fn a_gradient_with_opacity_gets_a_luminosity_mask_and_functions() {
    let bytes = document_with(|surface| {
        surface.set_fill(Some(Fill {
            paint: RadialGradient {
                fx: 20.0,
                fy: 20.0,
                fr: 0.0,
                cx: 30.0,
                cy: 30.0,
                cr: 25.0,
                transform: Affine::new([1.0, 0.0, 0.0, 1.0, 4.0, 5.0]),
                spread_method: SpreadMethod::Pad,
                stops: stops(0.25),
                anti_alias: false,
            }
            .into(),
            ..Fill::default()
        }));
        surface.draw_path(&triangle());
    });
    assert!(contains(&bytes, "/ShadingType 3"));
    assert!(contains(&bytes, "/C0[1 0 0]"));
    assert!(contains(&bytes, "/C1[0 0 1]"));
    // The opacity stops give a luminosity soft mask.
    assert!(contains(&bytes, "/Type/Mask/S/Luminosity"));
    assert!(contains(&bytes, "/CS/DeviceGray"));
    // The pattern matrix is the page transform times the gradient transform.
    assert!(contains(&bytes, "/Matrix[1 0 0 -1 4 75]"));
}

#[test]
fn multiple_stops_are_stitched_and_other_spreads_use_postscript() {
    let three = vec![
        Stop {
            offset: NormalizedF32::ZERO,
            color: rgb::Color::new(255, 0, 0).into(),
            opacity: NormalizedF32::ONE,
        },
        Stop {
            offset: NormalizedF32::new(0.3).unwrap(),
            color: rgb::Color::new(0, 255, 0).into(),
            opacity: NormalizedF32::ONE,
        },
        Stop {
            offset: NormalizedF32::ONE,
            color: rgb::Color::new(0, 0, 255).into(),
            opacity: NormalizedF32::ONE,
        },
    ];
    let bytes = document_with(|surface| {
        for spread in [
            SpreadMethod::Pad,
            SpreadMethod::Repeat,
            SpreadMethod::Reflect,
        ] {
            surface.set_fill(Some(Fill {
                paint: LinearGradient {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 50.0,
                    y2: 0.0,
                    transform: Affine::IDENTITY,
                    spread_method: spread,
                    stops: three.clone(),
                    anti_alias: false,
                }
                .into(),
                ..Fill::default()
            }));
            surface.draw_path(&triangle());
        }
    });
    assert!(contains(&bytes, "/FunctionType 3"));
    assert!(contains(&bytes, "/Bounds[0.3]"));
    assert!(contains(&bytes, "/FunctionType 4"));
}

#[test]
fn masks_become_soft_masks_in_a_group() {
    let bytes = document_with(|surface| {
        let mut builder = surface.stream_builder();
        let mut inner = builder.surface();
        inner.set_fill(Some(Fill {
            paint: crate::pdf::luma::Color::white().into(),
            ..Fill::default()
        }));
        inner.draw_path(&triangle());
        inner.finish();
        let stream = builder.finish();
        surface.push_mask(Mask::new(stream, MaskType::Alpha));
        surface.set_fill(Some(Fill {
            paint: color(1, 2, 3),
            ..Fill::default()
        }));
        surface.draw_rect(Rect::new(0.0, 0.0, 50.0, 50.0));
        surface.pop();
    });
    assert!(contains(&bytes, "/Type/Mask/S/Alpha"));
    // The masked content is a form XObject in an RGB group.
    assert!(contains(&bytes, "/CS/DeviceRGB"));
}

#[test]
fn images_with_alpha_get_a_soft_mask() {
    let mut pixels = Vec::new();
    for index in 0..16u8 {
        pixels.extend_from_slice(&[index * 10, 20, 30, index * 16]);
    }
    let image = Image::from_rgba8(pixels, 4, 4);
    let bytes = document_with(|surface| {
        surface.draw_image(image.clone(), Size::new(40.0, 40.0));
        surface.draw_image(image.clone(), Size::new(20.0, 20.0));
    });
    // Both draws share the image and its mask.
    assert_eq!(count(&bytes, "/Subtype/Image"), 2);
    assert_eq!(count(&bytes, "/SMask "), 1);
    assert!(contains(&bytes, "/ColorSpace/DeviceGray"));
    assert!(contains(&bytes, "/Width 4"));
    // The unit square is scaled to the size; the flip of the image cancels the root flip.
    assert!(contains(&bytes, "40 0 0 40 0 40 cm"));
    assert!(contains(&bytes, "20 0 0 20 0 60 cm"));
}

#[test]
fn graphics_are_drawn_by_reference() {
    let bytes = document_with(|surface| {
        let mut builder = surface.stream_builder();
        let mut inner = builder.surface();
        inner.set_stroke(Some(Stroke {
            paint: color(9, 9, 9),
            width: 2.0,
            ..Stroke::default()
        }));
        inner.draw_path(&triangle());
        inner.finish();
        let graphic = Graphic::new(builder.finish(), true);
        surface.draw_graphic(graphic.clone());
        surface.push_transform(&Affine::translate((5.0, 5.0)));
        surface.draw_graphic(graphic);
        surface.pop();
    });
    assert_eq!(count(&bytes, "/Subtype/Form"), 1);
    assert_eq!(count(&bytes, " Do"), 2);
}

#[test]
fn pdf_a1_rejects_transparency_and_reports_the_location() {
    let configuration = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A1_B)
        .finish()
        .unwrap();
    let mut document = Document::new_with(SerializeSettings {
        configuration,
        ..settings()
    });
    let mut page = document.start_page();
    let mut surface = page.surface();
    surface.set_location(Location::new(7).unwrap());
    surface.set_fill(Some(Fill {
        paint: color(1, 2, 3),
        opacity: NormalizedF32::new(0.5).unwrap(),
        rule: FillRule::NonZero,
    }));
    surface.draw_rect(Rect::new(0.0, 0.0, 10.0, 10.0));
    surface.reset_location();
    surface.finish();
    page.finish();
    match document.finish() {
        Err(Error::Validation(errors)) => {
            assert!(
                errors
                    .iter()
                    .any(|(error, _)| matches!(error, ValidationError::Transparency(Some(location)) if location.get() == 7)),
                "{errors:?}"
            );
        }
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn a_relaxed_finish_returns_the_file_and_the_report() {
    let configuration = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A1_B)
        .finish()
        .unwrap();
    let mut document = Document::new_with(SerializeSettings {
        configuration,
        ..settings()
    });
    let mut page = document.start_page();
    let mut surface = page.surface();
    surface.push_opacity(NormalizedF32::new(0.5).unwrap());
    surface.draw_rect(Rect::new(0.0, 0.0, 10.0, 10.0));
    surface.pop();
    surface.finish();
    page.finish();
    let (bytes, report) = document.finish_relaxed().unwrap();
    assert!(Pdf::new(bytes).is_ok());
    assert!(
        report
            .iter()
            .any(|(error, _)| matches!(error, ValidationError::Transparency(_)))
    );
}

#[test]
fn a_standard_for_archives_does_not_allow_the_print_dialog() {
    for (validator, is_allowed) in [
        (Some(Archival::A1_B), false),
        (Some(Archival::A3_B), false),
        (Some(Archival::A4), false),
        (None, true),
    ] {
        let mut builder = ConfigurationBuilder::new();
        if let Some(validator) = validator {
            builder = builder.with_archival_validator(validator);
        }
        let mut document = Document::new_with(SerializeSettings {
            configuration: builder.finish().unwrap(),
            ..settings()
        });
        document.set_opening_view(OpeningView {
            print: true,
            ..OpeningView::default()
        });
        document.start_page().finish();
        let (_, report) = document.finish_relaxed().unwrap();
        let is_reported = report
            .iter()
            .any(|(error, _)| matches!(error, ValidationError::OpensPrintDialog));
        assert_eq!(is_reported, !is_allowed, "{validator:?}");
    }
}

#[test]
fn deferred_compression_matches_immediate_compression() {
    let build = |deferred: bool| {
        let mut document = Document::new_with(SerializeSettings {
            compress_content_streams: true,
            ..settings()
        });
        if deferred {
            document.enable_deferred_page_compression();
        }
        for _ in 0..3 {
            let mut page = document.start_page();
            let mut surface = page.surface();
            surface.draw_path(&triangle());
            surface.finish();
            page.finish();
        }
        if deferred {
            let mut batches = 0;
            document.compress_pending_pages(|contents| {
                batches += 1;
                assert_eq!(contents.len(), 3);
                contents
                    .iter()
                    .map(|content| crate::deflate::encode_zlib(content))
                    .collect()
            });
            assert_eq!(batches, 1);
        }
        document.finish().unwrap()
    };
    let immediate = build(false);
    let deferred = build(true);
    assert_eq!(immediate, deferred);
    assert!(contains(&deferred, "/Filter/FlateDecode"));
    assert_eq!(Pdf::new(deferred).unwrap().pages().len(), 3);
}

#[test]
fn pages_left_pending_are_compressed_when_the_document_finishes() {
    let mut document = Document::new_with(SerializeSettings {
        compress_content_streams: true,
        ..settings()
    });
    document.enable_deferred_page_compression();
    let mut page = document.start_page();
    page.surface().draw_path(&triangle());
    page.finish();
    let bytes = document.finish().unwrap();
    assert!(contains(&bytes, "/Filter/FlateDecode"));
}

#[test]
fn the_output_is_deterministic_and_has_a_file_id() {
    let draw = |surface: &mut Surface<'_>| surface.draw_path(&triangle());
    let first = document_with(draw);
    let second = document_with(draw);
    assert_eq!(first, second);
    assert!(contains(&first, "/ID["));
}

#[test]
fn embedded_pages_are_drawn_as_form_xobjects() {
    let source = document_with(|surface| surface.draw_path(&triangle()));
    let pdf = Arc::new(Pdf::new(source).unwrap());
    let document = PdfDocument::new(pdf);
    let bytes = document_with(|surface| {
        surface.draw_pdf_page(&document, Size::new(50.0, 40.0), 0);
        surface.draw_pdf_page(&document, Size::new(25.0, 20.0), 0);
    });
    // A page that is drawn twice is copied once.
    assert_eq!(count(&bytes, "/Subtype/Form"), 1);
    assert_eq!(count(&bytes, " Do"), 2);
}
