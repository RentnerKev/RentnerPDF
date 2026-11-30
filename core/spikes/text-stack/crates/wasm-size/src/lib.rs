//! wasm32 size probe for Spike B.
//!
//! Build one configuration at a time, for example:
//! `cargo build -p wasm-size --profile wasm-size --target wasm32-unknown-unknown
//! --no-default-features --features own,complex-scripts`.
//! Every export runs the whole selected path, so nothing is dead-stripped.

use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(any(feature = "own", feature = "parley", feature = "pdf"))]
use std::sync::Arc;

#[cfg(any(feature = "own", feature = "parley", feature = "pdf"))]
use text_stack::fonts::{FontFile, FontLibrary};

/// Baseline: hyphenation patterns and the line breaker's dependencies only.
#[wasm_bindgen]
pub fn hyphenate(word: &str, language: &str) -> Vec<u32> {
    use text_stack::breaking::{Hyphenator, HypherHyphenator};
    let mut positions = Vec::new();
    if let Some(hyphenator) = HypherHyphenator::for_language(language) {
        hyphenator.hyphenate(word, &mut positions);
    }
    positions
        .into_iter()
        .map(|position| position as u32)
        .collect()
}

#[cfg(any(feature = "own", feature = "parley", feature = "pdf"))]
fn library(font: Vec<u8>) -> FontLibrary {
    FontLibrary::from_memory(vec![FontFile {
        name: "input",
        data: Arc::new(font),
    }])
}

#[cfg(feature = "own")]
fn shaper(library: &FontLibrary) -> text_stack::own_variant::OwnShaper {
    text_stack::own_variant::OwnShaper::new(library)
}

#[cfg(all(feature = "parley", not(feature = "own")))]
fn shaper(library: &FontLibrary) -> text_stack::parley_variant::ParleyShaper {
    text_stack::parley_variant::ParleyShaper::new(library)
}

/// Shapes and breaks one paragraph; returns the line widths.
#[cfg(any(feature = "own", feature = "parley"))]
#[wasm_bindgen]
pub fn layout(font: Vec<u8>, text: &str, language: &str, width: f32, optimal: bool) -> Vec<f32> {
    use text_stack::model::{FontId, ParagraphStyle};
    use text_stack::{Breaker, lay_out};
    let library = library(font);
    let mut shaper = shaper(&library);
    let stack = [FontId(0)];
    let style = ParagraphStyle {
        font_size: 12.0,
        fonts: &stack,
        emoji_font: None,
        language,
        rtl: None,
    };
    let breaker = if optimal {
        Breaker::Optimal
    } else {
        Breaker::Greedy
    };
    lay_out(&mut shaper, text, &style, width, breaker)
        .lines
        .iter()
        .map(|line| line.width)
        .collect()
}

/// Lays out one paragraph and writes it with krilla.
#[cfg(all(feature = "pdf", any(feature = "own", feature = "parley")))]
#[wasm_bindgen]
pub fn render(font: Vec<u8>, text: &str, language: &str, width: f32) -> Vec<u8> {
    use text_stack::model::{FontId, ParagraphStyle};
    use text_stack::pdf::{PdfFonts, draw_paragraph, render_pages};
    use text_stack::{Breaker, lay_out};
    let library = library(font);
    let mut shaper = shaper(&library);
    let stack = [FontId(0)];
    let style = ParagraphStyle {
        font_size: 12.0,
        fonts: &stack,
        emoji_font: None,
        language,
        rtl: None,
    };
    let laid_out = lay_out(&mut shaper, text, &style, width, Breaker::Optimal);
    let Ok(fonts) = PdfFonts::new(&library) else {
        return Vec::new();
    };
    render_pages(1, |_, surface| {
        draw_paragraph(
            surface,
            &fonts,
            &laid_out.paragraph,
            &laid_out.lines,
            (40.0, 40.0),
            width,
        );
    })
    .unwrap_or_default()
}

/// krilla alone, fed with glyphs from the font's charmap (no shaping).
#[cfg(all(feature = "pdf", not(any(feature = "own", feature = "parley"))))]
#[wasm_bindgen]
pub fn render(font: Vec<u8>, glyph_ids: Vec<u32>, text: &str) -> Vec<u8> {
    use text_stack::breaking::{LineItem, LineLayout};
    use text_stack::model::{Cluster, FontId, Glyph, Run, ShapedParagraph};
    use text_stack::pdf::{PdfFonts, draw_paragraph, render_pages};
    let library = library(font);
    let count = glyph_ids.len().min(text.len()).max(1);
    let paragraph = ShapedParagraph {
        text: text.to_owned(),
        base_level: 0,
        runs: vec![Run {
            font: FontId(0),
            font_size: 12.0,
            level: 0,
            script: *b"Latn",
            clusters: 0..1,
            ascent: 10.0,
            descent: 3.0,
        }],
        clusters: vec![Cluster {
            text: 0..text.len(),
            glyphs: 0..glyph_ids.len(),
            advance: 6.0 * count as f32,
            run: 0,
            break_before: false,
            mandatory_break_after: false,
            is_space: false,
        }],
        glyphs: glyph_ids
            .iter()
            .map(|&id| Glyph {
                id,
                advance: 6.0,
                x_offset: 0.0,
                y_offset: 0.0,
            })
            .collect(),
    };
    let line = LineLayout {
        line: text_stack::breaking::LineBreak {
            start: 0,
            end: 1,
            hyphenated: false,
        },
        width: 6.0 * count as f32,
        ascent: 10.0,
        descent: 3.0,
        items: vec![LineItem {
            run: 0,
            clusters: 0..1,
            x: 0.0,
            width: 6.0 * count as f32,
            hyphen: None,
        }],
    };
    let Ok(fonts) = PdfFonts::new(&library) else {
        return Vec::new();
    };
    render_pages(1, |_, surface| {
        draw_paragraph(
            surface,
            &fonts,
            &paragraph,
            std::slice::from_ref(&line),
            (40.0, 40.0),
            500.0,
        );
    })
    .unwrap_or_default()
}
