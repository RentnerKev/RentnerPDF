//! Fonts and glyphs: the [`Font`] type, the [`Glyph`] trait that the glyph runs of
//! `Surface::draw_glyphs` implement, and how fonts are written to the file.
//!
//! A [`Font`] is an OpenType font (TrueType, CFF, or a font of a collection) at a location
//! of its design space. A document embeds it in two kinds of PDF fonts, as needed:
//!
//! - A CID font (`Type0` with a `CIDFontType2` or `CIDFontType0` descendant) with the
//!   `Identity-H` encoding holds the glyphs that are drawn from their outlines. Only the
//!   glyphs that the document uses are embedded (see [`subset`]), renumbered consecutively
//!   from 0 (`.notdef`), and the glyph number is the CID. The widths, the ToUnicode CMap
//!   and, where the PDF version has it, the `CIDSet` are written with the font.
//! - Type 3 fonts hold the glyphs that are not outlines: `COLR` colour glyphs, `SVG` glyphs
//!   (drawn by `SerializeSettings::render_svg_glyph_fn`) and bitmap glyphs (`sbix` and
//!   `CBDT`). A glyph procedure draws the glyph. A Type 3 font holds up to 256 glyphs, so
//!   there can be several for one font.
//!
//! Which text a glyph stands for comes from the text range of its cluster. The first text
//! given for a glyph goes into the ToUnicode CMap; text that differs, and clusters of several
//! glyphs, are written as `/ActualText` marked content, and a run of right-to-left text as
//! `/ReversedChars`. A document that must have a mapping for every glyph (PDF/UA) gets
//! the text of every glyph into the CMap, and reports glyphs that have none
//! ([`ValidationError`](crate::pdf::configure::ValidationError)).

pub mod subset;

mod bitmap;
mod cid;
mod colr;
mod container;
mod drawing;
mod font;
mod glyph;
mod outline;
mod spans;
mod standard;
mod svg;
mod type3;

#[cfg(test)]
pub(crate) mod tests;

use crate::fonts::sfnt::GlyphId;
pub use font::Font;
pub use glyph::{Glyph, PositionedGlyph};
pub use standard::StandardFont;

pub(crate) use cid::CidFont;
pub(crate) use container::{FontContainer, PdfFont};
pub(crate) use drawing::draw_glyph;
#[cfg(any(feature = "viewer", feature = "live-preview"))]
pub(crate) use drawing::has_color_glyph;
/// The three kinds of color glyphs, for the live preview.
#[cfg(feature = "live-preview")]
pub(crate) mod color_glyph {
    pub(crate) use super::bitmap::placed_png;
    pub(crate) use super::colr::{ColorLayers, Composition, Instruction, layers};
    pub(crate) use super::outline::OutlinePath;
    pub(crate) use super::svg::document;
}
pub(crate) use glyph::PdfGlyph;
#[cfg(any(feature = "viewer", feature = "live-preview"))]
pub(crate) use outline::{GlyphOutlines, OutlineBuilder};
pub(crate) use spans::{GlyphGrouper, GlyphSpan, GlyphSpanner, use_text_spanner};
pub(crate) use type3::ColoredGlyph;

/// The units per em of the text space of CID fonts.
pub(crate) const PDF_UNITS_PER_EM: f32 = 1000.0;

/// The identity of the CID font of a font.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub(crate) struct CidIdentifier(pub(crate) Font);

/// The identity of a Type 3 font. A font can need several, because a Type 3 font holds at
/// most 256 glyphs, so an index tells them apart.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub(crate) struct Type3Identifier(pub(crate) Font, pub(crate) usize);

/// The identity of a font object of the file.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub(crate) enum FontIdentifier {
    Cid(CidIdentifier),
    Type3(Type3Identifier),
}
