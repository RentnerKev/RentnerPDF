//! The columnar channel (D-06): the cells of data-driven tables, sent as
//! three asset buffers next to the IR JSON instead of inside it.
//!
//! - `text`: every text cell of the document, concatenated as UTF-8;
//! - `ends`: one little-endian `u32` per text cell, where it ends in `text`
//!   in UTF-16 code units (JavaScript string lengths); a cell starts where
//!   the previous one ends;
//! - `values`: one little-endian `f64` per number cell, an integer in minor
//!   units within ±(2^53 − 1) or NaN for an empty cell.
//!
//! Columns reference their cells as `{ at, len }` ranges, which decoding
//! checks against the buffer sizes. Taking the channel moves the buffers
//! out of the render's asset list without copying, converts the UTF-16
//! ends to byte offsets in one pass (a plain copy for ASCII text) and
//! validates every value once; cells are then read in place.

use std::borrow::Cow;

use crate::error::{Error, ErrorCode};
use crate::ir::{ChannelRange, DataChannel};
use crate::table::MAX_VALUE;

/// The decoded channel of one render; empty without data tables.
#[derive(Debug, Default)]
pub(crate) struct Channel<'a> {
    text: Cow<'a, str>,
    /// Byte offset in `text` where each text cell ends.
    ends: Vec<u32>,
    /// Little-endian `f64` values, validated.
    values: Cow<'a, [u8]>,
}

/// Bytes per entry of the `ends` buffer.
pub(crate) const END_BYTES: usize = 4;

/// Bytes per entry of the `values` buffer.
pub(crate) const VALUE_BYTES: usize = 8;

fn invalid(message: impl Into<String>, path: &str) -> Error {
    Error::new(ErrorCode::InvalidDocument, message).at(path)
}

impl<'a> Channel<'a> {
    /// Takes the channel's buffers out of `buffers` and validates them.
    /// Decoding has checked that the indices exist and that the column
    /// ranges fit the buffer sizes.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::InvalidDocument`] for text that is not UTF-8, ends that
    /// decrease, pass the end of the text or split a character, and values
    /// that are not safe integers or NaN.
    pub(crate) fn take(
        channel: Option<&DataChannel>,
        buffers: &mut [Cow<'a, [u8]>],
    ) -> Result<Self, Error> {
        let Some(channel) = channel else {
            return Ok(Self::default());
        };
        let mut take = |index: Option<u32>| {
            index
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| buffers.get_mut(index))
                .map(std::mem::take)
                .unwrap_or_default()
        };
        let text = take(channel.text);
        let ends = take(channel.ends);
        let values = take(channel.values);
        let text = match text {
            Cow::Borrowed(text) => std::str::from_utf8(text).map(Cow::Borrowed),
            Cow::Owned(text) => String::from_utf8(text)
                .map(Cow::Owned)
                .map_err(|error| error.utf8_error()),
        }
        .map_err(|error| invalid(format!("the text is not UTF-8: {error}"), "channel.text"))?;
        let ends = byte_ends(&text, &ends)?;
        check_values(&values)?;
        Ok(Self { text, ends, values })
    }

