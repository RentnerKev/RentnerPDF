//! Predicts the work for streams and the objects in them.

use std::borrow::Cow;
use std::collections::HashSet;

use super::{At, Def, MEMBER_BYTES, Model, RECORD_BYTES, object_cost};
use crate::pdf::syntax::content;
use crate::pdf::syntax::decode::{self, Refusal};
use crate::pdf::syntax::lexer::{Outcome, Span, Value};
use crate::pdf::syntax::meter::Meter;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, Object};
use crate::pdf::syntax::stream_end::{Keyword, StreamEnds};

#[derive(Debug, Clone, Copy)]
pub(super) struct StreamData {
    pub(super) start: usize,
    /// End when the length is known during cross-reference loading or repair.
    pub(super) end: usize,
    /// End when a length reference resolves in a populated cross-reference.
    pub(super) resolved_end: Option<usize>,
    pub(super) ambiguous_length: bool,
}

impl<'a> Model<'a> {
    /// Stream data, then the cross-reference and object streams the interpreter
    /// decodes while it parses.
    pub(super) fn streams(&mut self) -> Result<(), Refusal> {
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

    pub(super) fn stream_definitions(&self) -> Vec<(u32, usize)> {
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

    /// Where a stream's data can end: at a `/Length` that is followed by
    /// `endstream`, else at the next `endstream` (the interpreter's fallback).
    pub(super) fn stream_extent(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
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
    pub(super) fn decode(
        &mut self,
        def: Def,
        object_stream: bool,
    ) -> Result<Vec<Vec<u8>>, Refusal> {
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
