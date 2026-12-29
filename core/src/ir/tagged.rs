//! Discriminated IR objects preserve the source path for the common case
//! of a leading tag. The legacy buffered forms report payload errors at the aggregate.

use std::collections::{BTreeMap, btree_map::Entry};

use crate::decode::wire::{BufferedValue, Keyword, ReadError, ReadJson, Reader, read_name};

pub(super) fn read<T, K: ReadJson>(
    reader: &mut Reader<'_>,
    tag: &'static str,
    payload: impl FnOnce(K, &mut Reader<'_>) -> Result<T, ReadError>,
) -> Result<T, ReadError> {
    let mut probe = reader.open_object()?;
    if probe.next_field()?.as_deref() == Some(tag) {
        let kind = probe.read().map_err(|error| error.field(tag))?;
        return reader.continue_object(probe, |reader| payload(kind, reader));
    }

    // Late tags originally buffered fields in a JSON map. Keep that
    // normalization and duplicate detection for existing inputs.
    let (kind, fields) = reader.object(|reader| {
        let mut fields = BTreeMap::new();
        let mut kind = None;
        while let Some(key) = reader.next_field()? {
            if key == tag {
                if kind.is_some() {
                    return Err(reader.duplicate_field(tag));
                }
                kind = Some(reader.read().map_err(|error| error.field(tag))?);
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
        let kind = kind.ok_or_else(|| reader.missing_field(tag))?;
        Ok((kind, fields))
    })?;
    let mut text = String::new();
    BufferedValue::write_object(&fields, &mut text);
    let mut buffered = Reader::new(text.as_bytes());
    payload(kind, &mut buffered).map_err(|error| error.at_aggregate(false))
}

/// Text placeholders were always buffered. Their tag is a string.
/// Positional ones have the tag as their first element.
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
            let kind = read_name(probe).map_err(|error| error.index(0))?;
            while probe.next_item()? {
                probe.skip_buffered()?;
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
                    let kind = read_name(probe).map_err(|error| error.field(tag))?;
                    found = Some((kind, position));
                } else {
                    probe.skip_buffered()?;
                }
            }
            found.ok_or_else(|| probe.error(format!("missing field `{tag}`")))
        })?
    };
    reader
        .without([position, 0, 0], |reader| payload(kind, reader))
        .map_err(|error| error.at_aggregate(false))
}
