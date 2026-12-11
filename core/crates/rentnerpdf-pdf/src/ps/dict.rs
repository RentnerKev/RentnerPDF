//! CFF DICT parsing, following read-fonts' `dict::entries`.
//!
//! Every operator is parsed so that it takes its operands off the stack as
//! read-fonts does; only the entries the font reader uses keep their values.

use std::ops::Range;

use super::Error;
use super::blend::BlendState;
use super::cursor::Cursor;
use super::fixed::Fixed;
use super::num::{self, Bcd};
use super::stack::{Number, Stack};
use super::transform::ScaledFontMatrix;

/// A DICT operator.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Operator {
    /// An operator whose operand is an SID or an integer.
    Integer(IntegerOperator),
    /// An operator whose operand is a number, converted to fixed-point.
    Fixed(FixedOperator),
    /// An operator with delta-encoded operands (blue values, stem snaps).
    Delta,
    FontBbox,
    PrivateDictRange,
    Ros,
    FontMatrix,
    BlueScale,
    /// `XUID` and `BaseFontBlend`, which read-fonts ignores.
    Ignored,
    /// `vsindex` (CFF2).
    VariationStoreIndex,
    /// `blend` (CFF2).
    Blend,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum IntegerOperator {
    CharstringsOffset,
    Charset,
    Encoding,
    FdArrayOffset,
    FdSelectOffset,
    SubrsOffset,
    VariationStoreOffset,
    Other,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum FixedOperator {
    DefaultWidthX,
    NominalWidthX,
    Other,
}

impl Operator {
    fn from_opcode(opcode: u8) -> Option<Self> {
        use IntegerOperator as I;
        Some(match opcode {
            // version, Notice, FullName, FamilyName, Weight, UniqueID.
            0..=4 | 13 => Self::Integer(I::Other),
            24 => Self::Integer(I::VariationStoreOffset),
            5 => Self::FontBbox,
            14 => Self::Ignored,
            15 => Self::Integer(I::Charset),
            16 => Self::Integer(I::Encoding),
            17 => Self::Integer(I::CharstringsOffset),
            18 => Self::PrivateDictRange,
            // BlueValues, OtherBlues, FamilyBlues, FamilyOtherBlues.
            6..=9 => Self::Delta,
            // StdHW, StdVW.
            10 | 11 => Self::Fixed(FixedOperator::Other),
            19 => Self::Integer(I::SubrsOffset),
            20 => Self::Fixed(FixedOperator::DefaultWidthX),
            21 => Self::Fixed(FixedOperator::NominalWidthX),
            22 => Self::VariationStoreIndex,
            23 => Self::Blend,
            _ => return None,
        })
    }

    fn from_escaped_opcode(opcode: u8) -> Option<Self> {
        use IntegerOperator as I;
        Some(match opcode {
            // Copyright, isFixedPitch, PaintType, CharstringType,
            // SyntheticBase, PostScript, BaseFontName, CIDFontType,
            // CIDCount, UIDBase, FontName, ForceBold, LanguageGroup,
            // initialRandomSeed.
            0 | 1 | 5 | 6 | 20 | 21 | 22 | 33 | 34 | 35 | 38 | 14 | 17 | 19 => {
                Self::Integer(I::Other)
            }
            // ItalicAngle, UnderlinePosition, UnderlineThickness,
            // StrokeWidth, CIDFontVersion, CIDFontRevision, BlueShift,
            // BlueFuzz, ExpansionFactor.
            2 | 3 | 4 | 8 | 31 | 32 | 10 | 11 | 18 => Self::Fixed(FixedOperator::Other),
            7 => Self::FontMatrix,
            23 => Self::Ignored,
            30 => Self::Ros,
            36 => Self::Integer(I::FdArrayOffset),
            37 => Self::Integer(I::FdSelectOffset),
            9 => Self::BlueScale,
            // StemSnapH, StemSnapV.
            12 | 13 => Self::Delta,
            _ => return None,
        })
    }
}

/// An operator or an operand.
enum Token {
    Operator(Operator),
    /// A number; the parts of a real number, which some operators read again.
    Operand(Number, Option<Bcd>),
    /// An unknown operator, which is skipped.
    Unknown,
}

fn parse_token(cursor: &mut Cursor<'_>) -> Result<Token, Error> {
    const ESCAPE: u8 = 12;
    let b0 = cursor.read::<u8>()?;
    Ok(if b0 == ESCAPE {
        let b1 = cursor.read::<u8>()?;
        Operator::from_escaped_opcode(b1).map_or(Token::Unknown, Token::Operator)
    } else {
        match b0 {
            28 | 29 | 32..=254 => Token::Operand(num::parse_int(cursor, b0)?.into(), None),
            30 => {
                let bcd = Bcd::parse(cursor)?;
                Token::Operand(bcd.value(false).into(), Some(bcd))
            }
            _ => Operator::from_opcode(b0).map_or(Token::Unknown, Token::Operator),
        }
    })
}

/// A DICT entry that the font reader uses.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Entry {
    CharstringsOffset(usize),
    Charset(usize),
    Encoding(usize),
    FdArrayOffset(usize),
    FdSelectOffset(usize),
    SubrsOffset(usize),
    PrivateDictRange(Range<usize>),
    FontMatrix(ScaledFontMatrix),
    Ros,
    DefaultWidthX(Fixed),
    NominalWidthX(Fixed),
    VariationStoreOffset(usize),
    VariationStoreIndex(u16),
    /// Any other entry.
    Other,
}

