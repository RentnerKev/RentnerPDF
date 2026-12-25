//! Type 1 fonts in PFA or PFB form, read as read-fonts' `Type1Font` reads
//! them after FreeType's `t1load.c`.
//!
//! Unlike read-fonts, the tokenizer looks ahead without recursion and
//! procedures nest without recursion, so long runs of numbers and deeply
//! nested braces cannot overflow the stack.

mod dicts;
mod numbers;
mod parser;

use std::ops::Range;

use dicts::{RawDicts, decrypt};
use parser::{Parser, Token};

use super::charstring::{self, Context};
use super::encoding::PredefinedEncoding;
use super::fixed::{Fixed, Matrix};
use super::transform::{ScaledFontMatrix, Transform};
use super::{Error, GlyphId};
use crate::fonts::pen::OutlinePen;
use crate::hash::FxHashMap;

/// A Type 1 font.
pub struct Type1Font {
    matrix: ScaledFontMatrix,
    charstrings: Charstrings,
    subrs: Subrs,
    encoding: Option<RawEncoding>,
    weight_vector: Vec<Fixed>,
}

impl Type1Font {
    /// Reads a Type 1 font from PFA (text) or PFB (binary segments) data.
    pub fn new(data: &[u8]) -> Result<Self, Error> {
        RawDicts::new(data)
            .and_then(|dicts| Self::from_dicts(dicts.base, &dicts.private))
            .ok_or(Error::InvalidFontFormat)
    }

    fn from_dicts(base: &[u8], private: &[u8]) -> Option<Self> {
        let mut matrix = ScaledFontMatrix {
            matrix: Matrix::IDENTITY,
            scale: 1000,
        };
        let mut weight_vector = Vec::new();
        let mut encoding_offset = None;
        let mut has_weight = false;
        let mut parser = Parser::new(base);
        // The entries are parsed as read-fonts parses them, also those whose
        // values are not kept, since parsing them consumes tokens.
        while let Some(token) = parser.next() {
            match token {
                Token::Name(b"FontName" | b"FullName" | b"FamilyName") => {
                    parser.read_string();
                }
                // /Weight also appears elsewhere in multiple master fonts;
                // the first string counts.
                Token::Name(b"Weight") => {
                    if !has_weight {
                        has_weight = parser.read_string().is_some();
                    }
                }
                Token::Name(
                    b"ItalicAngle" | b"IsFixedPitch" | b"UnderlinePosition" | b"UnderlineThickness",
                ) => {
                    parser.next();
                }
                Token::Name(b"FontBBox") => {
                    parser.read_font_bbox();
                }
                Token::Name(b"FontMatrix") => matrix = parser.read_font_matrix()?,
                // Parsed after the charstrings, which it refers to.
                Token::Name(b"Encoding") => encoding_offset = Some(parser.pos),
                Token::Name(b"WeightVector") => {
                    // Some fonts name /WeightVector outside of a procedure.
                    if let Some(weights) = parser.read_weight_vector() {
                        weight_vector = weights;
                    }
                }
                _ => {}
            }
        }
        let mut subrs = Subrs::default();
        let mut charstrings = Charstrings::default();
        let mut parser = Parser::new(private);
        let mut len_iv = 4;
        while let Some(token) = parser.next() {
            match token {
                Token::Name(b"lenIV") => len_iv = parser.read_int()?,
                // FreeType keeps the first subroutines and charstrings of
                // fonts that hold several copies.
                Token::Name(b"Subrs") if subrs.index.is_empty() => {
                    subrs = parser.read_subrs(len_iv)?;
                }
                Token::Name(b"CharStrings") if charstrings.index.is_empty() => {
                    charstrings = parser.read_charstrings(len_iv)?;
                }
                _ => {}
            }
        }
        // FreeType rejects fonts without /CharStrings.
        if charstrings.index.is_empty() {
            return None;
        }
        let encoding = match encoding_offset {
            Some(offset) => Some(Parser::new(base.get(offset..)?).read_encoding(&charstrings)?),
            None => None,
        };
        Some(Self {
            matrix,
            charstrings,
            subrs,
            encoding,
            weight_vector,
        })
    }

    /// The number of glyphs (charstrings); glyph 0 is `.notdef`.
    pub fn num_glyphs(&self) -> u32 {
        self.charstrings.index.len() as u32
    }

    /// The name of `glyph`.
    pub fn glyph_name(&self, glyph: GlyphId) -> Option<&str> {
        self.charstrings.name(glyph.to_u32())
    }

    /// The encoding: character codes to glyphs.
    pub fn encoding(&self) -> Option<Type1Encoding<'_>> {
        self.encoding.as_ref().map(|encoding| Type1Encoding {
            encoding,
            charstrings: &self.charstrings,
        })
    }

    /// Draws `glyph` to `pen`: unscaled in font units, or at `ppem` pixels
    /// per em. Returns the advance width if the charstring states one.
    pub fn draw(
        &self,
        glyph: GlyphId,
        ppem: Option<f32>,
        pen: &mut impl OutlinePen,
    ) -> Result<Option<f32>, Error> {
        let transform = Transform {
            matrix: self.matrix.matrix,
            scale: ppem.map(|ppem| Transform::compute_scale(ppem, self.matrix.scale)),
        };
        let charstring = self
            .charstrings
            .get(glyph.to_u32())
            .ok_or(Error::OutOfBounds)?;
        let width = charstring::draw(self, charstring, transform, None, pen)?;
        Ok(width.map(|width| transform.transform_h_metric(width).to_f32().max(0.0)))
    }
}

