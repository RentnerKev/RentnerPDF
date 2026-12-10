//! Fonts and glyphs.
//!
//! STAGE 5: this module holds only what the validation errors of [`crate::configure`] name,
//! so they have their final shape. Stage 5 replaces the bodies of [`Font`] and [`GlyphId`] with
//! the real types (an `Arc`-shared font with a hash and equality that depend on its
//! immutable data), and adds the CID and Type 3 fonts, subsetting and the glyph drawing
//! methods of `Surface`.

/// A font. A placeholder until stage 5 provides the font type; it only identifies a font in
/// validation errors.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    id: u64,
}

impl Font {
    /// A font known by an identifier chosen by the caller.
    pub fn placeholder(id: u64) -> Self {
        Self { id }
    }

    /// The identifier given to [`Font::placeholder`].
    pub fn id(&self) -> u64 {
        self.id
    }
}

/// The index of a glyph in a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
}
