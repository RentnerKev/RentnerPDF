//! Type 1 fonts in PFA or PFB form, read as read-fonts' `Type1Font` reads
//! them after FreeType's `t1load.c`.
//!
//! Unlike read-fonts, the tokenizer looks ahead without recursion and
//! procedures nest without recursion, so long runs of numbers and deeply
//! nested braces cannot overflow the stack.

use std::ops::Range;

use super::charstring::{self, Context};
use super::encoding::PredefinedEncoding;
use super::fixed::{Fixed, Matrix};
use super::transform::{self, ScaledFontMatrix, Transform};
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

/// The base dictionary and the decrypted private dictionary of a font.
struct RawDicts<'a> {
    base: &'a [u8],
    private: Vec<u8>,
}

const PFB_TEXT_SEGMENT: u16 = 0x8001;
const PFB_BINARY_SEGMENT: u16 = 0x8002;
/// The key of the eexec encryption.
const EEXEC_SEED: u32 = 55665;
/// The key of the charstring encryption.
const CHARSTRING_SEED: u32 = 4330;

impl<'a> RawDicts<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        if let Some((PFB_TEXT_SEGMENT, base_size)) = pfb_segment_header(data, 0) {
            let data = data.get(6..)?;
            verify_header(data)?;
            let (base, encrypted) = data.split_at_checked(base_size as usize)?;
            // The private dictionary is in the binary segments that follow;
            // the first four decrypted bytes are random.
            let private = decrypt(
                pfb_binary_segments(encrypted).flat_map(|segment| segment.iter().copied()),
                EEXEC_SEED,
            )
            .skip(4)
            .collect();
            Some(Self { base, private })
        } else {
            verify_header(data)?;
            let start = find_eexec_data(data)?;
            let (base, encrypted) = data.split_at_checked(start)?;
            let is_hex = encrypted
                .get(..4)
                .is_some_and(|bytes| bytes.iter().all(u8::is_ascii_hexdigit));
            let private = if is_hex {
                decrypt(decode_hex(encrypted.iter().copied()), EEXEC_SEED)
                    .skip(4)
                    .collect()
            } else {
                decrypt(encrypted.iter().copied(), EEXEC_SEED)
                    .skip(4)
                    .collect()
            };
            Some(Self { base, private })
        }
    }
}

fn verify_header(data: &[u8]) -> Option<()> {
    (data.starts_with(b"%!PS-AdobeFont") || data.starts_with(b"%!FontType")).then_some(())
}

/// The tag and size of the PFB segment at `start`.
fn pfb_segment_header(data: &[u8], start: usize) -> Option<(u16, u32)> {
    let header = data.get(start..start.checked_add(6)?)?;
    let tag = u16::from_be_bytes([*header.first()?, *header.get(1)?]);
    if matches!(tag, PFB_BINARY_SEGMENT | PFB_TEXT_SEGMENT) {
        let size = u32::from_le_bytes(header.get(2..6)?.try_into().ok()?);
        Some((tag, size))
    } else {
        None
    }
}

/// The consecutive binary segments at the start of `data`.
fn pfb_binary_segments(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut pos = 0usize;
    std::iter::from_fn(move || {
        let (tag, len) = pfb_segment_header(data, pos)?;
        if tag != PFB_BINARY_SEGMENT {
            return None;
        }
        let start = pos + 6;
        let end = start.checked_add(len as usize)?;
        let segment = data.get(start..end)?;
        pos = end;
        Some(segment)
    })
}

/// The position of the encrypted data after the `eexec` token, after the
/// whitespace that FreeType skips.
fn find_eexec_data(data: &[u8]) -> Option<usize> {
    // Tokens, so that "eexec" in a comment or string does not count.
    let mut parser = Parser::new(data);
    while let Some(token) = parser.next() {
        if token != Token::Raw(b"eexec") {
            continue;
        }
        let mut start = parser.pos;
        let mut linefeed_pos = None;
        while let Some(&byte) = data.get(start) {
            match byte {
                b' ' | b'\t' => {}
                b'\n' => linefeed_pos = Some(start),
                b'\r' => {
                    // Stop at a \r after a \n, or one that no \n follows.
                    let linefeed = *linefeed_pos.get_or_insert_with(|| {
                        data.get(start..)
                            .and_then(|rest| rest.iter().position(|&b| b == b'\n'))
                            .map_or(0, |pos| pos + start)
                    });
                    if linefeed < start {
                        break;
                    }
                }
                _ => break,
            }
            start += 1;
        }
        // The encrypted data must not be empty.
        if start == data.len() {
            return None;
        }
        return Some(start);
    }
    None
}

