//! Discriminated IR objects preserve the source path for the common leading
//! `t` case. The legacy buffered forms report payload errors at the aggregate.

use std::collections::{BTreeMap, btree_map::Entry};

use crate::decode::wire::{BufferedValue, Keyword, ReadError, ReadJson, Reader};

pub(super) fn read<T, K: ReadJson>(
    reader: &mut Reader<'_>,
    payload: impl FnOnce(K, &mut Reader<'_>) -> Result<T, ReadError>,
) -> Result<T, ReadError> {
    let first = reader.scan_object(|probe| {
        if probe.next_field()?.as_deref() != Some("t") {
            return Ok(None);
        }
        let position = probe.position();
        let kind = probe.read().map_err(|error| error.field("t"))?;
        Ok(Some((kind, position)))
    })?;
    if let Some((kind, position)) = first {
        return reader.without(position, |reader| payload(kind, reader));
    }

    // Late tags originally buffered fields in a JSON map. Keep that
    // normalization and duplicate detection for existing inputs.
    let (kind, fields) = reader.object(|reader| {
        let mut fields = BTreeMap::new();
        let mut kind = None;
        while let Some(key) = reader.next_field()? {
            if key == "t" {
                if kind.is_some() {
                    return Err(reader.error("duplicate field `t`").field("t"));
                }
                kind = Some(reader.read().map_err(|error| error.field("t"))?);
            } else {
                let value = reader.buffered_value().map_err(|error| error.field(&key))?;
                match fields.entry(key) {
                    Entry::Vacant(entry) => {
                        entry.insert(value);
                    }
                    Entry::Occupied(entry) => return Err(reader.duplicate_field(entry.key())),
                }
            }
        }
        let kind = kind.ok_or_else(|| reader.error("missing field `t`"))?;
        Ok((kind, fields))
    })?;
    let mut text = String::new();
    BufferedValue::write_object(&fields, &mut text);
    let mut buffered = Reader::new(text.as_bytes());
    payload(kind, &mut buffered).map_err(|error| error.at_aggregate(reader.position(), false))
}

/// Form fields and text placeholders were always buffered. Their tag is a
/// string. Positional form fields have the tag as their first element.
pub(super) fn read_buffered<T, K: Keyword>(
    reader: &mut Reader<'_>,
    tag: &'static str,
    payload: impl FnOnce(K, &mut Reader<'_>) -> Result<T, ReadError>,
) -> Result<T, ReadError> {
    let mut probe = *reader;
    let (kind, position) = if probe.peek() == Some(b'[') {
        probe.array(|probe| {
            if !probe.next_item()? {
                return Err(probe.error(format!("missing field `{tag}`")));
            }
            let position = probe.position();
            let kind = string_kind(probe).map_err(|error| error.index(0))?;
            while probe.next_item()? {
                probe.buffered_value()?;
            }
            Ok((kind, position))
        })?
    } else {
        probe.object(|probe| {
            let mut found = None;
            while let Some(key) = probe.next_field()? {
                if key == tag {
                    if found.is_some() {
                        return Err(probe.error(format!("duplicate field `{tag}`")).field(tag));
                    }
                    let position = probe.position();
                    let kind = string_kind(probe).map_err(|error| error.field(tag))?;
                    found = Some((kind, position));
                } else {
                    probe.buffered_value()?;
                }
            }
            found.ok_or_else(|| probe.error(format!("missing field `{tag}`")))
        })?
    };
    reader
        .without(position, |reader| payload(kind, reader))
        // Form field payload errors used to point at the enclosing formFields list.
        .map_err(|error| error.at_aggregate(probe.position(), tag == "type"))
}

fn string_kind<K: Keyword>(reader: &mut Reader<'_>) -> Result<K, ReadError> {
    let kind = reader.string()?;
    K::from_keyword(&kind).map_err(|message| reader.error(message))
}
