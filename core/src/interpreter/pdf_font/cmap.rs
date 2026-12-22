//! CMaps: the maps from character codes to CIDs (`Encoding` of composite fonts) and to
//! Unicode (`ToUnicode`).
//!
//! Only text CMaps are parsed; the interpreter embeds no predefined CMaps and asks the
//! [`CMapResolverFn`](crate::interpreter::CMapResolverFn) for those a PDF uses without embedding them.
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

use crate::interpreter::syntax::object::Stream;
use crate::interpreter::syntax::object::dict::keys::USE_CMAP;
use std::collections::BTreeMap;

/// How many bytes the base CMaps that one CMap refers to may decode to in all.
const MAX_BASE_BYTES: usize = 4 * 1024 * 1024;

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
    bf_entries: Ranges<BfRange>,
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
        let mut budget = parse::MAX_CMAPS;
        parse::parse(data, None, &get_cmap, 0, &mut budget)
    }

    /// Parse the CMap in `stream` with the CMaps it uses: those its `/UseCMap` entry leads to in
    /// the file, otherwise those it names (see [`CMap::parse`]).
    ///
    /// A base CMap that is damaged, or beyond the limits of a chain, counts as missing.
    pub(crate) fn from_stream<'a>(
        stream: &Stream<'_>,
        get_cmap: impl Fn(CMapName<'_>) -> Option<&'a [u8]>,
    ) -> Option<Self> {
        let mut files = vec![stream.decoded_data().ok()?];
        let mut base_bytes = 0_usize;
        let mut next = stream.dict().get::<Stream<'_>>(USE_CMAP);
        while files.len() < parse::MAX_NESTING_DEPTH as usize
            && let Some(base) = next
            && let Ok(data) = base.decoded_data()
        {
            base_bytes = base_bytes.saturating_add(data.len());
            if base_bytes > MAX_BASE_BYTES {
                break;
            }
            files.push(data);
            next = base.dict().get::<Stream<'_>>(USE_CMAP);
        }

        // Each file can take its own unit, whatever the CMaps named further down the chain take.
        let mut budget = parse::MAX_CMAPS.saturating_sub(files.len() as u32);
        let mut cmap = None;
        for (depth, data) in files.iter().enumerate().rev() {
            budget += 1;
            cmap = parse::parse(data, cmap, &get_cmap, depth as u32, &mut budget);
        }
        cmap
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
        cid_ranges.index();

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
            bf_entries: Ranges::default(),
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
            if let Some(range) = cmap.cid_ranges.get(byte_len)?.find(code) {
                return range.cid_start.checked_add(code - range.start);
            }
        }

        for cmap in self.chain() {
            if let Some(range) = cmap.notdef_ranges.get(byte_len)?.find(code) {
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
        match self.bf_entries.find(code) {
            Some(entry) => entry.lookup(code),
            None => self.base.as_ref()?.lookup_bf_string(code),
        }
    }

    /// Codes mapped by this CMap, including inherited mappings in the given range.
    #[cfg(feature = "viewer")]
    pub(crate) fn unicode_codes(&self, max_code: u32) -> impl Iterator<Item = u32> + '_ {
        self.chain().flat_map(move |map| {
            map.bf_entries
                .segments
                .iter()
                .take_while(move |segment| segment.first <= max_code)
                .flat_map(move |segment| segment.first..=segment.last.min(max_code))
        })
    }

    /// Look up a bf string in this CMap only, without the CMaps it uses.
    fn lookup_own_bf_string(&self, code: u32) -> Option<BfString> {
        self.bf_entries.find(code)?.lookup(code)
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

/// CID ranges by the byte length (1 to 4) of their codes.
#[derive(Debug, Clone, Default)]
struct CidRanges {
    by_len: [Ranges<CidRange>; 4],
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
    fn get(&self, byte_len: u8) -> Option<&Ranges<CidRange>> {
        let index = usize::from(byte_len).checked_sub(1)?;

        self.by_len.get(index)
    }

    /// Index the ranges once all of them are read.
    fn index(&mut self) {
        for ranges in &mut self.by_len {
            ranges.index();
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

/// An entry with an inclusive range of codes.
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

/// Ranges of codes in the order the CMap defines them, indexed by code.
///
/// Where ranges overlap, the one defined last maps the codes they share, as in
/// pdf.js and MuPDF; a range whose first code comes after its last one maps
/// nothing. This deliberately deviates from Hayro, which binary searches the
/// ranges sorted by first code: there, overlapping or inverted ranges make the
/// result depend on the search, which can miss even codes that a single range
/// contains. CMaps without such ranges map the same either way.
#[derive(Debug, Clone)]
struct Ranges<T> {
    entries: Vec<T>,
    /// Disjoint code spans sorted by code, each with the entry that maps it.
    segments: Vec<Segment>,
}

#[derive(Debug, Clone, Copy)]
struct Segment {
    first: u32,
    last: u32,
    entry: usize,
}

impl<T> Default for Ranges<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            segments: Vec::new(),
        }
    }
}

impl<T: CodeRange> Ranges<T> {
    /// Add a range; it is found only after [`Self::index`].
    fn push(&mut self, entry: T) {
        self.entries.push(entry);
    }

    /// Index the ranges once all of them are read: walking them from the last
    /// defined, each one maps the codes that no later one covers.
    fn index(&mut self) {
        // The spans covered so far by first code, disjoint.
        let mut covered = BTreeMap::<u32, u32>::new();
        let mut segments = Vec::with_capacity(self.entries.len());

        for (entry, range) in self.entries.iter().enumerate().rev() {
            let (first, last) = range.bounds();
            if first > last {
                continue;
            }

            // The first code not yet covered; `None` once the codes are exhausted.
            let mut next = Some(first);
            let mut span = (first, last);

            // A covered span that starts before the range and reaches into it.
            if let Some((&start, &end)) = covered.range(..first).next_back()
                && end >= first
            {
                covered.remove(&start);
                next = end.checked_add(1);
                span = (start, end.max(last));
            }

            // Covered spans that start within the range.
            while let Some((&start, &end)) = covered.range(first..=last).next() {
                covered.remove(&start);
                if let Some(code) = next
                    && code < start
                {
                    segments.push(Segment {
                        first: code,
                        last: start - 1,
                        entry,
                    });
                }
                next = end.checked_add(1);
                span.1 = span.1.max(end);
            }

            if let Some(code) = next
                && code <= last
            {
                segments.push(Segment {
                    first: code,
                    last,
                    entry,
                });
            }

            covered.insert(span.0, span.1);
        }

        segments.sort_unstable_by_key(|segment| segment.first);
        self.segments = segments;
    }

    /// The range that maps `code`.
    fn find(&self, code: u32) -> Option<&T> {
        let index = self.segments.partition_point(|segment| segment.last < code);
        let segment = self
            .segments
            .get(index)
            .filter(|segment| segment.first <= code)?;

        self.entries.get(segment.entry)
    }
}
