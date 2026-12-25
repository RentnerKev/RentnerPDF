#![allow(clippy::expect_used)]
use crate::geometry::Rect;
use crate::interpreter::font::FontData;
use crate::interpreter::geometry::TransformExt;
use crate::interpreter::syntax::Pdf;
use crate::interpreter::{
    Context, DummyDevice, InterpreterCache, InterpreterSettings, InterpreterWarning, interpret_page,
};
use std::sync::{Arc, Mutex, PoisonError};

/// A font program for every query, standing in for Helvetica.
const FONT: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoSansHebrew-Regular.ttf");

/// Interpret a page with the content stream `content` and no font resources;
/// returns how often an unsupported font was reported. With `fallback`, the
/// font resolver supplies a program for the fallback font.
fn unsupported_fonts(content: &str, fallback: bool) -> usize {
    let data = format!(
        "%PDF-1.7\n\
         1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
         /Resources << >> >>\nendobj\n\
         4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
         trailer\n<< /Root 1 0 R >>\n%%EOF\n",
        content.len()
    );
    let pdf = Pdf::new(data.into_bytes()).expect("valid PDF");
    let page = pdf.page(0).expect("one page");

    let reports = Arc::new(Mutex::new(0));
    let sink = Arc::clone(&reports);
    let settings = InterpreterSettings {
        font_resolver: if fallback {
            Arc::new(|_| Some((Arc::new(FONT) as FontData, 0)))
        } else {
            Arc::new(|_| None)
        },
        warning_sink: Arc::new(move |warning| {
            if matches!(warning, InterpreterWarning::UnsupportedFont) {
                *sink.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            }
        }),
        ..InterpreterSettings::default()
    };
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, 100.0, 100.0),
        &cache,
        page.xref(),
        settings,
    );
    interpret_page(&page, &mut context, &mut DummyDevice);

    *reports.lock().unwrap_or_else(PoisonError::into_inner)
}

#[test]
fn text_without_a_font_is_reported() {
    for content in [
        // No font set.
        "BT (Hi) Tj ET",
        "BT [(H) -20 (i)] TJ ET",
        "BT 12 TL (Hi) ' ET",
        "BT 1 2 (Hi) \" ET",
        // A font the resources lack.
        "BT /F1 12 Tf (Hi) Tj ET",
        "BT /F1 12 Tf 12 TL (Hi) ' ET",
        "BT /F1 12 Tf 1 2 (Hi) \" ET",
    ] {
        assert!(unsupported_fonts(content, false) > 0, "{content}");
    }

    // Nothing is lost without text.
    assert_eq!(
        unsupported_fonts("BT /F1 12 Tf () Tj [-20] TJ ET", false),
        0
    );
}

#[test]
fn text_in_the_fallback_font_is_reported_where_it_is_left_out() {
    // ASCII text is drawn in the fallback font.
    for content in [
        "BT (Hi) Tj ET",
        "BT /F1 12 Tf [(H) -20 (i)] TJ ET",
        "BT 12 TL (Hi) ' ET",
        "BT /F1 12 Tf 1 2 (Hi) \" ET",
    ] {
        assert_eq!(unsupported_fonts(content, true), 0, "{content}");
    }

    // Other text is left out.
    assert!(unsupported_fonts("BT /F1 12 Tf (\\344) Tj ET", true) > 0);
}
