//! Reads the cross-reference tables and streams of a file.

use std::collections::{BTreeMap, HashSet};

#[cfg(feature = "viewer")]
use super::TrailerInfo;
use super::{Directory, Entry, LoadPdfError};
use crate::pdf::syntax::lexer::Span;
#[cfg(feature = "viewer")]
use crate::pdf::syntax::object;
use crate::pdf::syntax::object::{
    Array, Bytes, Context, Dict, FromObject, MaybeRef, Object, identifier, parse,
};

pub(super) fn sections(
    file: &Bytes,
    mut offset: usize,
    mut inspect: impl FnMut(&Dict) -> Result<(), LoadPdfError>,
) -> Result<Directory, LoadPdfError> {
    let mut result = Directory::default();
    let mut visited = HashSet::new();
    let mut first_section = true;
    while visited.insert(offset) {
        let data = file.data();
        let lex = Span::new(data, 0, u64::MAX);
        let start = lex.trivia(offset).map_err(|_| LoadPdfError::Invalid)?;
        let is_classic = data.get(start..).is_some_and(|s| s.starts_with(b"xref"));
        let (mut entries, trailer, xref_stream_obj) = if is_classic {
            let (entries, trailer) = table(file, start).ok_or(LoadPdfError::Invalid)?;
            (entries, trailer, None)
        } else {
            let (entries, trailer, stream_obj) =
                xref_stream(file, start).ok_or(LoadPdfError::Invalid)?;
            (entries, trailer, Some(stream_obj))
        };
        #[cfg(feature = "viewer")]
        if first_section
            && let Some(size) = trailer
                .get::<usize>(b"Size")
                .and_then(|size| u32::try_from(size).ok())
        {
            let mut id = None;
            let _ = object::dictionary_fields(trailer.data(), |key, span| {
                if key.as_ref() == b"ID" && span.len() <= 4096 {
                    id = Some(trailer.data()[span].to_vec());
                }
            });
            result.trailer = Some(TrailerInfo {
                xref_offset: offset,
                is_xref_stream: !is_classic,
                xref_stream_obj,
                size,
                id,
            });
        }
        #[cfg(not(feature = "viewer"))]
        let _ = (first_section, xref_stream_obj);
        first_section = false;
        inspect(&trailer)?;
        if let Some(hybrid) = trailer.get::<usize>(b"XRefStm")
            && visited.insert(hybrid)
        {
            let hstart = lex.trivia(hybrid).map_err(|_| LoadPdfError::Invalid)?;
            let (extra, trailer, _) = xref_stream(file, hstart).ok_or(LoadPdfError::Invalid)?;
            inspect(&trailer)?;
            entries.extend(extra);
        }
        if result.entries.is_empty() {
            result.entries = entries;
        } else {
            for (number, entry) in entries {
                result.entries.entry(number).or_insert(entry);
            }
        }
        result.root = result.root.or_else(|| trailer.get_ref(b"Root"));
        result.info = result.info.or_else(|| trailer.get_ref(b"Info"));
        let Some(prev) = trailer.get::<usize>(b"Prev") else {
            break;
        };
        offset = prev;
    }
    Ok(result)
}

pub(super) fn check_encryption(dict: &Dict) -> Result<(), LoadPdfError> {
    if dict.keys().any(|key| key == b"Encrypt") {
        return Err(LoadPdfError::Encrypted);
    }
    Ok(())
}

type Section = (BTreeMap<u32, Entry>, Dict);

