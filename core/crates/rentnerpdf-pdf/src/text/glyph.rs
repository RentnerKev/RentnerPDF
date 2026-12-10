//! Glyph identifiers and the glyph trait of the drawing API.

use std::ops::Range;

use crate::surface::Location;

/// The index of a glyph in a font.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct GlyphId(u32);

impl GlyphId {
    /// A glyph id.
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// The glyph id as a number.
    pub const fn to_u32(self) -> u32 {
        self.0
    }

    pub(crate) fn to_skrifa(self) -> skrifa::GlyphId {
        skrifa::GlyphId::new(self.0)
    }
}

/// A shaped glyph with its position in the run.
///
/// Advances and offsets are given for a font size, so that the caller can scale them with the
/// size of the text that is drawn (see [`Surface::draw_glyphs`](crate::Surface::draw_glyphs)).
pub trait Glyph {
    /// The glyph id in the font.
    fn glyph_id(&self) -> GlyphId;
    /// The range of bytes in the text of the run that the cluster of the glyph covers.
    fn text_range(&self) -> Range<usize>;
    /// The advance in the x direction at the font size.
    fn x_advance(&self, size: f32) -> f32;
    /// The offset in the x direction at the font size.
    fn x_offset(&self, size: f32) -> f32;
    /// The offset in the y direction at the font size.
    fn y_offset(&self, size: f32) -> f32;
    /// The advance in the y direction at the font size.
    fn y_advance(&self, size: f32) -> f32;
    /// A location that identifies the glyph; validation errors about the glyph report it.
    fn location(&self) -> Option<Location>;
}

/// A glyph with advances and offsets that are normalized to a font size of 1, that is divided
/// by the units per em. It implements [`Glyph`] for callers that have no type of their own.
#[derive(Debug, Clone)]
pub struct PositionedGlyph {
    /// The glyph id in the font.
    pub glyph_id: GlyphId,
    /// The range in the text that the cluster of the glyph covers.
    pub text_range: Range<usize>,
    /// The advance in the x direction.
    pub x_advance: f32,
    /// The offset in the x direction.
    pub x_offset: f32,
    /// The offset in the y direction.
    pub y_offset: f32,
    /// The advance in the y direction.
    pub y_advance: f32,
    /// The location of the glyph.
    pub location: Option<Location>,
}

impl Glyph for PositionedGlyph {
    fn glyph_id(&self) -> GlyphId {
        self.glyph_id
    }

    fn text_range(&self) -> Range<usize> {
        self.text_range.clone()
    }

    fn x_advance(&self, size: f32) -> f32 {
        self.x_advance * size
    }

    fn x_offset(&self, size: f32) -> f32 {
        self.x_offset * size
    }

    fn y_offset(&self, size: f32) -> f32 {
        self.y_offset * size
    }

    fn y_advance(&self, size: f32) -> f32 {
        self.y_advance * size
    }

    fn location(&self) -> Option<Location> {
        self.location
    }
}

/// A glyph of a PDF font: a code of a Type 3 font (one byte) or a CID (two bytes).
#[derive(Clone, Copy)]
pub(crate) enum PdfGlyph {
    Type3(u8),
    Cid(u16),
}

impl PdfGlyph {
    /// Writes the code of the glyph into a string to show.
    #[inline(always)]
    pub(crate) fn encode_into(self, slice: &mut Vec<u8>) {
        match self {
            Self::Type3(code) => slice.push(code),
            Self::Cid(cid) => slice.extend_from_slice(&cid.to_be_bytes()),
        }
    }
}
