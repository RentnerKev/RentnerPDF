//! Helpers for strings and numbers that JavaScript writes in bulk.
//!
//! JavaScript knows string lengths in UTF-16 code units for free, so encoders
//! join many strings, encode them once and send UTF-16 end offsets. Rust
//! converts those to byte offsets in one pass (none for ASCII-only text).

use std::borrow::Cow;

use crate::error::DecodeError;

/// Converts cumulative UTF-16 end offsets into byte offsets. ASCII-only text
/// has identical offsets, so the input is reused without a pass.
pub(crate) fn utf8_ends<'a>(
    text: &str,
    utf16_ends: &'a [u32],
) -> Result<Cow<'a, [u32]>, DecodeError> {
    if utf16_ends.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err(DecodeError::new("string offsets must not decrease"));
    }
    let total = utf16_ends.last().map_or(0, |&end| end as usize);
    if text.len() == total {
        // UTF-8 length equals UTF-16 length only for pure ASCII.
        return Ok(Cow::Borrowed(utf16_ends));
    }
    let mut ends = Vec::with_capacity(utf16_ends.len());
    let mut chars = text.char_indices();
    let mut units = 0_usize;
    let mut byte = 0_usize;
    for &target in utf16_ends {
        let target = target as usize;
        while units < target {
            let Some((index, character)) = chars.next() else {
                return Err(DecodeError::new("string offsets exceed the channel text"));
            };
            units += character.len_utf16();
            byte = index + character.len_utf8();
        }
        if units != target {
            return Err(DecodeError::new("string offset splits a surrogate pair"));
        }
        let byte = u32::try_from(byte).map_err(|_| DecodeError::new("channel text too large"))?;
        ends.push(byte);
    }
    if byte != text.len() {
        return Err(DecodeError::new("channel text has trailing bytes"));
    }
    Ok(Cow::Owned(ends))
}

/// Slices `count` strings starting at string index `at`.
#[cfg(feature = "columnar")]
pub(crate) fn slice_strings<'a>(
    text: &'a str,
    ends: &[u32],
    at: usize,
    count: usize,
) -> Result<Vec<Cow<'a, str>>, String> {
    let last = at
        .checked_add(count)
        .filter(|&last| last <= ends.len())
        .ok_or("text column reference out of range")?;
    let mut start = if at == 0 { 0 } else { ends[at - 1] as usize };
    let mut values = Vec::with_capacity(count);
    for &end in &ends[at..last] {
        let end = end as usize;
        let value = text
            .get(start..end)
            .ok_or("string offset is not a character boundary")?;
        values.push(Cow::Borrowed(value));
        start = end;
    }
    Ok(values)
}
