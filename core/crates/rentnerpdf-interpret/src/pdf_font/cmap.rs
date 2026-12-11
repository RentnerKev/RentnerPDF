//! CMaps: the maps from character codes to CIDs (`Encoding` of composite fonts) and to
//! Unicode (`ToUnicode`).
//!
//! Only text CMaps are parsed; the interpreter embeds no predefined CMaps and asks the
//! [`CMapResolverFn`](crate::CMapResolverFn) for those a PDF uses without embedding them.
//! Adapted from `hayro-cmap` 0.1.2 and `hayro-postscript` 0.2.0 (MIT OR Apache-2.0,
//! Copyright (c) The Hayro Authors).

mod metadata;
mod name;
mod parse;
mod postscript;

#[cfg(test)]
mod differential;
#[cfg(test)]
mod tests;

pub(crate) use metadata::Metadata;
pub use metadata::{CharacterCollection, CidFamily, WritingMode};
pub use name::CMapName;

use core::cmp::Ordering;

/// A Unicode value decoded from a CMap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BfString {
    /// A single character.
    Char(char),
    /// A string of several characters, such as a ligature.
    String(String),
}

/// A parsed CMap, with the CMaps it uses through `usecmap`.
#[derive(Debug, Clone)]
pub(crate) struct CMap {
    metadata: Metadata,
    cid_ranges: CidRanges,
    notdef_ranges: CidRanges,
    bf_entries: Vec<BfRange>,
    base: Option<Box<Self>>,
}

impl CMap {
    /// Parse a text CMap, resolving the CMaps it uses (`usecmap`) with `get_cmap`.
    ///
    /// Returns `None` if the CMap is malformed or a CMap it uses cannot be resolved.
    pub(crate) fn parse<'a>(
        data: &[u8],
        get_cmap: impl Fn(CMapName<'_>) -> Option<&'a [u8]>,
    ) -> Option<Self> {
        parse::parse(data, &get_cmap, 0)
    }

    /// The predefined `Identity-H` CMap.
    pub(crate) fn identity_h() -> Self {
        Self::identity(WritingMode::Horizontal)
    }

    /// The predefined `Identity-V` CMap.
    pub(crate) fn identity_v() -> Self {
        Self::identity(WritingMode::Vertical)
    }

    /// Two-byte codes that map to the CID of the same value.
    fn identity(writing_mode: WritingMode) -> Self {
        let mut cid_ranges = CidRanges::default();
        cid_ranges.push(
            2,
            CidRange {
                start: 0,
                end: 0xFFFF,
                cid_start: 0,
            },
        );

        Self {
            metadata: Metadata {
                character_collection: Some(CharacterCollection {
                    family: CidFamily::AdobeIdentity,
                    supplement: 0,
                }),
                writing_mode: Some(writing_mode),
            },
            cid_ranges,
            notdef_ranges: CidRanges::default(),
            bf_entries: Vec::new(),
            base: None,
        }
    }

    /// The metadata this CMap declares; those of the CMaps it uses are not merged in.
    pub(crate) fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// Look up the CID of a character code of `byte_len` bytes.
    ///
    /// CID ranges of the whole `usecmap` chain come first, then its `.notdef` ranges.
    /// Some files map text codes with bf chars instead (`pdfjs_bug920426`), which are tried
    /// last. Codespace ranges are deliberately not checked, matching Acrobat.
    pub(crate) fn lookup_cid_code(&self, code: u32, byte_len: u8) -> Option<u32> {
        for cmap in self.chain() {
            if let Some(range) = find_in_ranges(cmap.cid_ranges.get(byte_len)?, code) {
                return range.cid_start.checked_add(code - range.start);
            }
        }

        for cmap in self.chain() {
            if let Some(range) = find_in_ranges(cmap.notdef_ranges.get(byte_len)?, code) {
                return Some(range.cid_start);
            }
        }

        for cmap in self.chain() {
            if let Some(BfString::Char(c)) = cmap.lookup_own_bf_string(code) {
                return Some(u32::from(c));
            }
        }

        None
    }