/// The entries of a DICT, each with its operands, or the error that parsing
/// one gave. Iteration goes on after an error, as read-fonts' does.
pub(crate) struct Entries<'a> {
    data: &'a [u8],
    cursor: Cursor<'a>,
    stack: Stack,
    last_bcd: Option<Bcd>,
    blend: Option<BlendState<'a>>,
    /// The position after the last entry, where a FontMatrix is read again.
    entry_position: usize,
}

pub(crate) fn entries(data: &[u8]) -> Entries<'_> {
    entries_with_blend(data, None)
}

pub(super) fn entries_with_blend<'a>(data: &'a [u8], blend: Option<BlendState<'a>>) -> Entries<'a> {
    Entries {
        data,
        cursor: Cursor::new(data),
        stack: Stack::new(),
        last_bcd: None,
        blend,
        entry_position: 0,
    }
}

impl Iterator for Entries<'_> {
    type Item = Result<Entry, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.cursor.remaining_bytes() == 0 {
                return None;
            }
            let operator = match parse_token(&mut self.cursor) {
                Ok(Token::Operand(number, bcd)) => {
                    self.last_bcd = bcd;
                    match self.stack.push(number) {
                        Ok(()) => continue,
                        Err(error) => return Some(Err(error)),
                    }
                }
                Ok(Token::Operator(operator)) => operator,
                // FreeType clears the stack after unknown operators of buggy fonts.
                Ok(Token::Unknown) => {
                    self.stack.clear();
                    continue;
                }
                Err(error) => return Some(Err(error)),
            };
            match operator {
                Operator::VariationStoreIndex => {
                    let Some(blend) = &mut self.blend else {
                        return Some(Err(Error::MissingBlendState));
                    };
                    if let Err(error) = self
                        .stack
                        .get_i32(0)
                        .and_then(|index| blend.select(index as u16))
                    {
                        return Some(Err(error));
                    }
                }
                Operator::Blend => {
                    let Some(blend) = &self.blend else {
                        return Some(Err(Error::MissingBlendState));
                    };
                    if let Err(error) = self.stack.apply_blend(blend) {
                        return Some(Err(error));
                    }
                    continue;
                }
                Operator::BlueScale => {
                    // FreeType reads a real BlueScale scaled by 1000 for precision.
                    if let Some(bcd) = self.last_bcd.take() {
                        self.stack.pop_fixed();
                        self.stack.push(bcd.value(true)).ok()?;
                    }
                }
                Operator::FontMatrix => {
                    // FreeType reads the matrix again with dynamic scaling,
                    // from the end of the last entry.
                    self.stack.clear();
                    self.last_bcd = None;
                    let mut cursor = Cursor::new(self.data);
                    cursor.advance_by(self.entry_position);
                    match ScaledFontMatrix::parse(&mut cursor) {
                        Some(matrix) => return Some(Ok(Entry::FontMatrix(matrix))),
                        None => continue,
                    }
                }
                _ => {}
            }
            self.last_bcd = None;
            let entry = parse_entry(operator, &mut self.stack);
            self.stack.clear();
            self.entry_position = self.cursor.position().unwrap_or_default();
            return Some(entry);
        }
    }
}

fn parse_entry(operator: Operator, stack: &mut Stack) -> Result<Entry, Error> {
    Ok(match operator {
        Operator::Integer(operator) => {
            let value = stack.pop_i32()? as usize;
            match operator {
                IntegerOperator::CharstringsOffset => Entry::CharstringsOffset(value),
                IntegerOperator::Charset => Entry::Charset(value),
                IntegerOperator::Encoding => Entry::Encoding(value),
                IntegerOperator::FdArrayOffset => Entry::FdArrayOffset(value),
                IntegerOperator::FdSelectOffset => Entry::FdSelectOffset(value),
                IntegerOperator::SubrsOffset => Entry::SubrsOffset(value),
                IntegerOperator::VariationStoreOffset => Entry::VariationStoreOffset(value),
                IntegerOperator::Other => Entry::Other,
            }
        }
        Operator::Fixed(operator) => {
            let value = stack.pop_fixed();
            match operator {
                FixedOperator::DefaultWidthX => Entry::DefaultWidthX(value),
                FixedOperator::NominalWidthX => Entry::NominalWidthX(value),
                FixedOperator::Other => Entry::Other,
            }
        }
        Operator::BlueScale => {
            stack.pop_fixed();
            Entry::Other
        }
        Operator::Delta => {
            stack.apply_delta_prefix_sum();
            Entry::Other
        }
        Operator::PrivateDictRange => {
            let len = stack.get_i32(0)? as usize;
            let start = stack.get_i32(1)? as usize;
            let end = start.checked_add(len).ok_or(Error::OutOfBounds)?;
            Entry::PrivateDictRange(start..end)
        }
        Operator::Ros => {
            stack.get_i32(0)?;
            stack.get_i32(1)?;
            Entry::Ros
        }
        Operator::FontBbox | Operator::Ignored => Entry::Other,
        // Handled by the iterator.
        Operator::VariationStoreIndex => Entry::VariationStoreIndex(stack.pop_i32()? as u16),
        Operator::FontMatrix | Operator::Blend => Entry::Other,
    })
}
