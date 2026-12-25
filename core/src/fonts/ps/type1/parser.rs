//! Reads the PostScript of a font program.

use super::dicts::decrypt;
use super::numbers::{decode_fixed, int_token};
use super::{CHARSTRING_SEED, Charstrings, NOTDEF_GLYPH, RawEncoding, Subrs};
use crate::fonts::ps::GlyphId;
use crate::fonts::ps::encoding::PredefinedEncoding;
use crate::fonts::ps::fixed::{Fixed, Matrix};
use crate::fonts::ps::transform::{self, ScaledFontMatrix};

pub(super) fn is_whitespace(c: u8) -> bool {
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
pub(super) enum Token<'a> {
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

#[derive(Clone)]
pub(super) struct Parser<'a> {
    pub(super) data: &'a [u8],
    pub(super) pos: usize,
}

impl<'a> Parser<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The next token, as FreeType's `ps_parser_skip_PS_token` reads it.
    pub(super) fn next(&mut self) -> Option<Token<'a>> {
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

    pub(super) fn read_int(&mut self) -> Option<i64> {
        match self.next()? {
            Token::Int(n) => Some(n),
            _ => None,
        }
    }

    /// Consumes a token; whether it is a name or string in UTF-8, which
    /// FreeType accepts as a string.
    pub(super) fn read_string(&mut self) -> Option<&'a str> {
        match self.next()? {
            Token::Name(bytes) | Token::LitString(bytes) => std::str::from_utf8(bytes).ok(),
            _ => None,
        }
    }

    /// Reads a FontMatrix, scaled so that the usual 0.001 reads as 1, with
    /// the units per em it implies.
    pub(super) fn read_font_matrix(&mut self) -> Option<ScaledFontMatrix> {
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
    pub(super) fn read_subrs(&mut self, len_iv: i64) -> Option<Subrs> {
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
    pub(super) fn read_charstrings(&mut self, len_iv: i64) -> Option<Charstrings> {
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
    pub(super) fn read_font_bbox(&mut self) -> Option<()> {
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

    pub(super) fn read_weight_vector(&mut self) -> Option<Vec<Fixed>> {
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
    pub(super) fn read_encoding(&mut self, charstrings: &Charstrings) -> Option<RawEncoding> {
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