impl Context for Type1Font {
    fn is_type1(&self) -> bool {
        true
    }

    fn seac_components(&self, base_code: i32, accent_code: i32) -> Result<[&[u8]; 2], Error> {
        let decode = |code: i32| {
            let name = PredefinedEncoding::Standard
                .name(u8::try_from(code).map_err(|_| Error::InvalidSeacCode(code))?);
            self.charstrings
                .index_for_name(name)
                .and_then(|index| self.charstrings.get(index))
                .ok_or(Error::InvalidSeacCode(code))
        };
        let base = decode(base_code)?;
        let accent = decode(accent_code)?;
        Ok([base, accent])
    }

    fn global_subr(&self, _index: i32) -> Result<&[u8], Error> {
        Err(Error::MissingSubroutines)
    }

    fn subr(&self, index: i32) -> Result<&[u8], Error> {
        self.subrs.get(index as u32).ok_or(Error::OutOfBounds)
    }

    fn weight_vector(&self) -> &[Fixed] {
        &self.weight_vector
    }
}

/// The mapping of a Type 1 font from character codes to glyphs.
#[derive(Clone, Copy)]
pub struct Type1Encoding<'a> {
    encoding: &'a RawEncoding,
    charstrings: &'a Charstrings,
}

impl<'a> Type1Encoding<'a> {
    /// The glyph name of the character code `code`.
    pub fn glyph_name(&self, code: u8) -> Option<&'a str> {
        match self.encoding {
            RawEncoding::Predefined(predefined) => Some(predefined.name(code)),
            RawEncoding::Custom(glyphs) => self
                .charstrings
                .name(glyphs.get(usize::from(code))?.to_u32()),
        }
    }

    /// The glyph of the character code `code`.
    pub fn map(&self, code: u8) -> Option<GlyphId> {
        match self.encoding {
            RawEncoding::Predefined(predefined) => self
                .charstrings
                .index_for_name(predefined.name(code))
                .map(GlyphId::new),
            RawEncoding::Custom(glyphs) => glyphs.get(usize::from(code)).copied(),
        }
    }
}

#[derive(PartialEq, Debug)]
enum RawEncoding {
    Predefined(PredefinedEncoding),
    /// The glyph of each code.
    Custom(Vec<GlyphId>),
}

/// The key of the charstring encryption.
const CHARSTRING_SEED: u32 = 4330;

/// The subroutines of a font.
#[derive(Default)]
struct Subrs {
    data: Vec<u8>,
    /// The subroutine numbers and their data, by number. The type and the
    /// sort follow read-fonts, so duplicate numbers resolve the same way.
    index: Vec<(u32, Range<usize>)>,
    /// Whether subroutine `n` is entry `n`.
    is_dense: bool,
}

impl Subrs {
    fn get(&self, index: u32) -> Option<&[u8]> {
        let entry = if self.is_dense {
            index as usize
        } else {
            self.index
                .binary_search_by_key(&index, |entry| entry.0)
                .ok()?
        };
        self.data.get(self.index.get(entry)?.1.clone())
    }
}

struct CharstringEntry {
    name: Range<usize>,
    data: Range<usize>,
}

/// The charstrings of a font, with glyph names.
#[derive(Default)]
struct Charstrings {
    data: Vec<u8>,
    names: Vec<u8>,
    index: Vec<CharstringEntry>,
    /// The first glyph of each name.
    glyphs_by_name: FxHashMap<Vec<u8>, u32>,
}

impl Charstrings {
    fn get(&self, index: u32) -> Option<&[u8]> {
        self.data.get(self.index.get(index as usize)?.data.clone())
    }

    fn name(&self, index: u32) -> Option<&str> {
        let name = self
            .names
            .get(self.index.get(index as usize)?.name.clone())?;
        std::str::from_utf8(name).ok()
    }

    fn index_for_name(&self, name: &str) -> Option<u32> {
        self.glyphs_by_name.get(name.as_bytes()).copied()
    }

    fn push(&mut self, name: &[u8], data: &[u8], len_iv: i64) {
        let start = self.data.len();
        if len_iv >= 0 {
            // Encrypted, after `len_iv` random bytes.
            self.data
                .extend(decrypt(data.iter().copied(), CHARSTRING_SEED).skip(len_iv as usize));
        } else {
            self.data.extend_from_slice(data);
        }
        let end = self.data.len();
        let name_start = self.names.len();
        self.names.extend_from_slice(name);
        self.index.push(CharstringEntry {
            name: name_start..self.names.len(),
            data: start..end,
        });
    }

    /// Indexes the names once the glyph order is final.
    fn index_names(&mut self) {
        self.glyphs_by_name.clear();
        for (glyph, entry) in self.index.iter().enumerate().rev() {
            if let Some(name) = self.names.get(entry.name.clone()) {
                self.glyphs_by_name.insert(name.to_vec(), glyph as u32);
            }
        }
    }
}

/// The `.notdef` glyph that FreeType adds to fonts without one:
/// `0 333 hsbw endchar`.
const NOTDEF_GLYPH: &[u8] = &[0x8B, 0xF7, 0xE1, 0x0D, 0x0E];