pub(super) fn table(file: &Bytes, start: usize) -> Option<Section> {
    let data = file.data();
    let lex = Span::new(data, 0, u64::MAX);
    let mut pos = start.checked_add(4)?;
    let mut entries = BTreeMap::new();
    loop {
        pos = lex.whitespace(pos).ok()?;
        if data.get(pos..)?.starts_with(b"trailer") {
            let MaybeRef::NotRef(Object::Dict(dict)) =
                parse(file.tail(pos + 7)?, &Context::default(), false)?
            else {
                return None;
            };
            return Some((entries, dict));
        }
        let (first, next) = lex.unsigned(pos).ok()??;
        let (count, next) = lex.unsigned(lex.whitespace(next).ok()?).ok()??;
        pos = lex.whitespace(next).ok()?;
        for number in first..first.checked_add(count)? {
            let row = data.get(pos..pos.checked_add(20)?)?;
            let entry = match row[17] {
                b'n' => Entry::File {
                    offset: ascii_uint(&row[..10])?,
                    generation: ascii_uint(&row[11..16])?.try_into().ok()?,
                },
                b'f' => Entry::Free,
                _ => return None,
            };
            entries.insert(number.try_into().ok()?, entry);
            pos += 20;
        }
    }
}

fn ascii_uint(bytes: &[u8]) -> Option<usize> {
    let mut value = 0usize;
    let mut saw_digit = false;
    for &byte in bytes {
        match byte {
            b'0'..=b'9' => {
                value = value
                    .checked_mul(10)?
                    .checked_add(usize::from(byte - b'0'))?;
                saw_digit = true;
            }
            b' ' | b'\t' if !saw_digit => {}
            b' ' | b'\t' => {
                return bytes
                    .iter()
                    .skip_while(|&&b| b != byte)
                    .all(|&b| matches!(b, b' ' | b'\t'))
                    .then_some(value);
            }
            _ => return None,
        }
    }
    saw_digit.then_some(value)
}

fn direct_uint(value: MaybeRef<Object>) -> Option<usize> {
    let MaybeRef::NotRef(value) = value else {
        return None;
    };
    usize::from_object(value)
}

fn xref_stream(file: &Bytes, offset: usize) -> Option<(BTreeMap<u32, Entry>, Dict, u32)> {
    let (id, body) = identifier(file.data(), offset, b"obj")?;
    let MaybeRef::NotRef(Object::Stream(stream)) =
        parse(file.tail(body)?, &Context::default(), true)?
    else {
        return None;
    };
    let dict = stream.dict();
    let mut widths = dict.get::<Array>(b"W")?.raw_iter().map(direct_uint);
    let widths = [widths.next()??, widths.next()??, widths.next()??];
    if widths.iter().any(|&w| w > 8) {
        return None;
    }
    let stride: usize = widths.iter().sum();
    if stride == 0 {
        return None;
    }
    let size = u32::try_from(dict.get::<usize>(b"Size")?).ok()? as usize;
    let ranges: Vec<usize> = match dict.get::<Array>(b"Index") {
        Some(array) => array.raw_iter().map(direct_uint).collect::<Option<_>>()?,
        None => vec![0, size],
    };
    let data = stream.decoded()?;
    let mut rows = data.chunks_exact(stride);
    let mut entries = BTreeMap::new();
    for pair in ranges.as_chunks::<2>().0 {
        for number in pair[0]..pair[0].checked_add(pair[1])? {
            let mut row = rows.next()?;
            let mut fields = [1u64, 0, 0];
            for (field, width) in fields.iter_mut().zip(widths) {
                let (bytes, tail) = row.split_at(width);
                row = tail;
                if width != 0 {
                    *field = bytes.iter().fold(0u64, |v, &b| (v << 8) | u64::from(b));
                }
            }
            let entry = match fields {
                [0, _, _] => Entry::Free,
                [1, offset, generation] => Entry::File {
                    offset: offset.try_into().ok()?,
                    generation: generation.try_into().ok()?,
                },
                [2, container, slot] => Entry::Member {
                    container: container.try_into().ok()?,
                    slot: slot.try_into().ok()?,
                },
                _ => continue,
            };
            entries.insert(number.try_into().ok()?, entry);
        }
    }
    Some((entries, dict.clone(), id.obj_number))
}
