//! The work hayro-syntax 0.9 can spend on a PDF file, measured before it
//! reads the file (07 – Security, D-14).
//!
//! hayro-syntax reads lazily and without limits. Its costs grow with more
//! than the size of a file:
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
//!   (see [`super::decode`]).
//!
//! The model counts each as bytes read, decoded or allocated, always as at
//! least what hayro-syntax spends: it charges every position where the
//! repair scan *could* start reading (every `<<`, every object header),
//! takes every object definition, cross-reference entry and object-stream
//! member the file contains as a candidate for a lookup (the largest object
//! a number can resolve to counts), and treats every page-tree node as
//! looked up, with the largest inherited resources. Valid files cost a few
//! times their size; files built to make hayro-syntax spin exceed the budget
//! here, after work bounded by the budget itself.

use std::collections::{HashMap, HashSet};

use super::decode::{self, Filter, Params, Refusal};
use super::lexer::{Entry, Item, Outcome, Span, Value};
use super::meter::{Exceeded, Meter};

/// Memory of a `Page` in hayro-syntax's page list, with its resources.
const PAGE_BYTES: u64 = 1024;
/// Memory of an entry in hayro-syntax's cross-reference map (and ours).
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
    b"N",
    b"First",
];

/// The resource categories hayro-syntax's `Resources::new` reads for every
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

fn keep(key: &[u8]) -> bool {
    KEYS.contains(&key) || RESOURCE_KEYS.contains(&key)
}

/// The work hayro-syntax can spend on `data`, at most `cap`.
///
/// # Errors
///
/// [`Refusal::Budget`] beyond `cap`, [`Refusal::Predictor`] for stream
/// parameters that abort hayro-syntax.
pub(super) fn parse_work(data: &[u8], cap: u64) -> Result<u64, Refusal> {
    let passes = if find(data, 0, b"Encrypt").is_some() { 2 } else { 1 };
    let mut model = Model {
        meter: Meter::new(cap),
        passes,
        buffers: vec![data.to_vec()],
        dicts: HashMap::new(),
        defs: HashMap::new(),
        headers: HashMap::new(),
        xref: Vec::new(),
        members: Vec::new(),
        containers: HashSet::new(),
    };
    model.run()?;
    Ok(model.meter.used())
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
    /// The end of the longest data hayro-syntax can take.
    end: usize,
}

struct Model {
    meter: Meter,
    /// How often the repair scan runs: twice for files with `/Encrypt`.
    passes: u64,
    /// The file, then the decoded object streams.
    buffers: Vec<Vec<u8>>,
    /// Dictionaries read so far: their entries with [`KEYS`] and where
    /// reading them ended.
    dicts: HashMap<At, (Vec<Entry>, Outcome)>,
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
}

impl Model {
    fn run(&mut self) -> Result<(), Refusal> {
        let length = self.buffers.first().map_or(0, Vec::len);
        // Hashing, the version, the cross-reference data.
        self.meter.charge_bytes(length, 2)?;
        self.scan()?;
        self.xref_tables()?;
        self.streams()?;
        let offsets = self.offsets()?;
        self.lookups(&offsets)?;
        self.page_tree(&offsets)?;
        Ok(())
    }

    fn data(&self, buffer: usize) -> &[u8] {
        self.buffers.get(buffer).map_or(&[], Vec::as_slice)
    }

