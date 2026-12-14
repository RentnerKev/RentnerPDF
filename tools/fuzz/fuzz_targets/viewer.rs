//! Exercise one page per PDF, including the viewer's navigation and form APIs.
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
