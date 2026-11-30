//! Candidate b: JSON for the structure plus a columnar channel for bulk
//! table data.
//!
//! Table columns in the JSON reference the channel as `{"at": n, "len": n}`.
//! Text cells travel as one UTF-8 buffer with cumulative end offsets in
//! UTF-16 code units (the lengths JavaScript knows without encoding each
//! string); integer cells travel as one `Float64Array`.

use std::borrow::Cow;

use crate::buffers::{slice_strings, utf8_ends};
use crate::error::DecodeError;
use crate::ir::{Document, to_int};
use crate::json::decode_with;
use crate::wire::ColumnSource;

/// Bulk table data that travels next to the JSON structure.
#[derive(Debug)]
pub struct Channel<'a> {
    text: &'a str,
    /// Cumulative end byte offset of each string in `text`.
    ends: Cow<'a, [u32]>,
    numbers: &'a [f64],
}

impl<'a> Channel<'a> {
    /// Validates the channel buffers once; references are checked on use.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError`] for invalid UTF-8 or offsets that do not
    /// match the text.
    pub fn new(
        utf8: &'a [u8],
        utf16_ends: &'a [u32],
        numbers: &'a [f64],
    ) -> Result<Self, DecodeError> {
        let text = std::str::from_utf8(utf8)
            .map_err(|_| DecodeError::new("channel text is not valid UTF-8"))?;
        Ok(Self {
            text,
            ends: utf8_ends(text, utf16_ends)?,
            numbers,
        })
    }
}

impl<'a> ColumnSource<'a> for Channel<'a> {
    fn text(&self, at: usize, len: usize) -> Result<Vec<Cow<'a, str>>, String> {
        slice_strings(self.text, &self.ends, at, len)
    }

    fn int(&self, at: usize, len: usize) -> Result<Vec<i64>, String> {
        let numbers = at
            .checked_add(len)
            .and_then(|last| self.numbers.get(at..last))
            .ok_or("integer column reference out of range")?;
        numbers.iter().map(|&number| to_int(number)).collect()
    }
}

/// Decodes the JSON structure and resolves column references against
/// `channel`. Strings borrow from `json` and the channel buffers.
///
/// # Errors
///
/// Returns [`DecodeError`] for malformed JSON, invalid references or an
/// invalid document.
pub fn decode_columnar<'a>(
    json: &'a str,
    channel: &Channel<'a>,
) -> Result<Document<'a>, DecodeError> {
    decode_with(json, Some(channel))
}