    /// The text of cell `row` of a column's `range`; empty outside it.
    pub(crate) fn text(&self, range: ChannelRange, row: usize) -> &str {
        let Some(index) = entry(range, row) else {
            return "";
        };
        let start = match index.checked_sub(1) {
            Some(previous) => self.ends.get(previous).copied().unwrap_or(0),
            None => 0,
        };
        let end = self.ends.get(index).copied().unwrap_or(start);
        self.text
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    /// The value of cell `row` of a column's `range`; `None` for an empty
    /// cell (NaN) and outside the range.
    pub(crate) fn value(&self, range: ChannelRange, row: usize) -> Option<i64> {
        let index = entry(range, row)?;
        let start = index.checked_mul(VALUE_BYTES)?;
        let bytes = self.values.get(start..start.checked_add(VALUE_BYTES)?)?;
        let value = f64::from_le_bytes(bytes.try_into().ok()?);
        if value.is_nan() {
            return None;
        }
        // Validated: an integer within ±MAX_VALUE, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, reason = "validated safe integer")]
        let integer = value as i64;
        Some(integer)
    }
}

/// The channel index of cell `row` of `range`.
fn entry(range: ChannelRange, row: usize) -> Option<usize> {
    if row >= usize::try_from(range.len).ok()? {
        return None;
    }
    usize::try_from(range.at).ok()?.checked_add(row)
}

/// Converts the UTF-16 end offsets in `raw` to byte offsets in `text`.
fn byte_ends(text: &str, raw: &[u8]) -> Result<Vec<u32>, Error> {
    const PATH: &str = "channel.ends";
    let units = raw
        .as_chunks::<END_BYTES>()
        .0
        .iter()
        .map(|chunk| u32::from_le_bytes(*chunk));
    let mut ends = Vec::with_capacity(raw.len() / END_BYTES);
    let mut previous = 0_u32;
    let decreasing = |cell: usize, end: u32, previous: u32| {
        invalid(
            format!("text cell {cell} ends at {end}, before the previous cell's end {previous}"),
            PATH,
        )
    };
    if text.is_ascii() {
        // One byte per UTF-16 code unit.
        let length = text.len();
        for (cell, end) in units.enumerate() {
            if end < previous {
                return Err(decreasing(cell, end, previous));
            }
            if end as usize > length {
                return Err(invalid(
                    format!("text cell {cell} ends at {end}, the text has {length} UTF-16 units"),
                    PATH,
                ));
            }
            ends.push(end);
            previous = end;
        }
        return Ok(ends);
    }
    let mut chars = text.chars();
    let mut unit = 0_u64;
    let mut byte = 0_u64;
    for (cell, end) in units.enumerate() {
        if end < previous {
            return Err(decreasing(cell, end, previous));
        }
        while unit < u64::from(end) {
            // An ASCII word represents eight complete UTF-16 units. Stay
            // within the current cell, including when its last unit is ASCII.
            if u64::from(end) - unit >= 8 {
                let rest = chars.as_str();
                if let Some(word) = rest.as_bytes().first_chunk::<8>()
                    && u64::from_ne_bytes(*word) & 0x8080_8080_8080_8080 == 0
                    && let Some(tail) = rest.get(8..)
                {
                    chars = tail.chars();
                    unit += 8;
                    byte += 8;
                    continue;
                }
            }
            let Some(character) = chars.next() else {
                return Err(invalid(
                    format!("text cell {cell} ends at {end}, the text has {unit} UTF-16 units"),
                    PATH,
                ));
            };
            unit += character.len_utf16() as u64;
            byte += character.len_utf8() as u64;
        }
        if unit != u64::from(end) {
            // The end falls between the two halves of a surrogate pair:
            // the encoder replaces lone surrogates within each cell.
            return Err(invalid(
                format!("text cell {cell} ends at {end}, inside a character"),
                PATH,
            ));
        }
        ends.push(u32::try_from(byte).map_err(|_| invalid("the text is too long", PATH))?);
        previous = end;
    }
    Ok(ends)
}

/// Every value must be NaN (an empty cell) or a safe integer.
fn check_values(raw: &[u8]) -> Result<(), Error> {
    #[allow(clippy::cast_precision_loss, reason = "2^53 - 1 is exact in f64")]
    let max = MAX_VALUE as f64;
    for (cell, chunk) in raw.as_chunks::<VALUE_BYTES>().0.iter().enumerate() {
        let value = f64::from_le_bytes(*chunk);
        if value.is_nan() || (value.fract() == 0.0 && value.abs() <= max) {
            continue;
        }
        return Err(invalid(
            format!(
                "number cell {cell} is {value}, not a safe integer; use minor units within ±{MAX_VALUE}"
            ),
            "channel.values",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