/// Decodes hexadecimal data, skipping whitespace, as FreeType's
/// `PS_Conv_ASCIIHexDecode`.
fn decode_hex(mut bytes: impl Iterator<Item = u8>) -> impl Iterator<Item = u8> {
    let mut pad = 0x1_u32;
    std::iter::from_fn(move || {
        for c in bytes.by_ref() {
            if is_whitespace(c) {
                continue;
            }
            // Digits of radix 36, as FreeType converts them; only the hex
            // digits pass.
            let digit = match c {
                b'0'..=b'9' => u32::from(c - b'0'),
                b'a'..=b'z' => u32::from(c - b'a') + 10,
                b'A'..=b'Z' => u32::from(c - b'A') + 10,
                _ => break,
            };
            if digit >= 16 {
                break;
            }
            pad = (pad << 4) | digit;
            if pad & 0x100 != 0 {
                let byte = pad as u8;
                pad = 0x1;
                return Some(byte);
            }
        }
        if pad != 0x1 {
            let byte = (pad << 4) as u8;
            pad = 0x1;
            return Some(byte);
        }
        None
    })
}

/// Decrypts eexec or charstring data.
fn decrypt(bytes: impl Iterator<Item = u8>, mut seed: u32) -> impl Iterator<Item = u8> {
    bytes.map(move |byte| {
        let byte = u32::from(byte);
        let plain = byte ^ (seed >> 8);
        seed = byte
            .wrapping_add(seed)
            .wrapping_mul(52845)
            .wrapping_add(22719)
            & 0xFFFF;
        plain as u8
    })
}

fn is_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\n' | b'\r' | b'\t' | b'\0' | 0x0C)
}

