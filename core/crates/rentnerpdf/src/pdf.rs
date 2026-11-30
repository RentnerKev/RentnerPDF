//! Writes a display list with krilla (D-20). krilla derives ToUnicode and
//! ActualText from each glyph's text range and subsets the embedded fonts.

use std::ops::Range;

use krilla::error::KrillaError;
use krilla::geom::Point;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::surface::Location;
use krilla::text::GlyphId;
use krilla::{Document as PdfDocument, SerializeSettings};

use crate::display::{DisplayItem, DisplayList};
use crate::error::{Error, ErrorCode};
use crate::ir::Meta;
use crate::text::{FontRegistry, ShapedGlyph};

struct PdfGlyph<'a>(&'a ShapedGlyph);

impl krilla::text::Glyph for PdfGlyph<'_> {
    fn glyph_id(&self) -> GlyphId {
        GlyphId::new(self.0.id)
    }
    fn text_range(&self) -> Range<usize> {
        self.0.text.clone()
    }
    fn x_advance(&self, size: f32) -> f32 {
        self.0.advance * size
    }
    fn x_offset(&self, size: f32) -> f32 {
        self.0.x_offset * size
    }
    fn y_offset(&self, size: f32) -> f32 {
        self.0.y_offset * size
    }
    fn y_advance(&self, _size: f32) -> f32 {
        0.0
    }
    fn location(&self) -> Option<Location> {
        None
    }
}

pub(crate) fn write(
    list: &DisplayList,
    fonts: &FontRegistry,
    meta: &Meta,
) -> Result<Vec<u8>, Error> {
    let mut document = PdfDocument::new_with(SerializeSettings::default());
    document.set_metadata(metadata(meta));
    for page in &list.pages {
        let settings = PageSettings::from_wh(page.width, page.height).ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                format!("invalid page size {} × {}", page.width, page.height),
            )
        })?;
        let mut pdf_page = document.start_page_with(settings);
        let mut surface = pdf_page.surface();
        for item in &page.items {
            match item {
                DisplayItem::Glyphs(run) => {
                    let face = fonts.face(run.font).ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "font missing at write time")
                    })?;
                    let glyphs: Vec<PdfGlyph<'_>> = run.glyphs.iter().map(PdfGlyph).collect();
                    surface.draw_glyphs(
                        Point::from_xy(run.x, run.baseline),
                        &glyphs,
                        face.pdf.clone(),
                        &run.text,
                        run.size,
                        false,
                    );
                }
            }
        }
        surface.finish();
        pdf_page.finish();
    }
    document.finish().map_err(|error| {
        let code = if matches!(error, KrillaError::Font(..)) {
            ErrorCode::UnsupportedFont
        } else {
            ErrorCode::Internal
        };
        Error::new(code, format!("PDF serialization failed: {error:?}"))
    })
}

fn metadata(meta: &Meta) -> Metadata {
    let mut metadata = Metadata::new().producer(format!("RentnerPDF {}", crate::engine_version()));
    if let Some(title) = &meta.title {
        metadata = metadata.title(title.clone());
    }
    if let Some(author) = &meta.author {
        metadata = metadata.authors(vec![author.clone()]);
    }
    if let Some(subject) = &meta.subject {
        metadata = metadata.description(subject.clone());
    }
    if !meta.keywords.is_empty() {
        metadata = metadata.keywords(meta.keywords.clone());
    }
    if let Some(lang) = &meta.lang {
        metadata = metadata.language(lang.clone());
    }
    metadata
}
