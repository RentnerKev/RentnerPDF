//! Consumer proof: draws laid-out lines with krilla 0.8.2.
//!
//! krilla takes glyph ids, advances/offsets per em, a font and the text range
//! of every glyph's cluster; it derives ToUnicode and ActualText from that.

use std::ops::Range;

use krilla::geom::Point;
use krilla::surface::{Location, Surface};
use krilla::text::{Font, GlyphId};
use krilla::{Data, Document};

use crate::breaking::LineLayout;
use crate::fonts::FontLibrary;
use crate::model::{Glyph, ShapedParagraph};

/// A glyph prepared for krilla: values per em, text range in the paragraph.
#[derive(Clone, Debug)]
pub struct PdfGlyph {
    id: u32,
    text: Range<usize>,
    advance: f32,
    x_offset: f32,
    y_offset: f32,
}

impl PdfGlyph {
    fn new(glyph: &Glyph, text: Range<usize>, font_size: f32) -> Self {
        Self {
            id: glyph.id,
            text,
            advance: glyph.advance / font_size,
            x_offset: glyph.x_offset / font_size,
            y_offset: glyph.y_offset / font_size,
        }
    }
}

impl krilla::text::Glyph for PdfGlyph {
    fn glyph_id(&self) -> GlyphId {
        GlyphId::new(self.id)
    }
    fn text_range(&self) -> Range<usize> {
        self.text.clone()
    }
    fn x_advance(&self, size: f32) -> f32 {
        self.advance * size
    }
    fn x_offset(&self, size: f32) -> f32 {
        self.x_offset * size
    }
    fn y_offset(&self, size: f32) -> f32 {
        self.y_offset * size
    }
    fn y_advance(&self, _size: f32) -> f32 {
        0.0
    }
    fn location(&self) -> Option<Location> {
        None
    }
}

pub struct PdfFonts {
    fonts: Vec<Font>,
}

impl PdfFonts {
    pub fn new(library: &FontLibrary) -> Result<Self, String> {
        let fonts = library
            .files()
            .iter()
            .map(|file| {
                Font::new(Data::from(file.data.clone()), 0)
                    .ok_or_else(|| format!("krilla rejected {}", file.name))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { fonts })
    }
}

/// Draws `lines` with the first baseline at `(x, y)` (y grows downwards).
/// Returns the height used.
pub fn draw_paragraph(
    surface: &mut Surface<'_>,
    fonts: &PdfFonts,
    paragraph: &ShapedParagraph,
    lines: &[LineLayout],
    origin: (f32, f32),
    line_width: f32,
) -> f32 {
    let mut y = origin.1;
    let rtl_paragraph = paragraph.base_level % 2 == 1;
    for line in lines {
        y += line.ascent;
        let line_x = if rtl_paragraph {
            origin.0 + line_width - line.width
        } else {
            origin.0
        };
        for item in &line.items {
            let run = &paragraph.runs[item.run];
            let font = fonts.fonts[run.font.0 as usize].clone();
            let cluster_order: Vec<usize> = if run.is_rtl() {
                item.clusters.clone().rev().collect()
            } else {
                item.clusters.clone().collect()
            };
            let mut glyphs: Vec<PdfGlyph> = Vec::with_capacity(cluster_order.len());
            for index in cluster_order {
                let cluster = &paragraph.clusters[index];
                glyphs.extend(
                    paragraph
                        .cluster_glyphs(cluster)
                        .iter()
                        .map(|glyph| PdfGlyph::new(glyph, cluster.text.clone(), run.font_size)),
                );
            }
            let mut x = line_x + item.x;
            if let Some(hyphen) = item.hyphen
                && run.is_rtl()
            {
                draw_hyphen(surface, font.clone(), &hyphen, (x, y), run.font_size);
                x += hyphen.advance;
            }
            surface.draw_glyphs(
                Point::from_xy(x, y),
                &glyphs,
                font.clone(),
                &paragraph.text,
                run.font_size,
                false,
            );
            if let Some(hyphen) = item.hyphen
                && !run.is_rtl()
            {
                let width: f32 = glyphs
                    .iter()
                    .map(|glyph| glyph.advance * run.font_size)
                    .sum();
                draw_hyphen(surface, font, &hyphen, (x + width, y), run.font_size);
            }
        }
        y += line.descent;
    }
    y - origin.1
}

/// The inserted hyphen maps to U+00AD, so text extraction can drop it.
fn draw_hyphen(surface: &mut Surface<'_>, font: Font, hyphen: &Glyph, at: (f32, f32), size: f32) {
    let glyph = PdfGlyph::new(hyphen, 0..2, size);
    surface.draw_glyphs(
        Point::from_xy(at.0, at.1),
        &[glyph],
        font,
        "\u{AD}",
        size,
        false,
    );
}

/// Creates an A4 document; `draw` is called once per page.
pub fn render_pages(
    pages: usize,
    mut draw: impl FnMut(usize, &mut Surface<'_>),
) -> Result<Vec<u8>, String> {
    let mut document = Document::new();
    for index in 0..pages {
        let settings =
            krilla::page::PageSettings::from_wh(595.0, 842.0).ok_or("invalid page size")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        draw(index, &mut surface);
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|error| format!("krilla: {error:?}"))
}
