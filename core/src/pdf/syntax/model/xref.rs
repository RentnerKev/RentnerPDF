//! Predicts the work for the cross-reference sections.

use super::{At, Model, XREF_ENTRY_BYTES, find};
use crate::pdf::syntax::decode::Refusal;
use crate::pdf::syntax::lexer::{Span, Value};
use crate::pdf::syntax::meter::Meter;

impl<'a> Model<'a> {
    /// Also consider the exact offsets used to open cross-reference streams.
    pub(super) fn xref_headers(&mut self) -> Result<(), Refusal> {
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

    pub(super) fn header_at_offset(&mut self, offset: u64) -> Result<(), Refusal> {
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

    /// Classic cross-reference tables after every `xref` keyword.
    pub(super) fn xref_tables(&mut self) -> Result<(), Refusal> {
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
    pub(super) fn xref_table(&self, from: usize) -> Result<(Vec<(u32, usize)>, u64), Refusal> {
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

    /// A cross-reference stream: decoded when `/W` and `/Size` are direct
    /// values the interpreter accepts; its entries are recorded.
    pub(super) fn xref_stream(&mut self, number: u32, index: usize) -> Result<(), Refusal> {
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
}
