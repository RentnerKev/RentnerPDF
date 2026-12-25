//! Measure PDF parsing work before indexing an untrusted letterhead.
//! The charges retain the historical parser's conservative repair and lookup
//! allowances, including work spent by the native typed interpreter.
//!
//! - **Repair:** a file whose cross-reference data does not match is
//!   scanned from start to end. The scan reads a dictionary at every `<<`
//!   and an object after every `num gen obj`, also inside comments, strings
//!   and stream data, and moves on by a few bytes after each failure: a file
//!   of commented-out `<<` lines takes time quadratic in its size.
//! - **Lookups:** objects are parsed again on every lookup, through any
//!   number of cross-reference entries pointing at the same bytes, and the
//!   page tree looks up the attributes and inherited resources of every
//!   page anew.
//! - **Streams:** cross-reference and object streams are decoded completely
//!   (see [`super::decode`]). The searches for the end of streams with a wrong
//!   length read each byte of the file once (see [`super::stream_end`]).
//!
//! The model estimates bytes read, decoded or allocated. It charges every position where the
//! repair scan *could* start reading (every `<<`, every object header),
//! takes every object definition, cross-reference entry and object-stream
//! member the file contains as a candidate for a lookup (the largest object
//! a number can resolve to counts), and treats every page-tree node as
//! looked up, with the largest inherited resources. The preflight uses the
//! same budget as the parser work it estimates.

mod pages;
mod streams;
mod xref;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use streams::StreamData;

use super::decode::Refusal;
use super::lexer::{Entry, Outcome, Span, Value, next_scan_stop, starts_object_number};
use super::meter::Meter;
use super::stream_end::StreamEnds;

/// Memory of a `Page` in the interpreter's page list, with its resources.
const PAGE_BYTES: u64 = 1024;
/// Memory of an entry in the interpreter's cross-reference map (and ours).
const XREF_ENTRY_BYTES: u64 = 48;
/// Memory of an entry in an object stream's offset table.
const MEMBER_BYTES: u64 = 24;
/// Memory of an object definition or array item in this model.
const RECORD_BYTES: u64 = 64;
/// What a lookup of an object costs besides reading it.
const LOOKUP_BYTES: u64 = 32;
/// Array items the model reads from one value (`/Index`, filter lists).
const MAX_ITEMS: usize = 1 << 20;

/// Keys the model reads from dictionaries.
const KEYS: &[&[u8]] = &[
    b"Type",
    b"Root",
    b"Encrypt",
    b"Kids",
    b"Pages",
    b"Resources",
    b"MediaBox",
    b"CropBox",
    b"Rotate",
    b"Contents",
    b"Length",
    b"Filter",
    b"F",
    b"DecodeParms",
    b"DP",
    b"W",
    b"Size",
    b"Index",
    b"Prev",
    b"XRefStm",
    b"N",
    b"First",
];

/// The resource categories the interpreter's `Resources::new` reads for every
/// page.
const RESOURCE_KEYS: &[&[u8]] = &[
    b"ExtGState",
    b"Font",
    b"ColorSpace",
    b"XObject",
    b"Pattern",
    b"Shading",
    b"Properties",
];

fn keep(key: &[u8]) -> Option<&'static [u8]> {
    KEYS.iter()
        .chain(RESOURCE_KEYS)
        .copied()
        // Most keys of a page differ in these already.
        .find(|&known| known.len() == key.len() && known.first() == key.first() && known == key)
}

/// The work the interpreter can spend on `data`, at most `cap`.
///
/// # Errors
///
/// [`Refusal::Budget`] beyond `cap`, [`Refusal::Predictor`] for stream
/// parameters that abort the interpreter.
pub fn parse_work(data: &[u8], cap: u64) -> Result<ParseWork, Refusal> {
    let mut model = Model::new(data, cap);
    let lookups = model.run()?;
    Ok(ParseWork {
        bytes: model.meter.used(),
        lookups,
    })
}

