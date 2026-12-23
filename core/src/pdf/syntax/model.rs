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

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use super::object::{Array, Dict, MaybeRef, Object};

use super::content;
use super::decode::{self, Refusal};
use super::lexer::{Entry, Item, Outcome, Span, Value, next_scan_stop, starts_object_number};
use super::meter::Meter;
use super::stream_end::{Keyword, StreamEnds};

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

#[derive(Debug, Clone, Copy)]
struct StreamData {
    start: usize,
    /// End when the length is known during cross-reference loading or repair.
    end: usize,
    /// End when a length reference resolves in a populated cross-reference.
    resolved_end: Option<usize>,
    ambiguous_length: bool,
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

    /// Also consider the exact offsets used to open cross-reference streams.
    fn xref_headers(&mut self) -> Result<(), Refusal> {
        let keyword = b"startxref";
        if let Some(position) = self
            .data(0)
            .windows(keyword.len())
            .rposition(|w| w == keyword)
        {
            let span = Span::new(self.data(0), position, self.meter.left());
            let start = span.trivia(position + keyword.len())?;
            if let Some((offset, end)) = span.unsigned(start)? {
                self.meter.charge_bytes(end - position, 1)?;
                self.header_at_offset(offset)?;
            }
        }
        let dicts: Vec<At> = self.dicts.iter().map(|dict| dict.at).collect();
        for at in dicts {
            for key in [&b"Prev"[..], b"XRefStm"] {
                if let Some(offset) = self.integer_entry(at, key)? {
                    self.header_at_offset(offset)?;
                }
            }
        }
        Ok(())
    }

