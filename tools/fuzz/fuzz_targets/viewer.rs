//! Exercise one page per PDF, including the viewer's navigation, form, annotation and invoice APIs.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::viewer::{Document, FieldType};

fuzz_target!(|bytes: &[u8]| {
    if bytes.is_empty() || bytes.len() > 1 << 20 {
        return;
    }
    let Ok(pdf) = Document::open(bytes.to_vec()) else {
        return;
    };
    if let Ok(outline) = pdf.outline_json() {
        assert!(serde_json::from_slice::<Vec<serde_json::Value>>(&outline).is_ok());
    }
    let _ = pdf.invoice();
    let pages = pdf.page_count();
    if pages == 0 || pages > 20 {
        return;
    }
    let page = bytes.len() % pages;
    if let Ok(content) = pdf.page_content(page)
        && let Some(field) = content.fields.iter().find(|field| {
            !field.read_only && !field.password && field.field_type == FieldType::Text
        })
    {
        let mut edit = Vec::new();
        for text in [field.name.as_str(), "Dvořák"] {
            edit.extend_from_slice(&(text.len() as u32).to_le_bytes());
            edit.extend_from_slice(text.as_bytes());
        }
        if let Ok(updated) = pdf.filled_pdf(&edit) {
            assert!(updated.starts_with(bytes));
            if let Ok(reopened) = Document::open(updated) {
                let _ = reopened.page_content(page);
            }
        }
    }
    let Some((width, height)) = pdf.page_size(page) else {
        return;
    };
    // A highlight of one box, then a comment in the middle of the page.
    let number = |value: f64| (value as f32).to_le_bytes();
    let mut marks = Vec::new();
    marks.extend([0, page as u32, 1].map(u32::to_le_bytes));
    marks.extend([10.0, 10.0, width / 2.0, 12.0, 30.0].map(number));
    marks.extend([1, page as u32].map(u32::to_le_bytes));
    marks.extend([width / 2.0, height / 2.0].map(number));
    marks.push(4_u32.to_le_bytes());
    marks.push(*b"Note");
    if let Ok(annotated) = pdf.annotated_pdf(&marks.concat()) {
        assert!(annotated.starts_with(bytes));
        if let Ok(reopened) = Document::open(annotated) {
            let _ = reopened.page_content(page);
        }
    }
    // Keep even large-format pages within a thumbnail-sized raster budget.
    let scale = (256.0 / width.max(height)).min(1.0);
    if let Ok(frame) = pdf.render_page(page, scale, None) {
        assert_eq!(frame.width(), (width * scale).ceil() as u32);
        assert_eq!(frame.height(), (height * scale).ceil() as u32);
        assert_eq!(
            frame.rgba().len(),
            (frame.width() * frame.height() * 4) as usize
        );
    }
});