    fn span(&self, at: At) -> Span<'_> {
        Span::new(self.data(at.buffer), at.position, self.meter.left())
    }

    /// The repair scan as an upper bound, and the object definitions.
    fn scan(&mut self) -> Result<(), Refusal> {
        let passes = self.passes;
        let length = self.data(0).len();
        let mut position = 0;
        while position < length {
            let byte = self.data(0).get(position).copied().unwrap_or_default();
            let next = self.data(0).get(position + 1).copied();
            if byte == b'<' && next == Some(b'<') {
                // A probe, read again when it has `/Root` or `/Type`.
                let at = At {
                    buffer: 0,
                    position,
                };
                let end = self.dict(at)?.1.position();
                self.meter.charge_bytes(end - position, 2 * passes)?;
            } else if byte.is_ascii_digit()
                && (position == 0
                    || !self
                        .data(0)
                        .get(position - 1)
                        .is_some_and(u8::is_ascii_digit))
            {
                self.header(position, passes)?;
            }
            position += 1;
        }
        Ok(())
    }

    /// A possible object header at `position`: the attempt and, when it
    /// is one, the object after it.
    fn header(&mut self, position: usize, passes: u64) -> Result<(), Refusal> {
        let at = At {
            buffer: 0,
            position,
        };
        let (found, reached) = self.span(at).header(position)?;
        self.meter.charge_bytes(reached - position, passes)?;
        let Some((number, after)) = found else {
            return Ok(());
        };
        let span = self.span(at);
        let body = span.trivia(after)?;
        let end = span.object(body)?.position();
        let mut stream = None;
        if span.starts_with(body, b"<<") {
            let after_dict = span.trivia(end)?;
            if span.starts_with(after_dict, b"stream") {
                let start = after_dict + 6;
                let start = if span.starts_with(start, b"\r\n") {
                    start + 2
                } else if span.starts_with(start, b"\n") || span.starts_with(start, b"\r") {
                    start + 1
                } else {
                    start
                };
                stream = Some(StreamData { start, end: start });
            }
        }
        self.meter.charge_bytes(end - position, passes)?;
        self.meter.charge(RECORD_BYTES)?;
        let body = At {
            buffer: 0,
            position: body,
        };
        let mut cost = u64::try_from(end - position)
            .unwrap_or(u64::MAX)
            .saturating_add(LOOKUP_BYTES);
        if stream.is_none() {
            cost = cost.saturating_add(8);
        }
        self.defs.entry(number).or_default().push(Def { body, cost, stream });
        self.headers.insert(position, (number, cost));
        Ok(())
    }

    /// The dictionary at `at`, read once.
    fn dict(&mut self, at: At) -> Result<&(Vec<Entry>, Outcome), Refusal> {
        if !self.dicts.contains_key(&at) {
            let read = self.span(at).dict(at.position, keep)?;
            self.meter.charge(RECORD_BYTES)?;
            self.dicts.insert(at, read);
        }
        self.dicts.get(&at).ok_or(Refusal::Budget)
    }

    /// The value of `key` in the dictionary at `at`.
    fn entry(&mut self, at: At, key: &[u8]) -> Result<Option<Value>, Refusal> {
        let span = self
            .dict(at)?
            .0
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| (entry.start, entry.end));
        let Some((start, _)) = span else {
            return Ok(None);
        };
        let mut items = MAX_ITEMS;
        let value = self.span(at).read_value(start, &mut items)?;
        self.meter.charge_bytes(MAX_ITEMS - items, RECORD_BYTES)?;
        Ok(Some(value))
    }

    /// The span length of the value of `key` in the dictionary at `at`.
    fn entry_length(&mut self, at: At, key: &[u8]) -> Result<u64, Refusal> {
        Ok(self
            .dict(at)?
            .0
            .iter()
            .find(|entry| entry.key == key)
            .map_or(0, |entry| {
                u64::try_from(entry.end - entry.start).unwrap_or(u64::MAX)
            }))
    }

    /// The values `value` stands for: itself, or the bodies of the
    /// definitions a reference can resolve to.
    fn resolve(&mut self, value: Value) -> Result<Vec<(Value, At)>, Refusal> {
        let Value::Reference(number) = value else {
            return Ok(Vec::new());
        };
        let bodies: Vec<At> = self
            .defs
            .get(&number)
            .map(|defs| defs.iter().map(|def| def.body).collect())
            .unwrap_or_default();
        let mut values = Vec::with_capacity(bodies.len());
        for body in bodies {
            let mut items = MAX_ITEMS;
            let value = self.span(body).read_value(body.position, &mut items)?;
            self.meter.charge_bytes(MAX_ITEMS - items, RECORD_BYTES)?;
            values.push((value, body));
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
            let (entries, read) = self.xref_table(from)?;
            self.meter
                .charge_bytes(read, 20 + XREF_ENTRY_BYTES)?;
            self.xref.extend(entries);
        }
        Ok(())
    }

    /// The entries of the table after an `xref` keyword ending at `from`,
    /// and how many entries were read.
    fn xref_table(&self, from: usize) -> Result<(Vec<(u32, usize)>, usize), Refusal> {
        let span = self.span(At {
            buffer: 0,
            position: from,
        });
        let mut entries = Vec::new();
        let mut read = 0_usize;
        let mut position = from;
        loop {
            position = skip_white(span.data, position);
            let Some((start, after)) = span.unsigned(position)? else {
                break;
            };
            let after = skip_white(span.data, after);
            let Some((count, after)) = span.unsigned(after)? else {
                break;
            };
            position = skip_white(span.data, after);
            for index in 0..count {
                let Some(entry) = span.data.get(position..position + 20) else {
                    break;
                };
                read += 1;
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
        Ok((entries, read))
    }

    /// Stream data, then the cross-reference and object streams hayro-syntax
    /// decodes while it parses.
    fn streams(&mut self) -> Result<(), Refusal> {
        let streams: Vec<(u32, usize)> = self
            .defs
            .iter()
            .flat_map(|(number, defs)| {
                defs.iter()
                    .enumerate()
                    .filter(|(_, def)| def.stream.is_some())
                    .map(|(index, _)| (*number, index))
            })
            .collect();
        for &(number, index) in &streams {
            self.stream_extent(number, index)?;
        }
        // Cross-reference streams first: their entries name object streams.
        for &(number, index) in &streams {
            self.xref_stream(number, index)?;
        }
        for &(number, index) in &streams {
            self.object_stream(number, index)?;
        }
        Ok(())
    }

    fn def(&self, number: u32, index: usize) -> Option<Def> {
        self.defs.get(&number)?.get(index).copied()
    }

    /// Where a stream's data can end: at a `/Length` that is followed by
    /// `endstream`, else at the next `endstream` (hayro-syntax's fallback).
    fn stream_extent(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
        let Some(def) = self.def(number, index) else {
            return Ok(());
        };
        let Some(stream) = def.stream else {
            return Ok(());
        };
        let length = self.entry(def.body, b"Length")?;
        let lengths = self.integers(length)?;
        let left = self.meter.left();
        let data = self.data(0);
        let fallback = find_within(data, stream.start, b"endstream", left)?;
        let mut end = fallback;
        let mut verified = false;
        for length in lengths {
            let Some(candidate) = usize::try_from(length)
                .ok()
                .and_then(|length| stream.start.checked_add(length))
            else {
                continue;
            };
            if candidate <= data.len()
                && data
                    .get(skip_white(data, candidate)..)
                    .is_some_and(|rest| rest.starts_with(b"endstream"))
            {
                verified = true;
                end = end.max(candidate);
            }
        }
        // The fallback searches for `endstream` on every read.
        let search = if verified {
            0
        } else {
            u64::try_from(fallback - stream.start).unwrap_or(u64::MAX)
        };
        self.meter.charge(search)?;
        if let Some(def) = self.defs.get_mut(&number).and_then(|defs| defs.get_mut(index)) {
            def.stream = Some(StreamData {
                start: stream.start,
                end,
            });
            def.cost = def.cost.saturating_add(search);
        }
        Ok(())
    }

    /// The filters of the stream whose dictionary is at `dict`, as every
    /// candidate list hayro-syntax can read (references can resolve to
    /// several definitions).
    fn filters(&mut self, dict: At) -> Result<Vec<Vec<(Filter, Params)>>, Refusal> {
        // hayro-syntax tries `/F` and `/Filter`, a name before an array, and
        // `/DP` before `/DecodeParms`: every value counts as a candidate.
        let mut filters = Vec::new();
        for key in [&b"F"[..], b"Filter"] {
            filters.extend(self.candidates(dict, key)?);
        }
        filters.retain(|value| matches!(value, Value::Name(_) | Value::Array(_)));
        let mut params = Vec::new();
        for key in [&b"DP"[..], b"DecodeParms"] {
            params.extend(self.candidates(dict, key)?);
        }
        params.retain(|value| matches!(value, Value::Dict(_) | Value::Array(_)));
        if params.is_empty() {
            params.push(Value::Other);
        }
        let mut chains = Vec::new();
        for filter in &filters {
            for params in &params {
                chains.push(self.chain(filter, params, dict.buffer)?);
            }
        }
        if chains.is_empty() {
            chains.push(Vec::new());
        }
        Ok(chains)
    }

    /// The value of `key` in the dictionary at `at`, or the values the
    /// definitions it refers to hold.
    fn candidates(&mut self, at: At, key: &[u8]) -> Result<Vec<Value>, Refusal> {
        Ok(match self.entry(at, key)? {
            None => Vec::new(),
            Some(value @ Value::Reference(_)) => self
                .resolve(value)?
                .into_iter()
                .map(|(value, _)| value)
                .collect(),
            Some(value) => vec![value],
        })
    }

    fn chain(
        &mut self,
        filter: &Value,
        params: &Value,
        buffer: usize,
    ) -> Result<Vec<(Filter, Params)>, Refusal> {
        let names: Vec<&[u8]> = match filter {
            Value::Name(name) => vec![name.as_slice()],
            Value::Array(items) => items
                .iter()
                .filter_map(|item| match item {
                    Value::Name(name) => Some(name.as_slice()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let single = matches!(filter, Value::Name(_));
        let mut chain = Vec::new();
        for (index, name) in names.into_iter().enumerate() {
            let params_value = match (single, params) {
                (true, Value::Dict(at)) => Some(*at),
                (false, Value::Array(items)) => match items.get(index) {
                    Some(Value::Dict(at)) => Some(*at),
                    _ => None,
                },
                _ => None,
            };
            let params = match params_value {
                Some(position) => self.params(At { buffer, position })?,
                None => Params::default(),
            };
            if let Some(filter) = Filter::from_name(name) {
                chain.push((filter, params));
            }
        }
        Ok(chain)
    }

    /// Predictor parameters, read like hayro-syntax's typed lookups: values
    /// that do not fit the type fall back to the default.
    fn params(&mut self, at: At) -> Result<Params, Refusal> {
        let span = self.span(at);
        let (entries, _) = span.dict(at.position, |key| {
            matches!(
                key,
                b"Predictor" | b"Colors" | b"BitsPerComponent" | b"Columns" | b"EarlyChange"
            )
        })?;
        let mut values = Vec::with_capacity(entries.len());
        for entry in entries {
            let mut items = 0;
            values.push((entry.key, span.read_value(entry.start, &mut items)?));
        }
        let mut params = Params::default();
        for (key, value) in values {
            let integers = self.integers(Some(value))?;
            // Several candidates: the one that makes the row longest.
            let small = integers
                .iter()
                .filter_map(|value| u8::try_from(*value).ok())
                .max();
            match key.as_slice() {
                b"Predictor" => params.predictor = small.unwrap_or(1),
                b"Colors" => params.colors = small.unwrap_or(1),
                b"BitsPerComponent" => params.bits = small.unwrap_or(8),
                b"EarlyChange" => params.early_change = small.is_none_or(|value| value != 0),
                b"Columns" => {
                    params.columns = integers
                        .iter()
                        .filter_map(|value| usize::try_from(*value).ok())
                        .max()
                        .unwrap_or(1);
                }
                _ => {}
            }
        }
        Ok(params)
    }

    /// Decodes the data of a stream definition through every candidate
    /// filter list and keeps the longest output, counting all of it.
    fn decode(&mut self, def: Def, collect: bool) -> Result<Vec<u8>, Refusal> {
        let Some(stream) = def.stream else {
            return Ok(Vec::new());
        };
        let chains = self.filters(def.body)?;
        let Self { meter, buffers, .. } = self;
        let raw = buffers
            .first()
            .and_then(|data| data.get(stream.start..stream.end))
            .unwrap_or_default();
        let mut longest = Vec::new();
        for chain in chains {
            let mut output = Vec::new();
            if decode::is_copy(&chain) {
                // Unfiltered (or only decrypted) data is copied.
                meter.charge_bytes(raw.len(), 1)?;
                if collect {
                    output = raw.to_vec();
                }
            } else {
                decode::measure(raw, &chain, meter, collect.then_some(&mut output))?;
            }
            if output.len() >= longest.len() {
                longest = output;
            }
        }
        Ok(longest)
    }

    /// A cross-reference stream: decoded when `/W` and `/Size` are direct
    /// values hayro-syntax accepts; its entries are recorded.
    fn xref_stream(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
        let Some(def) = self.def(number, index) else {
            return Ok(());
        };
        let widths = match self.entry(def.body, b"W")? {
            Some(Value::Array(items)) if items.len() == 3 => items
                .iter()
                .map(|item| item.integer().and_then(|value| u8::try_from(value).ok()))
                .collect::<Option<Vec<u8>>>(),
            _ => None,
        };
        let Some([type_width, offset_width, last_width]) =
            widths.and_then(|widths| <[u8; 3]>::try_from(widths).ok())
        else {
            return Ok(());
        };
        if offset_width == 0 || offset_width > 8 {
            return Ok(());
        }
        let size = self
            .entry(def.body, b"Size")?
            .and_then(|value| value.integer())
            .and_then(|value| u32::try_from(value).ok());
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
        let decoded = self.decode(def, true)?;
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
                let kind = if type_width == 0 { Some(1) } else { take(1) };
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
                    _ => break 'sections,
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
        let typed = self.entry(def.body, b"Type")? == Some(Value::Name(b"ObjStm".to_vec()));
        if !typed && !self.containers.contains(&number) {
            return Ok(());
        }
        let before = self.meter.used();
        let decoded = self.decode(def, true)?;
        if typed {
            // The repair scan reads the stream with its fallback search and
            // decodes it again.
            let work = self.meter.used().saturating_sub(before).saturating_add(def.cost);
            self.meter.charge(work.saturating_mul(self.passes))?;
        }
        let counts = self.entry(def.body, b"N")?;
        let counts = self.integers(counts)?;
        let firsts = self.entry(def.body, b"First")?;
        let firsts = self.integers(firsts)?;
        let buffer = self.buffers.len();
        self.buffers.push(decoded);
        for &count in &counts {
            for &first in &firsts {
                let (Ok(count), Ok(first)) = (u64::try_from(count), usize::try_from(first)) else {
                    continue;
                };
                self.members_of(buffer, count, first)?;
            }
        }
        Ok(())
    }

    /// The offset table of an object stream, read like hayro-syntax does.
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
            let member = match usize::try_from(relative)
                .ok()
                .and_then(|relative| first.checked_add(relative))
            {
                Some(offset)
                    if offset < span.data.len() && last.is_none_or(|last| offset > last) =>
                {
                    let start = span.trivia(offset)?;
                    Some((start, span.object(start)?.position()))
                }
                _ => None,
            };
            self.meter.charge(MEMBER_BYTES)?;
            let Some((start, end)) = member else {
                continue;
            };
            last = Some(start);
            self.meter.charge(RECORD_BYTES)?;
            let cost = u64::try_from(end - start)
                .unwrap_or(u64::MAX)
                .saturating_add(LOOKUP_BYTES);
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
    fn lookup_cost(&self, number: u32, offsets: &HashMap<u32, Vec<usize>>) -> u64 {
        let defined = self
            .defs
            .get(&number)
            .map_or(0, |defs| defs.iter().map(|def| def.cost).max().unwrap_or(0));
        let pointed = offsets.get(&number).map_or(0, |offsets| {
            offsets
                .iter()
                .filter_map(|offset| self.headers.get(offset).map(|(_, cost)| *cost))
                .max()
                .unwrap_or(0)
        });
        defined.max(pointed).saturating_add(LOOKUP_BYTES)
    }

    /// Lookups of every entry and definition: hayro-syntax reads each one
    /// when the page tree cannot be read (`new_brute_force`) and while it
    /// copies the letterhead page's objects.
    fn lookups(&mut self, offsets: &HashMap<u32, Vec<usize>>) -> Result<(), Refusal> {
        let mut total = 0_u64;
        for &(_, offset) in &self.xref {
            let cost = self.headers.get(&offset).map_or(LOOKUP_BYTES, |(_, cost)| *cost);
            total = total.saturating_add(cost.saturating_mul(2));
        }
        // Object streams are decoded once; their members are parsed anew.
        for &(number, _, _) in &self.members {
            let cost = self.lookup_cost(number, offsets);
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

    /// Cross-reference offsets by object number.
    fn offsets(&mut self) -> Result<HashMap<u32, Vec<usize>>, Refusal> {
        let mut offsets: HashMap<u32, Vec<usize>> = HashMap::new();
        for &(number, offset) in &self.xref {
            offsets.entry(number).or_default().push(offset);
        }
        self.meter
            .charge_bytes(self.xref.len(), XREF_ENTRY_BYTES)?;
        Ok(offsets)
    }

    /// Dictionaries a number can resolve to: definitions with that number
    /// and whatever its cross-reference offsets point at.
    fn dict_bodies(&self, number: u32, offsets: &HashMap<u32, Vec<usize>>) -> Vec<At> {
        let mut bodies: Vec<At> = self
            .defs
            .get(&number)
            .map(|defs| defs.iter().map(|def| def.body).collect())
            .unwrap_or_default();
        if let Some(offsets) = offsets.get(&number) {
            for offset in offsets {
                if let Some((other, _)) = self.headers.get(offset)
                    && let Some(defs) = self.defs.get(other)
                {
                    bodies.extend(
                        defs.iter()
                            .filter(|def| def.body.buffer == 0)
                            .map(|def| def.body),
                    );
                }
            }
        }
        bodies.retain(|body| {
            self.data(body.buffer)
                .get(body.position..)
                .is_some_and(|rest| rest.starts_with(b"<<"))
        });
        bodies.sort_by_key(|body| (body.buffer, body.position));
        bodies.dedup();
        bodies
    }

    /// The page tree: every node and page hayro-syntax can visit, each with
    /// its lookups, attributes and resources. Pages without resources of
    /// their own count with the largest resources any page-tree node has.
    fn page_tree(&mut self, offsets: &HashMap<u32, Vec<usize>>) -> Result<(), Refusal> {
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
            if !self
                .data(body.buffer)
                .get(body.position..)
                .is_some_and(|rest| rest.starts_with(b"<<"))
            {
                continue;
            }
            if let Some(Value::Reference(root)) = self.entry(*body, b"Pages")? {
                numbers.insert(root);
            }
            if self.entry(*body, b"Kids")?.is_some() {
                kids_lists.push(*body);
            }
        }
        // Direct dictionaries in `/Kids` can hold `/Kids` themselves.
        let mut next = 0;
        while let Some(&node) = kids_lists.get(next) {
            next += 1;
            for item in self.kids(node)? {
                self.meter.charge(RECORD_BYTES)?;
                match item {
                    Item::Reference(number) => {
                        numbers.insert(number);
                    }
                    Item::Dict(position) => {
                        let at = At {
                            buffer: node.buffer,
                            position,
                        };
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
        for node in kids_lists.clone() {
            inherited = inherited.max(self.resources(node, offsets)?);
        }
        for number in numbers {
            let mut node = 0_u64;
            for body in self.dict_bodies(number, offsets) {
                node = node.max(self.node(body, offsets, inherited)?);
            }
            let lookup = self.lookup_cost(number, offsets).saturating_mul(2);
            self.meter.charge(node.saturating_add(lookup))?;
        }
        for at in direct {
            let node = self.node(at, offsets, inherited)?;
            self.meter.charge(node)?;
        }
        // `new_brute_force`: every definition with `/Contents` is a page.
        for body in bodies {
            if self
                .data(body.buffer)
                .get(body.position..)
                .is_some_and(|rest| rest.starts_with(b"<<"))
                && self.entry(body, b"Contents")?.is_some()
            {
                let node = self.node(body, offsets, 0)?;
                self.meter.charge(node)?;
            }
        }
        Ok(())
    }

    /// The items of a node's `/Kids`, direct or by reference.
    fn kids(&mut self, node: At) -> Result<Vec<Item>, Refusal> {
        let Some(start) = self
            .dict(node)?
            .0
            .iter()
            .find(|entry| entry.key == b"Kids")
            .map(|entry| entry.start)
        else {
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
            let (found, _) = self.span(array).array_items(array.position)?;
            items.extend(found);
        }
        Ok(items)
    }

    /// One visit of a page-tree node: reading it, its attributes, and for a
    /// page its resources (or the inherited ones) and its list entry.
    fn node(
        &mut self,
        at: At,
        offsets: &HashMap<u32, Vec<usize>>,
        inherited: u64,
    ) -> Result<u64, Refusal> {
        let end = self.dict(at)?.1.position();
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
            if let Some(Value::Reference(number)) = self.entry(at, key)? {
                cost = cost.saturating_add(self.lookup_cost(number, offsets));
            }
        }
        let pages = self.entry(at, b"Kids")?.is_some();
        let own = self.resources(at, offsets)?;
        let has_own = self.entry(at, b"Resources")?.is_some();
        cost = cost.saturating_add(if has_own || pages { own } else { inherited });
        Ok(cost)
    }

    /// What `Resources::new` reads for a page with the resources of the
    /// node at `at`: each of the seven categories, looked up anew.
    fn resources(&mut self, at: At, offsets: &HashMap<u32, Vec<usize>>) -> Result<u64, Refusal> {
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
                cost = self.lookup_cost(number, offsets);
                dicts = self.dict_bodies(number, offsets);
            }
            _ => {}
        }
        let mut categories = 0_u64;
        for dict in dicts {
            let mut sum = 0_u64;
            for key in RESOURCE_KEYS {
                sum = sum.saturating_add(match self.entry(dict, key)? {
                    Some(Value::Reference(number)) => self.lookup_cost(number, offsets),
                    Some(_) => self.entry_length(dict, key)?,
                    None => 0,
                });
            }
            categories = categories.max(sum);
        }
        Ok(cost.saturating_add(categories))
    }
}

/// The first occurrence of `needle` from `from`, searched within `budget`
/// bytes; the end of the data when there is none.
fn find_within(data: &[u8], from: usize, needle: &[u8], budget: u64) -> Result<usize, Exceeded> {
    let span = Span::new(data, from, budget);
    let window = data.get(from..span.end.saturating_add(needle.len()).min(data.len()));
    match window.and_then(|window| find(window, 0, needle)) {
        Some(found) => Ok(from + found),
        None if span.end < data.len() => Err(Exceeded),
        None => Ok(data.len()),
    }
}

/// The first occurrence of `needle` from `from`.
fn find(data: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let rest = data.get(from..)?;
    rest.windows(needle.len())
        .position(|window| window == needle)
        .map(|position| from + position)
}

fn skip_white(data: &[u8], mut position: usize) -> usize {
    while data
        .get(position)
        .is_some_and(|byte| super::lexer::is_white(*byte))
    {
        position += 1;
    }
    position
}