    fn header_at_offset(&mut self, offset: u64) -> Result<(), Refusal> {
        let data = self.data(0);
        if let Ok(offset) = usize::try_from(offset)
            && offset < data.len()
        {
            let span = Span::new(data, offset, self.meter.left());
            let start = span.trivia(offset)?;
            self.meter.charge_bytes(start - offset, 1)?;
            self.header(start)?;
        }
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

    /// Classic cross-reference tables after every `xref` keyword.
    fn xref_tables(&mut self) -> Result<(), Refusal> {
        let mut from = 0;
        while let Some(keyword) = find(self.data(0), from, b"xref") {
            from = keyword + 4;
            let (entries, work) = self.xref_table(from)?;
            self.meter.charge(work)?;
            self.xref.extend(entries);
        }
        Ok(())
    }

    /// The entries of the table after an `xref` keyword ending at `from`,
    /// and the work spent reading them.
    fn xref_table(&self, from: usize) -> Result<(Vec<(u32, usize)>, u64), Refusal> {
        let span = self.span(At {
            buffer: 0,
            position: from,
        });
        let mut entries = Vec::new();
        let mut meter = Meter::new(self.meter.left());
        let mut position = from;
        loop {
            position = span.whitespace(position)?;
            let Some((start, after)) = span.unsigned(position)? else {
                break;
            };
            let after = span.whitespace(after)?;
            let Some((count, after)) = span.unsigned(after)? else {
                break;
            };
            position = span.whitespace(after)?;
            for index in 0..count {
                let Some(entry) = span.data.get(position..position.saturating_add(20)) else {
                    break;
                };
                meter.charge(20 + XREF_ENTRY_BYTES)?;
                position += 20;
                let offset = entry
                    .get(..10)
                    .and_then(|digits| std::str::from_utf8(digits).ok())
                    .and_then(|digits| digits.trim().parse::<usize>().ok());
                let number = u32::try_from(start.saturating_add(index)).ok();
                if let (Some(offset), Some(number), Some(b'n')) =
                    (offset, number, entry.get(17).copied())
                {
                    entries.push((number, offset));
                }
            }
            if span.data.get(position..position + 20).is_none() {
                break;
            }
        }
        meter.charge_bytes(position - from, 1)?;
        Ok((entries, meter.used()))
    }

    /// Stream data, then the cross-reference and object streams the interpreter
    /// decodes while it parses.
    fn streams(&mut self) -> Result<(), Refusal> {
        let streams = self.stream_definitions();
        for &(number, index) in &streams {
            self.stream_extent(number, index)?;
        }
        // Cross-reference streams first: their entries name object streams.
        for &(number, index) in &streams {
            self.xref_stream(number, index)?;
        }
        let mut index = 0;
        while let Some(&(_, offset)) = self.xref.get(index) {
            index += 1;
            self.header_at_offset(offset as u64)?;
        }
        self.check_repair_streams()?;
        for (number, index) in self.stream_definitions() {
            let Some(stream) = self.def(number, index).and_then(|def| def.stream) else {
                continue;
            };
            if stream.end == stream.start {
                self.stream_extent(number, index)?;
            }
            self.object_stream(number, index)?;
        }
        Ok(())
    }

    fn stream_definitions(&self) -> Vec<(u32, usize)> {
        self.defs
            .iter()
            .flat_map(|(number, defs)| {
                defs.iter()
                    .enumerate()
                    .filter(|(_, def)| def.stream.is_some())
                    .map(|(index, _)| (*number, index))
            })
            .collect()
    }

    fn check_repair_streams(&mut self) -> Result<(), Refusal> {
        let known: HashSet<At> = self
            .defs
            .values()
            .flatten()
            .filter(|def| def.stream.is_some())
            .map(|def| def.body)
            .collect();
        let unchecked: Vec<(At, usize)> = self
            .dicts
            .iter()
            .filter(|dict| {
                matches!(dict.outcome, Outcome::Done(_))
                    && dict.get(b"Type").is_some()
                    && !known.contains(&dict.at)
            })
            .map(|dict| (dict.at, dict.outcome.position()))
            .collect();
        for (at, dict_end) in unchecked {
            if !self.is_object_stream(at)? {
                continue;
            }
            let span = Span::new(self.data(0), dict_end, self.meter.left());
            let end = span.trivia(dict_end)?;
            if span.stream_start(end).is_some() {
                return Err(Refusal::Structure(
                    "object stream outside an indirect object",
                ));
            }
            self.meter.charge_bytes(end - dict_end, 1)?;
        }
        Ok(())
    }

    fn def(&self, number: u32, index: usize) -> Option<Def> {
        self.defs.get(&number)?.get(index).copied()
    }

    /// Where a stream's data can end: at a `/Length` that is followed by
    /// `endstream`, else at the next `endstream` (the interpreter's fallback).
    fn stream_extent(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
        let Some(def) = self.def(number, index) else {
            return Ok(());
        };
        let Some(stream) = def.stream else {
            return Ok(());
        };
        let length = self.entry(def.body, b"Length")?;
        let indirect = matches!(length, Some(Value::Reference(_)));
        let lengths = self.integers(length)?;
        let mut resolved_end = None;
        let mut ambiguous_length = indirect && lengths.is_empty();
        for length in lengths {
            let Some(candidate) = u32::try_from(length)
                .ok()
                .and_then(|length| stream.start.checked_add(length as usize))
            else {
                continue;
            };
            if self.stream_ends(|ends, data| ends.after_white_space(data, candidate).is_some())? {
                ambiguous_length |= resolved_end.is_some_and(|end| end != candidate);
                resolved_end = Some(candidate);
            }
        }
        let end = if let Some(end) = resolved_end.filter(|_| !indirect) {
            end
        } else {
            // The reader cannot read a stream without the keyword.
            self.stream_ends(|ends, data| ends.next(data, stream.start))?
                .map_or(stream.start, |keyword: Keyword| {
                    keyword.data_end(stream.start)
                })
        };
        if let Some(def) = self
            .defs
            .get_mut(&number)
            .and_then(|defs| defs.get_mut(index))
        {
            def.stream = Some(StreamData {
                start: stream.start,
                end,
                resolved_end: resolved_end.filter(|candidate| *candidate != end),
                ambiguous_length,
            });
        }
        Ok(())
    }

    /// Looks up `endstream` keywords of the file and charges what the search reads: once here
    /// and once by the document index, which remembers the keywords as well.
    fn stream_ends<T>(
        &mut self,
        look_up: impl FnOnce(&mut StreamEnds, &[u8]) -> T,
    ) -> Result<T, Refusal> {
        let before = self.stream_ends.searched();
        let data = self.buffers.first().map_or(&[][..], Cow::as_ref);
        let found = look_up(&mut self.stream_ends, data);
        self.meter
            .charge_bytes(self.stream_ends.searched() - before, 2)?;
        Ok(found)
    }

    /// Decodes cross-reference and object streams before the interpreter can load them.
    /// The dummy context in a cross-reference stream sees only direct values.
    /// An object stream can also be loaded once its length reference resolves.
    fn decode(&mut self, def: Def, object_stream: bool) -> Result<Vec<Vec<u8>>, Refusal> {
        let Some(stream) = def.stream else {
            return Ok(Vec::new());
        };
        if object_stream && stream.ambiguous_length {
            return Err(Refusal::Structure(
                "unresolved or ambiguous object stream length",
            ));
        }
        let dict_end = self.dict(def.body)?.outcome.position();
        self.meter.charge_bytes(dict_end - def.body.position, 4)?;
        let Self { meter, buffers, .. } = self;
        let data = buffers.first().ok_or(Refusal::Budget)?;
        let Some(dict) = data
            .get(def.body.position..dict_end)
            .and_then(Dict::from_bytes)
        else {
            return Ok(Vec::new());
        };
        if object_stream {
            check_object_stream_fields(&dict, meter)?;
        }
        let chain = content::chain(&dict, meter)?;
        let mut variants = Vec::new();
        let other_end = stream.resolved_end.filter(|_| object_stream);
        for end in [Some(stream.end), other_end].into_iter().flatten() {
            let raw = data.get(stream.start..end).unwrap_or_default();
            let mut output = Vec::new();
            if decode::is_copy(&chain) {
                meter.charge_bytes(raw.len(), 1)?;
                output = raw.to_vec();
            } else {
                decode::measure(raw, &chain, meter, Some(&mut output))?;
            }
            variants.push(output);
        }
        Ok(variants)
    }

    /// A cross-reference stream: decoded when `/W` and `/Size` are direct
    /// values the interpreter accepts; its entries are recorded.
    fn xref_stream(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
        let Some(def) = self.def(number, index) else {
            return Ok(());
        };
        let widths = match self.entry(def.body, b"W")? {
            Some(Value::Array(items)) if items.len() >= 3 => items
                .iter()
                .take(3)
                .map(|item| item.integer().and_then(|value| u8::try_from(value).ok()))
                .collect::<Option<Vec<u8>>>(),
            _ => None,
        };
        let Some([type_width, offset_width, last_width]) =
            widths.and_then(|widths| <[u8; 3]>::try_from(widths).ok())
        else {
            return Ok(());
        };
        if [type_width, offset_width, last_width]
            .iter()
            .any(|&width| width > 8)
            || (type_width == 0 && offset_width == 0 && last_width == 0)
        {
            return Ok(());
        }
        let size: Option<u32> = self.integer_entry(def.body, b"Size")?;
        let Some(size) = size else {
            return Ok(());
        };
        let subsections: Vec<(u32, u32)> = match self.entry(def.body, b"Index")? {
            Some(Value::Array(items)) => items
                .chunks(2)
                .filter_map(|pair| {
                    let start = u32::try_from(pair.first()?.integer()?).ok()?;
                    let count = u32::try_from(pair.get(1)?.integer()?).ok()?;
                    Some((start, count))
                })
                .collect(),
            _ => vec![(0, size)],
        };
        let Some(decoded) = self.decode(def, false)?.pop() else {
            return Ok(());
        };
        let mut reader = decoded.as_slice();
        let mut take = |width: u8| -> Option<u64> {
            let (bytes, rest) = reader.split_at_checked(usize::from(width))?;
            reader = rest;
            Some(
                bytes
                    .iter()
                    .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte)),
            )
        };
        'sections: for (start, count) in subsections {
            for offset in 0..count {
                let kind = if type_width == 0 {
                    Some(1)
                } else {
                    take(type_width)
                };
                let Some(number) = start.checked_add(offset) else {
                    break 'sections;
                };
                self.meter.charge(XREF_ENTRY_BYTES)?;
                let (Some(kind), Some(second), Some(third)) =
                    (kind, take(offset_width), take(last_width))
                else {
                    break 'sections;
                };
                match kind {
                    0 => {}
                    1 => {
                        if let Ok(position) = usize::try_from(second) {
                            self.xref.push((number, position));
                        }
                    }
                    2 => {
                        if let (Ok(container), Ok(index)) =
                            (u32::try_from(second), usize::try_from(third))
                        {
                            self.members.push((number, container, index));
                            self.containers.insert(container);
                        }
                    }
                    _ => continue,
                }
            }
        }
        Ok(())
    }

    /// An object stream: decoded when an entry names it, or when it says
    /// `/Type /ObjStm` (the repair scan decodes those, twice for encrypted
    /// files); its members become definitions.
    fn object_stream(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
        let Some(def) = self.def(number, index) else {
            return Ok(());
        };
        let typed = self.is_object_stream(def.body)?;
        if !typed && !self.containers.contains(&number) {
            return Ok(());
        }
        let before = self.meter.used();
        let variants = self.decode(def, true)?;
        if typed {
            // The repair scan reads the stream and decodes it again.
            let work = self
                .meter
                .used()
                .saturating_sub(before)
                .saturating_add(def.cost);
            self.meter.charge(work)?;
        }
        let count: Option<u64> = self.integer_entry(def.body, b"N")?;
        let first: Option<usize> = self.integer_entry(def.body, b"First")?;
        let (Some(count), Some(first)) = (count, first) else {
            return Ok(());
        };
        for decoded in variants {
            let buffer = self.buffers.len();
            self.buffers.push(Cow::Owned(decoded));
            self.members_of(buffer, count, first)?;
        }
        Ok(())
    }

    /// The offset table of an object stream, read like the interpreter does.
    fn members_of(&mut self, buffer: usize, count: u64, first: usize) -> Result<(), Refusal> {
        let mut position = 0;
        let mut last = None;
        for _ in 0..count {
            let span = self.span(At {
                buffer,
                position: 0,
            });
            position = span.trivia(position)?;
            let Some((number, after)) = span.unsigned(position)? else {
                break;
            };
            let after = span.trivia(after)?;
            let Some((relative, after)) = span.unsigned(after)? else {
                break;
            };
            position = after;
            let Ok(number) = u32::try_from(number) else {
                break;
            };
            let relative = usize::try_from(relative)
                .map_err(|_| Refusal::Structure("object stream member offset out of range"))?;
            let offset = first.checked_add(relative).ok_or(Refusal::Structure(
                "object stream member offset out of range",
            ))?;
            let member = if offset < span.data.len() && last.is_none_or(|last| offset > last) {
                let start = span.trivia(offset)?;
                let (outcome, depth) = span.object_work(start)?;
                Some((start, outcome.position(), depth))
            } else {
                None
            };
            self.meter.charge(MEMBER_BYTES)?;
            let Some((start, end, depth)) = member else {
                continue;
            };
            last = Some(start);
            self.meter.charge(RECORD_BYTES)?;
            self.meter.charge_bytes(end - start, depth)?;
            let cost = object_cost(end - start, depth);
            self.defs.entry(number).or_default().push(Def {
                body: At {
                    buffer,
                    position: start,
                },
                cost,
                stream: None,
            });
        }
        Ok(())
    }

    /// The most a lookup of `number` reads: any definition with that
    /// number, and whatever its cross-reference offsets point at.
    fn lookup_costs(&mut self) -> Result<HashMap<u32, u64>, Refusal> {
        self.meter.charge_bytes(
            self.defs.len().saturating_add(self.xref.len()),
            XREF_ENTRY_BYTES,
        )?;
        let mut costs = HashMap::new();
        for (&number, definitions) in &self.defs {
            let cost = definitions.iter().map(|def| def.cost).max().unwrap_or(0);
            costs.insert(number, cost.saturating_add(LOOKUP_BYTES));
        }
        for &(number, offset) in &self.xref {
            if let Some((_, cost)) = self.headers.get(&offset) {
                let entry = costs.entry(number).or_insert(LOOKUP_BYTES);
                *entry = (*entry).max(cost.saturating_add(LOOKUP_BYTES));
            }
        }
        Ok(costs)
    }

    /// Lookups of every entry and definition: the interpreter reads each one
    /// when the page tree cannot be read (the recovery in `page::read`) and
    /// while it copies the letterhead page's objects.
    fn lookups(&mut self, costs: &HashMap<u32, u64>) -> Result<(), Refusal> {
        let mut total = 0_u64;
        for &(_, offset) in &self.xref {
            let cost = self
                .headers
                .get(&offset)
                .map_or(LOOKUP_BYTES, |(_, cost)| *cost);
            total = total.saturating_add(cost.saturating_mul(2));
        }
        // Object streams are decoded once; their members are parsed anew.
        for &(number, _, _) in &self.members {
            let cost = costs.get(&number).copied().unwrap_or(LOOKUP_BYTES);
            total = total.saturating_add(cost.saturating_mul(2));
        }
        for defs in self.defs.values() {
            for def in defs {
                total = total.saturating_add(def.cost.saturating_mul(2));
            }
        }
        self.meter.charge(total)?;
        Ok(())
    }

    /// Dictionaries a number can resolve to. The parser verifies the ID
    /// when it follows a cross-reference pointer.
    fn dict_bodies(&mut self, number: u32) -> Result<Vec<At>, Refusal> {
        let count = self.defs.get(&number).map_or(0, Vec::len);
        self.meter.charge_bytes(count, LOOKUP_BYTES)?;
        let mut bodies: Vec<At> = self
            .defs
            .get(&number)
            .map(|defs| defs.iter().map(|def| def.body).collect())
            .unwrap_or_default();
        bodies.retain(|body| self.is_dict_at(*body));
        bodies.sort_by_key(|body| (body.buffer, body.position));
        bodies.dedup();
        Ok(bodies)
    }

    /// The page tree: every node and page the interpreter can visit, each with
    /// its lookups, attributes and resources. Pages without resources of
    /// their own count with the largest resources any page-tree node has.
    fn page_tree(&mut self, costs: &HashMap<u32, u64>) -> Result<(), Refusal> {
        // Nodes reached by number: page-tree roots and kids.
        let mut numbers: HashSet<u32> = HashSet::new();
        // Nodes given as direct dictionaries in `/Kids`.
        let mut direct: Vec<At> = Vec::new();
        let mut kids_lists: Vec<At> = Vec::new();
        let bodies: Vec<At> = self
            .defs
            .values()
            .flat_map(|defs| defs.iter().map(|def| def.body))
            .collect();
        for body in &bodies {
            if !self.is_dict_at(*body) {
                continue;
            }
            let slot = self.dict_slot(*body)?;
            if let Some(Value::Reference(root)) = self.slot_entry(slot, b"Pages")? {
                numbers.insert(root);
            }
            if self.slot_entry(slot, b"Kids")?.is_some() {
                kids_lists.push(*body);
            }
        }
        // Direct dictionaries in `/Kids` can hold `/Kids` themselves.
        let mut next = 0;
        while let Some(&node) = kids_lists.get(next) {
            next += 1;
            for (item, buffer) in self.kids(node)? {
                match item {
                    Item::Reference(number) => {
                        numbers.insert(number);
                    }
                    Item::Dict(position) => {
                        let at = At { buffer, position };
                        direct.push(at);
                        if self.entry(at, b"Kids")?.is_some() {
                            kids_lists.push(at);
                        }
                    }
                }
            }
        }
        // The resources a page without its own can inherit.
        let mut inherited = 0_u64;
        for node in kids_lists {
            inherited = inherited.max(self.resources(node, costs)?);
        }
        for number in numbers {
            let lookup = costs
                .get(&number)
                .copied()
                .unwrap_or(LOOKUP_BYTES)
                .saturating_mul(2);
            self.meter.charge(lookup)?;
            for body in self.dict_bodies(number)? {
                let node = self.node(body, costs, inherited)?;
                self.meter.charge(node)?;
            }
        }
        for at in direct {
            let node = self.node(at, costs, inherited)?;
            self.meter.charge(node)?;
        }
        // The recovery in `page::read`: every definition with `/Contents` is a page.
        for body in bodies {
            if self.is_dict_at(body) && self.entry(body, b"Contents")?.is_some() {
                let node = self.node(body, costs, 0)?;
                self.meter.charge(node)?;
            }
        }
        Ok(())
    }

    /// The items of a node's `/Kids`, direct or by reference.
    fn kids(&mut self, node: At) -> Result<Vec<(Item, usize)>, Refusal> {
        let Some((start, _)) = self.dict(node)?.get(b"Kids") else {
            return Ok(Vec::new());
        };
        let span = self.span(node);
        let mut arrays = Vec::new();
        if span.starts_with(start, b"[") {
            arrays.push(At {
                buffer: node.buffer,
                position: start,
            });
        } else if let Some((number, _)) = span.reference(start)? {
            for (value, body) in self.resolve(Value::Reference(number))? {
                if matches!(value, Value::Array(_)) {
                    arrays.push(body);
                }
            }
        }
        let mut items = Vec::new();
        for array in arrays {
            // A shared indirect /Kids array is read again for each parent.
            let span = self.span(array);
            let end = span.object(array.position)?.position();
            self.meter.charge_bytes(end - array.position, 1)?;
            let data = self.buffers.get(array.buffer).ok_or(Refusal::Budget)?;
            let span = Span::new(data, array.position, self.meter.left());
            let found = span.array_items(array.position, &mut self.meter, RECORD_BYTES)?;
            items.extend(found.into_iter().map(|item| (item, array.buffer)));
        }
        Ok(items)
    }

    /// One visit of a page-tree node: reading it, its attributes, and for a
    /// page its resources (or the inherited ones) and its list entry.
    fn node(&mut self, at: At, costs: &HashMap<u32, u64>, inherited: u64) -> Result<u64, Refusal> {
        let slot = self.dict_slot(at)?;
        let end = self
            .dicts
            .get(slot)
            .map_or(at.position, |dict| dict.outcome.position());
        let mut cost = u64::try_from(end - at.position)
            .unwrap_or(u64::MAX)
            .saturating_mul(2)
            .saturating_add(PAGE_BYTES);
        for key in [
            &b"MediaBox"[..],
            b"CropBox",
            b"Rotate",
            b"Resources",
            b"Kids",
            b"Type",
        ] {
            if let Some(Value::Reference(number)) = self.slot_entry(slot, key)? {
                cost = cost.saturating_add(costs.get(&number).copied().unwrap_or(LOOKUP_BYTES));
            }
        }
        let pages = self.slot_entry(slot, b"Kids")?.is_some();
        let own = self.resources(at, costs)?;
        let has_own = self.slot_entry(slot, b"Resources")?.is_some();
        cost = cost.saturating_add(if has_own || pages { own } else { inherited });
        Ok(cost)
    }

    /// What `Resources::new` reads for a page with the resources of the
    /// node at `at`: each of the seven categories, looked up anew.
    fn resources(&mut self, at: At, costs: &HashMap<u32, u64>) -> Result<u64, Refusal> {
        let Some(value) = self.entry(at, b"Resources")? else {
            return Ok(0);
        };
        let mut dicts = Vec::new();
        let mut cost = 0_u64;
        match value {
            Value::Dict(position) => {
                cost = self.entry_length(at, b"Resources")?;
                dicts.push(At {
                    buffer: at.buffer,
                    position,
                });
            }
            Value::Reference(number) => {
                cost = costs.get(&number).copied().unwrap_or(LOOKUP_BYTES);
                dicts = self.dict_bodies(number)?;
            }
            _ => {}
        }
        let mut categories = 0_u64;
        for dict in dicts {
            let mut sum = 0_u64;
            for key in RESOURCE_KEYS {
                sum = sum.saturating_add(match self.entry(dict, key)? {
                    Some(Value::Reference(number)) => {
                        costs.get(&number).copied().unwrap_or(LOOKUP_BYTES)
                    }
                    Some(_) => self.entry_length(dict, key)?,
                    None => 0,
                });
            }
            categories = categories.max(sum);
        }
        Ok(cost.saturating_add(categories))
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

/// A compressed object cannot supply the instructions for decoding its own
/// stream. Require direct filter and predictor data so the preflight context
/// and the populated parser context agree.
fn check_object_stream_fields(dict: &Dict, meter: &mut Meter) -> Result<(), Refusal> {
    const INDIRECT: Refusal = Refusal::Structure("indirect object stream filter or parameters");

    for key in [&b"N"[..], b"First", b"F", b"Filter", b"DP", b"DecodeParms"] {
        if dict.get_ref(key).is_some() {
            return Err(INDIRECT);
        }
        if let Some(params) = dict.get::<Dict>(key) {
            check_predictor_fields(&params, INDIRECT)?;
        }
        if let Some(array) = dict.get::<Array>(key) {
            for item in array.raw_iter() {
                meter.charge(RECORD_BYTES)?;
                match item {
                    MaybeRef::Ref(_) => return Err(INDIRECT),
                    MaybeRef::NotRef(Object::Dict(params)) => {
                        check_predictor_fields(&params, INDIRECT)?;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn check_predictor_fields(dict: &Dict, refusal: Refusal) -> Result<(), Refusal> {
    for key in [
        &b"Predictor"[..],
        b"Colors",
        b"BitsPerComponent",
        b"Columns",
        b"EarlyChange",
    ] {
        if dict.get_ref(key).is_some() {
            return Err(refusal);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn find_matches_a_comparison_at_every_position() {
        let data = b"xxrefxref endstreamendstrea xref\nendstream xre";
        for needle in [&b"xref"[..], b"endstream", b"trailer", b"x", b"re"] {
            for from in 0..=data.len() + 1 {
                let expected = data.get(from..).and_then(|rest| {
                    rest.windows(needle.len())
                        .position(|window| window == needle)
                        .map(|position| from + position)
                });
                assert_eq!(find(data, from, needle), expected, "{needle:?} from {from}");
            }
        }
    }
}