/// Bound the reads needed to open an encrypted cross-reference. Its object
/// streams only become decodable after authentication; the reconstructed file
/// goes through the full ordinary work model before the renderer opens it.
/// Budgets only the reachable `startxref` -> `/Prev` -> `/XRefStm` chain instead
/// of scanning opaque ciphertext throughout the file body.
#[cfg(feature = "viewer")]
pub(crate) fn encrypted_xref_work(data: &[u8], cap: u64) -> Result<(), Refusal> {
    let mut model = Model::new(data, cap);
    model.meter.charge_bytes(data.len(), 1)?;
    let keyword = b"startxref";
    let Some(pos) = data.windows(keyword.len()).rposition(|w| w == keyword) else {
        return Ok(());
    };
    let span = Span::new(data, pos, model.meter.left());
    let start = span.trivia(pos + keyword.len())?;
    let Some((first_offset, end)) = span.unsigned(start)? else {
        return Ok(());
    };
    model.meter.charge_bytes(end - pos, 1)?;
    let mut queue = vec![first_offset];
    let mut seen = HashSet::new();
    while let Some(offset) = queue.pop() {
        if !seen.insert(offset) {
            continue;
        }
        let Ok(offset_usize) = usize::try_from(offset) else {
            continue;
        };
        if offset_usize >= data.len() {
            continue;
        }
        let span = Span::new(data, offset_usize, model.meter.left());
        let at_pos = span.trivia(offset_usize)?;
        model.meter.charge_bytes(at_pos - offset_usize, 1)?;
        if data.get(at_pos..).is_some_and(|s| s.starts_with(b"xref")) {
            let (entries, work) = model.xref_table(at_pos + 4)?;
            model.meter.charge(work)?;
            model.xref.extend(entries);
            if let Some(trailer_kw) = find(data, at_pos + 4, b"trailer") {
                let dict_pos = model
                    .span(At {
                        buffer: 0,
                        position: trailer_kw + 7,
                    })
                    .trivia(trailer_kw + 7)?;
                let dict_at = At {
                    buffer: 0,
                    position: dict_pos,
                };
                if data.get(dict_pos..).is_some_and(|s| s.starts_with(b"<<")) {
                    for key in [&b"Prev"[..], b"XRefStm"] {
                        if let Some(next) = model.integer_entry::<u64>(dict_at, key)? {
                            queue.push(next);
                        }
                    }
                }
            }
        } else {
            let before = model.dicts.len();
            model.header_at_offset(offset)?;
            if model.dicts.len() > before {
                let dicts: Vec<At> = model.dicts.iter().map(|dict| dict.at).collect();
                for dict_at in dicts {
                    for key in [&b"Prev"[..], b"XRefStm"] {
                        if let Some(next) = model.integer_entry::<u64>(dict_at, key)? {
                            queue.push(next);
                        }
                    }
                }
            }
        }
    }
    for (number, index) in model.stream_definitions() {
        model.stream_extent(number, index)?;
        model.xref_stream(number, index)?;
    }
    Ok(())
}

/// The parser's measured work and the lookup costs charged when embedding a page.
pub struct ParseWork {
    /// Bytes charged before the document index is built.
    pub bytes: u64,
    lookups: HashMap<u32, u64>,
}

impl ParseWork {
    pub(crate) fn lookup(&self, number: u32) -> u64 {
        self.lookups.get(&number).copied().unwrap_or(LOOKUP_BYTES)
    }
}

/// A position in the file (buffer 0) or a decoded object stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct At {
    buffer: usize,
    position: usize,
}

/// An object definition: `num gen obj` in the file or an object-stream
/// member.
#[derive(Debug, Clone, Copy)]
struct Def {
    body: At,
    /// Bytes a lookup reads.
    cost: u64,
    stream: Option<StreamData>,
}

/// A dictionary: its entries with [`KEYS`] and where reading it ended.
struct DictSpan {
    at: At,
    entries: Vec<Entry>,
    outcome: Outcome,
}

impl DictSpan {
    /// The span of the value of `key`.
    fn get(&self, key: &[u8]) -> Option<(usize, usize)> {
        self.entries
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| (entry.start, entry.end))
    }
}

struct Model<'a> {
    meter: Meter,
    /// The file, then the decoded object streams.
    buffers: Vec<Cow<'a, [u8]>>,
    /// Dictionaries read so far.
    dicts: Vec<DictSpan>,
    /// Where `dicts` holds the dictionary at a position.
    dict_slots: HashMap<At, usize>,
    defs: HashMap<u32, Vec<Def>>,
    /// Definitions by the position of their header in the file, where
    /// cross-reference offsets point: number and lookup cost.
    headers: HashMap<usize, (u32, u64)>,
    /// Cross-reference entries of type 1: number and offset.
    xref: Vec<(u32, usize)>,
    /// Cross-reference entries of type 2: number, object stream, index.
    members: Vec<(u32, u32, usize)>,
    /// Object numbers that entries name as object streams.
    containers: HashSet<u32>,
    /// The `endstream` keywords of the file met so far.
    stream_ends: StreamEnds,
}

impl<'a> Model<'a> {
    fn new(data: &'a [u8], cap: u64) -> Self {
        Self {
            meter: Meter::new(cap),
            buffers: vec![Cow::Borrowed(data)],
            dicts: Vec::new(),
            dict_slots: HashMap::new(),
            defs: HashMap::new(),
            headers: HashMap::new(),
            xref: Vec::new(),
            members: Vec::new(),
            containers: HashSet::new(),
            stream_ends: StreamEnds::default(),
        }
    }