    /// Look up the Unicode value of a character code (or, in a `UCS2` CMap, of a CID).
    pub(crate) fn lookup_bf_string(&self, code: u32) -> Option<BfString> {
        match find_in_ranges(&self.bf_entries, code) {
            Some(entry) => entry.lookup(code),
            None => self.base.as_ref()?.lookup_bf_string(code),
        }
    }

    /// Look up a bf string in this CMap only, without the CMaps it uses.
    fn lookup_own_bf_string(&self, code: u32) -> Option<BfString> {
        find_in_ranges(&self.bf_entries, code)?.lookup(code)
    }

    /// This CMap followed by the CMaps it uses.
    fn chain(&self) -> impl Iterator<Item = &Self> {
        core::iter::successors(Some(self), |cmap| cmap.base.as_deref())
    }
}

/// A range of codes with the CID of its first code.
#[derive(Debug, Clone)]
struct CidRange {
    start: u32,
    end: u32,
    cid_start: u32,
}

/// CID ranges by the byte length (1 to 4) of their codes, each sorted by first code.
#[derive(Debug, Clone, Default)]
struct CidRanges {
    by_len: [Vec<CidRange>; 4],
}

impl CidRanges {
    /// Add a range of codes of `byte_len` bytes; other lengths are ignored.
    fn push(&mut self, byte_len: usize, range: CidRange) {
        if let Some(ranges) = byte_len
            .checked_sub(1)
            .and_then(|index| self.by_len.get_mut(index))
        {
            ranges.push(range);
        }
    }

    /// The ranges of codes of `byte_len` bytes; `None` for lengths other than 1 to 4.
    fn get(&self, byte_len: u8) -> Option<&[CidRange]> {
        let index = usize::from(byte_len).checked_sub(1)?;

        self.by_len.get(index).map(Vec::as_slice)
    }

    fn sort(&mut self) {
        for ranges in &mut self.by_len {
            ranges.sort_by_key(|range| range.start);
        }
    }
}

/// A range of codes mapped to UTF-16 strings: the last unit counts up from the
/// destination of the first code.
#[derive(Debug, Clone)]
struct BfRange {
    start: u32,
    end: u32,
    destination: Box<[u16]>,
}

impl BfRange {
    /// The Unicode value of `code`, which lies in this range; `None` if it is not valid
    /// UTF-16 or the last unit would overflow.
    fn lookup(&self, code: u32) -> Option<BfString> {
        let offset = u16::try_from(code - self.start).ok()?;

        if offset == 0 {
            return decode_utf16(&self.destination);
        }

        let mut units = self.destination.to_vec();
        let last = units.last_mut()?;
        *last = last.checked_add(offset)?;

        decode_utf16(&units)
    }
}

/// Decode UTF-16 units; `None` if they contain an unpaired surrogate.
fn decode_utf16(units: &[u16]) -> Option<BfString> {
    let mut chars = char::decode_utf16(units.iter().copied());
    let first = chars.next()?.ok()?;

    if chars.next().is_none() {
        Some(BfString::Char(first))
    } else {
        String::from_utf16(units).ok().map(BfString::String)
    }
}

/// A sorted list entry with an inclusive range of codes.
trait CodeRange {
    fn bounds(&self) -> (u32, u32);
}

impl CodeRange for CidRange {
    fn bounds(&self) -> (u32, u32) {
        (self.start, self.end)
    }
}

impl CodeRange for BfRange {
    fn bounds(&self) -> (u32, u32) {
        (self.start, self.end)
    }
}

/// Binary search for a range that contains `code` in ranges sorted by their first code.
///
/// Overlapping ranges are not merged: which of them matches depends on the search, the
/// same way as in Hayro.
fn find_in_ranges<T: CodeRange>(ranges: &[T], code: u32) -> Option<&T> {
    let index = ranges
        .binary_search_by(|range| {
            let (start, end) = range.bounds();

            if code < start {
                Ordering::Greater
            } else if code > end {
                Ordering::Less
            } else {
                Ordering::Equal
            }
        })
        .ok()?;

    ranges.get(index)
}