/// Characters that always end a token.
fn is_special(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn is_special_or_whitespace(c: u8) -> bool {
    is_special(c) || is_whitespace(c)
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Token<'a> {
    Int(i64),
    /// A string in parentheses.
    LitString(&'a [u8]),
    /// A string in angle brackets.
    HexString(&'a [u8]),
    /// A procedure in braces.
    Proc(&'a [u8]),
    /// The data after `<length> RD` or `<length> -|`.
    Binary(&'a [u8]),
    /// A name after a slash.
    Name(&'a [u8]),
    /// Any other token: keywords and brackets.
    Raw(&'a [u8]),
}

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

#[derive(Clone)]
struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The next token, as FreeType's `ps_parser_skip_PS_token` reads it.
    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            self.skip_whitespace()?;
            let start = self.pos;
            let c = self.next_byte()?;
            match c {
                b'%' => self.skip_line(),
                b'{' => return self.read_proc(start),
                b'(' => return self.read_lit_string(start),
                b'<' => {
                    // `<<` is ignored.
                    if self.peek_byte() == Some(b'<') {
                        self.pos += 1;
                        continue;
                    }
                    return self.read_hex_string(start);
                }
                // A single `>` ends a hex string; `>>` is ignored.
                b'>' => {
                    if self.next_byte()? != b'>' {
                        return None;
                    }
                }
                b'/' => {
                    if let Some(c) = self.peek_byte() {
                        if is_special_or_whitespace(c) {
                            if !is_special(c) {
                                self.pos += 1;
                            }
                            return Some(Token::Name(&[]));
                        }
                        let count = self.skip_until(is_special_or_whitespace);
                        return self.data.get(start + 1..start + count).map(Token::Name);
                    }
                }
                b'[' | b']' => return self.data.get(start..start + 1).map(Token::Raw),
                _ => {
                    let count = self.skip_until(is_special_or_whitespace);
                    let content = self.data.get(start..start + count)?;
                    if let Some(int) = int_token(c, content) {
                        // `<length> RD <data>` (or `-|`) is binary data in
                        // Type 1, as FreeType reads it.
                        if self.peek_is_binary_marker() {
                            self.next();
                            // One space after the marker.
                            self.pos += 1;
                            return self.read_bytes(int as usize).map(Token::Binary);
                        }
                        return Some(Token::Int(int));
                    }
                    return Some(Token::Raw(content));
                }
            }
        }
    }

    /// The content of the next token if it is a raw token, which is all
    /// that the look-ahead of `next` and `accept` compares; this needs no
    /// recursion into numbers and procedures.
    fn peek_raw(&self) -> Option<&'a [u8]> {
        let mut parser = self.clone();
        loop {
            parser.skip_whitespace()?;
            let start = parser.pos;
            match parser.next_byte()? {
                b'%' => parser.skip_line(),
                b'<' if parser.peek_byte() == Some(b'<') => parser.pos += 1,
                b'>' if parser.next_byte()? == b'>' => {}
                // A name, unless at the end of the data.
                b'/' if parser.peek_byte().is_none() => {}
                b'[' | b']' => return parser.data.get(start..start + 1),
                // A procedure, string, name or failure.
                b'{' | b'(' | b'<' | b'>' | b'/' => return None,
                c => {
                    let count = parser.skip_until(is_special_or_whitespace);
                    let content = parser.data.get(start..start + count)?;
                    return int_token(c, content).is_none().then_some(content);
                }
            }
        }
    }

    fn peek_is_binary_marker(&self) -> bool {
        matches!(self.peek_raw(), Some(b"RD" | b"-|"))
    }

    /// Consumes the next token if it is the raw token `raw`.
    fn accept(&mut self, raw: &[u8]) -> bool {
        if self.peek_raw() == Some(raw) {
            self.next();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: Token<'_>) -> Option<()> {
        (self.next()? == token).then_some(())
    }

    fn next_byte(&mut self) -> Option<u8> {
        let byte = self.peek_byte()?;
        self.pos += 1;
        Some(byte)
    }

    fn peek_byte(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let content = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(content)
    }

    fn skip_whitespace(&mut self) -> Option<()> {
        while is_whitespace(*self.data.get(self.pos)?) {
            self.pos += 1;
        }
        Some(())
    }

    fn skip_line(&mut self) {
        while let Some(c) = self.next_byte() {
            if c == b'\n' || c == b'\r' {
                break;
            }
        }
    }

    /// Skips to the next byte that `stop` accepts; returns the number of
    /// bytes skipped plus one.
    fn skip_until(&mut self, stop: impl Fn(u8) -> bool) -> usize {
        let mut count = 0;
        while let Some(byte) = self.peek_byte() {
            if stop(byte) {
                break;
            }
            self.pos += 1;
            count += 1;
        }
        count + 1
    }

    /// Reads a procedure after its `{`. As read-fonts does, each step
    /// consumes a byte and then a token, so nested procedures are tokens;
    /// they nest here by count instead of by recursion.
    fn read_proc(&mut self, start: usize) -> Option<Token<'a>> {
        let mut depth = 1usize;
        loop {
            if self.next_byte()? == b'}' {
                depth -= 1;
                if depth == 0 {
                    return Some(Token::Proc(self.data.get(start + 1..self.pos - 1)?));
                }
                // A nested procedure ended: the token of the enclosing step.
                self.skip_whitespace();
                continue;
            }
            if self.next_or_open_proc()? {
                // The nested procedure's steps start right after its `{`.
                depth += 1;
            } else {
                self.skip_whitespace();
            }
        }
    }

    /// Consumes the next token as `next` does, but stops after the `{` of a
    /// procedure; returns whether it did.
    fn next_or_open_proc(&mut self) -> Option<bool> {
        let mut probe = self.clone();
        probe.skip_whitespace()?;
        let mut lookahead = probe.clone();
        // Comments, `<<` and `>>` before the token are skipped as `next`
        // skips them.
        loop {
            match lookahead.next_byte()? {
                b'{' => {
                    self.pos = lookahead.pos;
                    return Some(true);
                }
                b'%' => {
                    lookahead.skip_line();
                    lookahead.skip_whitespace()?;
                }
                b'<' if lookahead.peek_byte() == Some(b'<') => {
                    lookahead.pos += 1;
                    lookahead.skip_whitespace()?;
                }
                b'>' => {
                    if lookahead.next_byte()? != b'>' {
                        // `next` fails here.
                        return None;
                    }
                    lookahead.skip_whitespace()?;
                }
                b'/' if lookahead.peek_byte().is_none() => {
                    lookahead.skip_whitespace()?;
                }
                _ => break,
            }
        }
        self.next()?;
        Some(false)
    }

    fn read_lit_string(&mut self, start: usize) -> Option<Token<'a>> {
        let mut depth = 1;
        while let Some(c) = self.next_byte() {
            match c {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                // Escaped parentheses do not nest.
                b'\\' => {
                    self.next_byte()?;
                }
                _ => {}
            }
        }
        if depth != 0 {
            return None;
        }
        let end = self.pos;
        self.pos += 1;
        self.data.get(start + 1..end - 1).map(Token::LitString)
    }

    fn read_hex_string(&mut self, start: usize) -> Option<Token<'a>> {
        while let Some(c) = self.next_byte() {
            if !is_whitespace(c) && !c.is_ascii_hexdigit() {
                break;
            }
        }
        let end = self.pos;
        if self.data.get(end - 1) != Some(&b'>') {
            return None;
        }
        self.data.get(start + 1..end - 1).map(Token::HexString)
    }

    fn read_int(&mut self) -> Option<i64> {
        match self.next()? {
            Token::Int(n) => Some(n),
            _ => None,
        }
    }

    /// Consumes a token; whether it is a name or string in UTF-8, which
    /// FreeType accepts as a string.
    fn read_string(&mut self) -> Option<&'a str> {
        match self.next()? {
            Token::Name(bytes) | Token::LitString(bytes) => std::str::from_utf8(bytes).ok(),
            _ => None,
        }
    }

    /// Reads a FontMatrix, scaled so that the usual 0.001 reads as 1, with
    /// the units per em it implies.
    fn read_font_matrix(&mut self) -> Option<ScaledFontMatrix> {
        let mut components = [Fixed::ZERO; 6];
        // FreeType accepts `[` or `{`, but a `{` starts a procedure here.
        if !self.accept(b"[") {
            self.expect(Token::Raw(b"{"))?;
        }
        for component in &mut components {
            *component = match self.next()? {
                Token::Int(int) => Fixed::from_i32((int as i32).checked_mul(1000)?),
                Token::Raw(bytes) => decode_fixed(bytes, 3)?,
                _ => return None,
            };
        }
        // FreeType skips the closing delimiter without checking it.
        self.next()?;
        let temp_scale = components[3].abs();
        if temp_scale == Fixed::ZERO {
            return None;
        }
        let mut upem = 1000;
        if temp_scale != Fixed::ONE {
            upem = (Fixed::from_bits(1000) / temp_scale).to_bits();
            for index in [0, 1, 2, 4, 5] {
                components[index] /= temp_scale;
            }
            components[3] = if components[3] < Fixed::ZERO {
                -Fixed::ONE
            } else {
                Fixed::ONE
            };
        }
        // The offsets are integer font units.
        for offset in &mut components[4..] {
            *offset = Fixed::from_bits(offset.to_bits() >> 16);
        }
        let matrix = Matrix {
            elements: components,
        };
        if transform::is_degenerate(&matrix) {
            return None;
        }
        Some(ScaledFontMatrix {
            matrix,
            scale: upem,
        })
    }

    /// Reads the subroutines: `<count> array` and `dup <n> <binary> NP`.
    fn read_subrs(&mut self, len_iv: i64) -> Option<Subrs> {
        let mut subrs = Subrs::default();
        match self.next()? {
            // An empty array.
            Token::Raw(b"[") => {
                self.expect(Token::Raw(b"]"))?;
                return Some(subrs);
            }
            Token::Int(n) => {
                usize::try_from(n).ok()?;
            }
            _ => return None,
        }
        self.expect(Token::Raw(b"array"))?;
        let mut is_dense = true;
        while self.accept(b"dup") {
            let (Token::Int(n), Token::Binary(data)) = (self.next()?, self.next()?) else {
                return None;
            };
            // `NP`, `|` or `noaccess put`; FreeType skips a token.
            self.next();
            self.accept(b"put");
            let number = u32::try_from(n).ok()?;
            if number as usize != subrs.index.len() {
                is_dense = false;
            }
            let start = subrs.data.len();
            if len_iv >= 0 {
                subrs
                    .data
                    .extend(decrypt(data.iter().copied(), CHARSTRING_SEED).skip(len_iv as usize));
            } else {
                subrs.data.extend_from_slice(data);
            }
            subrs.index.push((number, start..subrs.data.len()));
        }
        if !is_dense {
            subrs.index.sort_unstable_by_key(|(number, ..)| *number);
        }
        subrs.is_dense = is_dense;
        Some(subrs)
    }

    /// Reads the charstrings: `<count>` and `/<name> <binary> ND` up to
    /// `end` or `def`. Glyph 0 becomes `.notdef`.
    fn read_charstrings(&mut self, len_iv: i64) -> Option<Charstrings> {
        let mut charstrings = Charstrings::default();
        match self.next()? {
            Token::Int(n) => {
                usize::try_from(n).ok()?;
            }
            _ => return None,
        }
        let mut notdef = None;
        while let Some(token) = self.next() {
            let name = match token {
                // FreeType's checks for malformed fonts: `end` and `def`
                // count only before a delimiter, and `def` only after a
                // charstring.
                Token::Raw(b"end") => {
                    if self.peek_byte().is_some_and(is_special_or_whitespace) {
                        break;
                    }
                    continue;
                }
                Token::Raw(b"def") => {
                    if self.peek_byte().is_some_and(is_special_or_whitespace)
                        && !charstrings.index.is_empty()
                    {
                        break;
                    }
                    continue;
                }
                Token::Name(name) => name,
                _ => continue,
            };
            if name == b".notdef" {
                notdef = Some(charstrings.index.len());
            }
            let Token::Binary(data) = self.next()? else {
                return None;
            };
            charstrings.push(name, data, len_iv);
        }
        match notdef {
            Some(0) => {}
            // .notdef moves to glyph 0.
            Some(index) => charstrings.index.swap(0, index),
            // FreeType adds one.
            None => {
                let index = charstrings.index.len();
                charstrings.push(b".notdef", NOTDEF_GLYPH, -1);
                charstrings.index.swap(0, index);
            }
        }
        charstrings.index_names();
        Some(charstrings)
    }

    /// Consumes a FontBBox, which the font reader does not keep; `None`
    /// where read-fonts stops reading it.
    fn read_font_bbox(&mut self) -> Option<()> {
        let mut proc_parser;
        let parser = if self.accept(b"[") {
            self
        } else if let Token::Proc(proc) = self.next()? {
            proc_parser = Parser::new(proc);
            &mut proc_parser
        } else {
            return None;
        };
        for _ in 0..4 {
            match parser.next()? {
                Token::Int(_) => {}
                Token::Raw(bytes) => {
                    decode_fixed(bytes, 0)?;
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn read_weight_vector(&mut self) -> Option<Vec<Fixed>> {
        self.accept(b"[");
        let mut weights = Vec::new();
        while let Some(token) = self.next() {
            match token {
                Token::Raw(b"]") => break,
                Token::Int(value) => weights.push(Fixed::from_i32(value as i32)),
                Token::Raw(raw) => weights.push(decode_fixed(raw, 0)?),
                _ => return None,
            }
        }
        Some(weights)
    }

    /// Reads an encoding: a predefined one by name, an array of 256 names,
    /// or `<count> array` with `dup <code> /<name> put`.
    fn read_encoding(&mut self, charstrings: &Charstrings) -> Option<RawEncoding> {
        let set = |map: &mut Vec<GlyphId>, code: i64, name: &str| {
            if let Some((slot, glyph)) = map
                .get_mut(code as usize)
                .zip(charstrings.index_for_name(name))
            {
                *slot = GlyphId::new(glyph);
            }
        };
        match self.next()? {
            Token::Raw(b"[") => {
                let mut map = vec![GlyphId::new(0); 256];
                // A failure keeps the names read so far.
                self.read_dense_encoding(|code, name| set(&mut map, code, name));
                Some(RawEncoding::Custom(map))
            }
            Token::Int(count) => {
                // At most 256 codes.
                let mut map = vec![GlyphId::new(0); count.clamp(0, 256) as usize];
                self.read_sparse_encoding(|code, name| set(&mut map, code, name));
                Some(RawEncoding::Custom(map))
            }
            Token::Raw(b"StandardEncoding") => {
                Some(RawEncoding::Predefined(PredefinedEncoding::Standard))
            }
            Token::Raw(b"ExpertEncoding") => {
                Some(RawEncoding::Predefined(PredefinedEncoding::Expert))
            }
            Token::Raw(b"ISOLatin1Encoding") => {
                Some(RawEncoding::Predefined(PredefinedEncoding::IsoLatin1))
            }
            _ => None,
        }
    }

    /// Reads `/<name>` entries, whose index is the code, up to `]`.
    fn read_dense_encoding(&mut self, mut f: impl FnMut(i64, &str)) -> Option<()> {
        self.accept(b"[");
        let mut code = 0;
        while let Some(token) = self.next() {
            match token {
                Token::Raw(b"]") => break,
                Token::Name(name) => {
                    let this_code = code;
                    code += 1;
                    if let Ok(name) = std::str::from_utf8(name) {
                        f(this_code, name);
                    }
                }
                // FreeType fails without a literal name.
                _ => return None,
            }
        }
        Some(())
    }

    /// Reads `<code> /<name>` pairs up to `def`.
    fn read_sparse_encoding(&mut self, mut f: impl FnMut(i64, &str)) {
        while let Some(token) = self.next() {
            match token {
                Token::Raw(b"def") => break,
                Token::Int(code) => {
                    let Some(Token::Name(name)) = self.next() else {
                        continue;
                    };
                    if let Ok(name) = std::str::from_utf8(name) {
                        f(code, name);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The value of a token that starts with `c` and reads as an integer.
fn int_token(c: u8, content: &[u8]) -> Option<i64> {
    // Fractions are left to `decode_fixed`, for their precision.
    if (c.is_ascii_digit() || c == b'-') && !content.contains(&b'.') {
        decode_int(content)
    } else {
        None
    }
}

/// Decodes an integer, optionally with a radix as in `8#40`, as FreeType's
/// `PS_Conv_ToInt` and read-fonts read it.
fn decode_int(bytes: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(bytes).ok()?;
    if let Some(hash) = s.find('#')
        && (hash == 1 || hash == 2)
    {
        let radix = s
            .get(..hash)?
            .parse::<u32>()
            .ok()
            .filter(|radix| (2..=36).contains(radix))?;
        return i64::from_str_radix(s.get(hash + 1..)?, radix).ok();
    }
    s.parse::<i64>().ok()
}

/// Decodes the integer of digits and minus signs at `start`; returns it and
/// the position after it.
fn decode_int_prefix(bytes: &[u8], start: usize) -> Option<(i64, usize)> {
    let tail = bytes.get(start..)?;
    let end = tail
        .iter()
        .position(|&c| c != b'-' && !c.is_ascii_digit())
        .unwrap_or(tail.len());
    let int = decode_int(tail.get(..end)?)?;
    Some((int, start + end))
}

/// Decodes a real number scaled by `10^power_ten`, as FreeType's
/// `PS_Conv_ToFixed`.
fn decode_fixed(bytes: &[u8], mut power_ten: i32) -> Option<Fixed> {
    const LIMIT: i32 = 0xCCC_CCCC;
    let mut index = 0;
    let first = *bytes.get(index)?;
    let sign = if first == b'-' || first == b'+' {
        index += 1;
        if first == b'-' { -1 } else { 1 }
    } else {
        1
    };
    let overflow = Some(Fixed::from_bits(0x7FFF_FFFF * sign));
    let mut integral = 0i32;
    if *bytes.get(index)? != b'.' {
        let (int, end) = decode_int_prefix(bytes, index)?;
        if int > 0x7FFF {
            return overflow;
        }
        integral = (int << 16) as i32;
        index = end;
    }
    let mut decimal = 0i32;
    let mut divider = 1i32;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        while let Some(&byte) = bytes.get(index) {
            if !byte.is_ascii_digit() {
                break;
            }
            let digit = i32::from(byte - b'0');
            if divider < LIMIT && decimal < LIMIT {
                decimal = decimal * 10 + digit;
                if integral == 0 && power_ten > 0 {
                    power_ten -= 1;
                } else {
                    divider *= 10;
                }
            }
            index += 1;
        }
    }
    if bytes.get(index).map(u8::to_ascii_lowercase) == Some(b'e') {
        index += 1;
        let (exponent, _) = decode_int_prefix(bytes, index)?;
        if exponent > 1000 {
            return overflow;
        } else if exponent < -1000 {
            // Underflow.
            return Some(Fixed::ZERO);
        }
        power_ten = power_ten.checked_add(exponent as i32)?;
    }
    if integral == 0 && decimal == 0 {
        return Some(Fixed::ZERO);
    }
    while power_ten > 0 {
        if integral >= LIMIT {
            return overflow;
        }
        integral = integral.wrapping_mul(10);
        if decimal >= LIMIT {
            if divider == 1 {
                return overflow;
            }
            divider /= 10;
        } else {
            decimal *= 10;
        }
        power_ten -= 1;
    }
    while power_ten < 0 {
        integral /= 10;
        if divider < LIMIT {
            divider *= 10;
        } else {
            decimal /= 10;
        }
        if integral == 0 && decimal == 0 {
            return Some(Fixed::ZERO);
        }
        power_ten += 1;
    }
    if decimal != 0 {
        decimal = (Fixed::from_bits(decimal) / Fixed::from_bits(divider)).to_bits();
        integral = integral.wrapping_add(decimal);
    }
    Some(Fixed::from_bits(integral.wrapping_mul(sign)))
}