    fn run(&mut self) -> Result<HashMap<u32, u64>, Refusal> {
        let length = self.data(0).len();
        // Hashing, the version, the cross-reference data.
        self.meter.charge_bytes(length, 2)?;
        self.scan(false)?;
        self.xref_tables()?;
        self.xref_headers()?;
        self.streams()?;
        let lookups = self.lookup_costs()?;
        self.lookups(&lookups)?;
        self.page_tree(&lookups)?;
        Ok(lookups)
    }

    fn data(&self, buffer: usize) -> &[u8] {
        self.buffers.get(buffer).map_or(&[], Cow::as_ref)
    }

    fn span(&self, at: At) -> Span<'_> {
        Span::new(self.data(at.buffer), at.position, self.meter.left())
    }

    fn value(&mut self, at: At, end: usize) -> Result<Value, Refusal> {
        let length = end.saturating_sub(at.position);
        self.meter.charge_bytes(length, 1)?;
        let data = self.data(at.buffer).get(..end).ok_or(Refusal::Budget)?;
        let span = Span::new(data, at.position, u64::MAX);
        let max_items = usize::try_from(self.meter.left() / RECORD_BYTES)
            .unwrap_or(usize::MAX)
            .min(MAX_ITEMS);
        let mut items = max_items;
        let value = span.read_value(at.position, &mut items)?;
        self.meter.charge_bytes(max_items - items, RECORD_BYTES)?;
        Ok(value)
    }

    /// The repair scan as an upper bound, and the object definitions.
    fn scan(&mut self, allow_encryption: bool) -> Result<(), Refusal> {
        let length = self.data(0).len();
        let mut position = 0;
        loop {
            // Skip the bytes that start neither a dictionary nor a number.
            position = next_scan_stop(self.data(0), position);
            if position >= length {
                break;
            }
            let byte = self.data(0).get(position).copied().unwrap_or_default();
            let next = self.data(0).get(position + 1).copied();
            if byte == b'<' && next == Some(b'<') {
                // A probe, read again when it has `/Root` or `/Type`.
                let at = At {
                    buffer: 0,
                    position,
                };
                let dict = self.dict(at)?;
                if !allow_encryption
                    && matches!(dict.outcome, Outcome::Done(_))
                    && dict.get(b"Root").is_some()
                    && dict.get(b"Encrypt").is_some()
                {
                    return Err(Refusal::Encrypted);
                }
                let read = dict.outcome.position() - position;
                self.meter.charge_bytes(read, 2)?;
            } else if starts_object_number(self.data(0), position) {
                // The scan reaches each position once, in order, and only
                // headers record positions: none can be known here yet.
                self.read_header(position)?;
            }
            position += 1;
        }
        Ok(())
    }

    /// A possible object header at `position`: the attempt and, when it
    /// is one, the object after it.
    fn header(&mut self, position: usize) -> Result<(), Refusal> {
        if self.headers.contains_key(&position) {
            return Ok(());
        }
        self.read_header(position)
    }

    /// [`Self::header`] at a position that has not been read.
    fn read_header(&mut self, position: usize) -> Result<(), Refusal> {
        let at = At {
            buffer: 0,
            position,
        };
        let (found, reached) = self.span(at).header(position)?;
        self.meter.charge_bytes(reached - position, 1)?;
        let Some((number, after)) = found else {
            return Ok(());
        };
        let span = self.span(at);
        let body = span.trivia(after)?;
        let (outcome, depth) = span.object_work(body)?;
        let end = outcome.position();
        let mut stream = None;
        if span.starts_with(body, b"<<") {
            let after_dict = span.trivia(end)?;
            if let Some(start) = span.stream_start(after_dict) {
                stream = Some(StreamData {
                    start,
                    end: start,
                    resolved_end: None,
                    ambiguous_length: false,
                });
            }
        }
        self.meter.charge_bytes(end - position, depth)?;
        self.meter.charge(RECORD_BYTES)?;
        let body = At {
            buffer: 0,
            position: body,
        };
        let mut cost = object_cost(end - position, depth);
        if stream.is_none() {
            cost = cost.saturating_add(8);
        }
        self.defs
            .entry(number)
            .or_default()
            .push(Def { body, cost, stream });
        self.headers.insert(position, (number, cost));
        Ok(())
    }

    /// Where [`Self::dicts`] holds the dictionary at `at`, read once.
    fn dict_slot(&mut self, at: At) -> Result<usize, Refusal> {
        if let Some(&slot) = self.dict_slots.get(&at) {
            return Ok(slot);
        }
        let (entries, outcome) = self.span(at).dict(at.position, keep)?;
        self.meter
            .charge_bytes(outcome.position() - at.position, 1)?;
        self.meter.charge_bytes(1 + entries.len(), RECORD_BYTES)?;
        let slot = self.dicts.len();
        self.dicts.push(DictSpan {
            at,
            entries,
            outcome,
        });
        self.dict_slots.insert(at, slot);
        Ok(slot)
    }

    /// The dictionary at `at`.
    fn dict(&mut self, at: At) -> Result<&DictSpan, Refusal> {
        let slot = self.dict_slot(at)?;
        self.dicts.get(slot).ok_or(Refusal::Budget)
    }

    /// The value of `key` in the dictionary at `at`.
    fn entry(&mut self, at: At, key: &[u8]) -> Result<Option<Value>, Refusal> {
        let slot = self.dict_slot(at)?;
        self.slot_entry(slot, key)
    }

    /// The value of `key` in the dictionary at `slot` of [`Self::dicts`], for
    /// several keys of one dictionary.
    fn slot_entry(&mut self, slot: usize, key: &[u8]) -> Result<Option<Value>, Refusal> {
        let Some(dict) = self.dicts.get(slot) else {
            return Ok(None);
        };
        let Some((start, end)) = dict.get(key) else {
            return Ok(None);
        };
        let at = At {
            position: start,
            ..dict.at
        };
        self.value(at, end).map(Some)
    }

    /// The value of `key` in the dictionary at `at` as an integer that
    /// fits `T`.
    fn integer_entry<T: TryFrom<i64>>(&mut self, at: At, key: &[u8]) -> Result<Option<T>, Refusal> {
        Ok(self
            .entry(at, key)?
            .and_then(|value| value.integer())
            .and_then(|value| T::try_from(value).ok()))
    }

    /// Whether the dictionary at `at` says `/Type /ObjStm`.
    fn is_object_stream(&mut self, at: At) -> Result<bool, Refusal> {
        Ok(matches!(self.entry(at, b"Type")?, Some(Value::Name(name)) if name == b"ObjStm"))
    }

    /// Whether a dictionary starts at `at`.
    fn is_dict_at(&self, at: At) -> bool {
        self.data(at.buffer)
            .get(at.position..)
            .is_some_and(|rest| rest.starts_with(b"<<"))
    }

    /// The span length of the value of `key` in the dictionary at `at`.
    fn entry_length(&mut self, at: At, key: &[u8]) -> Result<u64, Refusal> {
        Ok(self.dict(at)?.get(key).map_or(0, |(start, end)| {
            u64::try_from(end - start).unwrap_or(u64::MAX)
        }))
    }

    /// The values `value` stands for: itself, or the bodies of the
    /// definitions a reference can resolve to.
    fn resolve(&mut self, value: Value) -> Result<Vec<(Value, At)>, Refusal> {
        let Value::Reference(number) = value else {
            return Ok(Vec::new());
        };
        let count = self.defs.get(&number).map_or(0, Vec::len);
        self.meter.charge_bytes(count, RECORD_BYTES)?;
        let mut values = Vec::with_capacity(count);
        for index in 0..count {
            let Some(def) = self.def(number, index) else {
                continue;
            };
            let end = self.span(def.body).value(def.body.position)?.position();
            let value = self.value(def.body, end)?;
            values.push((value, def.body));
        }
        Ok(values)
    }

    /// Integers a value or the definitions it refers to hold.
    fn integers(&mut self, value: Option<Value>) -> Result<Vec<i64>, Refusal> {
        let Some(value) = value else {
            return Ok(Vec::new());
        };
        if let Some(integer) = value.integer() {
            return Ok(vec![integer]);
        }
        Ok(self
            .resolve(value)?
            .iter()
            .filter_map(|(value, _)| value.integer())
            .collect())
    }

    fn def(&self, number: u32, index: usize) -> Option<Def> {
        self.defs.get(&number)?.get(index).copied()
    }
}

/// What a lookup of an object of `len` bytes, nested `depth` deep, reads.
fn object_cost(len: usize, depth: u64) -> u64 {
    u64::try_from(len)
        .unwrap_or(u64::MAX)
        .saturating_mul(depth)
        .saturating_add(LOOKUP_BYTES)
}

/// The first occurrence of `needle` from `from`. Compares only where the
/// first byte matches; a comparison at every position dominated the scan
/// of large files.
pub(super) fn find(data: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let rest = data.get(from..)?;
    let (&first, tail) = needle.split_first()?;
    let mut start = 0;
    while let Some(offset) = rest.get(start..)?.iter().position(|&byte| byte == first) {
        let at = start + offset;
        // Past the end here, no later position can hold the needle either.
        if rest.get(at + 1..at + needle.len())? == tail {
            return Some(from + at);
        }
        start = at + 1;
    }
    None
}

#[cfg(test)]
mod tests;
