//! Helpers for the text tests: paragraph layout on a new engine with Noto
//! Sans Regular, and paragraph styles.

use rentnerpdf::text::{Paragraph, ParagraphStyle};

use crate::common::engine;

/// Lays out `text` on a new [`engine`]; every call gets its own engine.
pub fn layout(text: &str, style: &ParagraphStyle) -> Paragraph {
    engine().layout_paragraph(text, style).expect("layout")
}

/// The default style with lines of at most `max_width` points.
pub fn width(max_width: f32) -> ParagraphStyle {
    ParagraphStyle {
        max_width,
        ..ParagraphStyle::default()
    }
}
