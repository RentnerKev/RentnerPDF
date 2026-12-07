//! Raw DEFLATE and the zlib wrapper (RFC 1951 and 1950).

mod huffman;
mod output;

#[cfg(test)]
mod tests;

use crate::{Adler32, DISTANCES, LENGTHS};
use huffman::Tables;
use output::Output;

/// A malformed stream or an error from the output callback.
#[derive(Debug, PartialEq, Eq)]
pub enum InflateError<E> {
    Invalid,
    Output(E),
}

struct Invalid;

impl<E> From<Invalid> for InflateError<E> {
    fn from(_: Invalid) -> Self {
        Self::Invalid
    }
}

/// Decodes one raw DEFLATE stream and returns its unconsumed byte-aligned suffix.
///
/// The callback receives output in chunks of at most 32 KiB. An empty chunk
/// signals the start of a block so callers can check for cancellation even
/// when no output is produced. Any callback error stops decoding.
pub fn raw<E>(
    input: &[u8],
    emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<&[u8], InflateError<E>> {
    decode(input, emit).map(|result| result.remaining)
}

fn decode<E>(
    input: &[u8],
    emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<PdfInflate<'_>, InflateError<E>> {
    let mut bits = Bits::new(input);
    let mut output = Output::new(emit);
    let result = blocks(&mut bits, &mut output);
    if let Err(InflateError::Output(error)) = result {
        return Err(InflateError::Output(error));
    }
    // Charge the decoded prefix even when corruption stops a block early.
    output.flush().map_err(InflateError::Output)?;
    Ok(PdfInflate {
        remaining: bits.remaining(),
        requires_replay: result?,
    })
}

/// Decodes a PDF Flate stream and returns its unconsumed suffix.
///
/// Matches hayro-syntax's zlib header detection and raw DEFLATE fallback.
/// The callback follows the same contract as the raw decoder.
pub fn pdf<E>(
    input: &[u8],
    emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<&[u8], InflateError<E>> {
    pdf_with_layout(input, emit).map(|result| result.remaining)
}

/// A checked PDF Flate stream and its compatibility with the lenient decoder.
#[derive(Debug, PartialEq, Eq)]
pub struct PdfInflate<'a> {
    /// The unconsumed suffix after the zlib trailer or raw DEFLATE data.
    pub remaining: &'a [u8],
    /// Whether hayro-syntax 0.9 may decode a different prefix because of lookahead.
    pub requires_replay: bool,
}

/// Decodes a PDF Flate stream and also reports whether it needs lenient replay.
///
/// The callback follows the same contract as [`pdf`].
pub fn pdf_with_layout<E>(
    input: &[u8],
    emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<PdfInflate<'_>, InflateError<E>> {
    if let Some((cmf, payload)) = zlib_payload(input) {
        decode_zlib(cmf, payload, emit)
    } else {
        decode(input, emit)
    }
}

/// Decodes a zlib stream, checking its wrapper and Adler-32 checksum, and
/// returns the unconsumed suffix. The callback follows the raw decoder's
/// contract and can bound decompressed output.
pub fn zlib<E>(
    input: &[u8],
    emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<&[u8], InflateError<E>> {
    let (cmf, payload) = zlib_payload(input).ok_or(Invalid)?;
    decode_zlib(cmf, payload, emit).map(|result| result.remaining)
}

fn zlib_payload(input: &[u8]) -> Option<(u8, &[u8])> {
    match input {
        [cmf, flg, rest @ ..]
            if cmf & 0x0f == 8
                && flg & 0x20 == 0
                && u16::from_be_bytes([*cmf, *flg]).is_multiple_of(31) =>
        {
            Some((*cmf, rest))
        }
        _ => None,
    }
}

fn decode_zlib<E>(
    cmf: u8,
    payload: &[u8],
    mut emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<PdfInflate<'_>, InflateError<E>> {
    if cmf >> 4 > 7 {
        return Err(InflateError::Invalid);
    }
    let mut adler = Adler32::new();
    let decoded = decode(payload, |bytes| {
        adler.update(bytes);
        emit(bytes)
    })?;
    let (trailer, rest) = decoded.remaining.split_first_chunk::<4>().ok_or(Invalid)?;
    if u32::from_be_bytes(*trailer) != adler.checksum() {
        return Err(InflateError::Invalid);
    }
    Ok(PdfInflate {
        remaining: rest,
        requires_replay: decoded.requires_replay,
    })
}

fn blocks<E, F: FnMut(&[u8]) -> Result<(), E>>(
    bits: &mut Bits<'_>,
    output: &mut Output<F>,
) -> Result<bool, InflateError<E>> {
    let mut previous_coded = false;
    let mut requires_replay = false;
    loop {
        output.start_block().map_err(InflateError::Output)?;
        let last = bits.read(1)? != 0;
        let kind = bits.read(2)?;
        match kind {
            0 => {
                // Hayro's stored block reader drops any whole bytes already
                // buffered while looking up a code in the preceding block.
                requires_replay |= previous_coded;
                stored_block(bits, output)?;
            }
            1 => coded_block(bits, Tables::fixed()?, output)?,
            2 => {
                let tables = Tables::dynamic(bits)?;
                coded_block(bits, &tables, output)?;
            }
            _ => return Err(InflateError::Invalid),
        }
        if last {
            return Ok(requires_replay);
        }
        previous_coded = kind != 0;
        if previous_coded && bits.remaining().len() <= 2 {
            // A 15-bit Huffman lookup can prefetch up to two bytes past the
            // consumed bits. Hayro stops starting blocks once it reaches EOF.
            requires_replay = true;
        }
    }
}

fn stored_block<E, F: FnMut(&[u8]) -> Result<(), E>>(
    bits: &mut Bits<'_>,
    output: &mut Output<F>,
) -> Result<(), InflateError<E>> {
    let [low, high, inverse_low, inverse_high] = bits.aligned(4) else {
        return Err(InflateError::Invalid);
    };
    let length = u16::from_le_bytes([*low, *high]);
    if length != !u16::from_le_bytes([*inverse_low, *inverse_high]) {
        return Err(InflateError::Invalid);
    }
    let bytes = bits.aligned(usize::from(length));
    output.stored(bytes).map_err(InflateError::Output)?;
    if bytes.len() != usize::from(length) {
        return Err(InflateError::Invalid);
    }
    Ok(())
}

fn coded_block<E, F: FnMut(&[u8]) -> Result<(), E>>(
    bits: &mut Bits<'_>,
    tables: &Tables,
    output: &mut Output<F>,
) -> Result<(), InflateError<E>> {
    loop {
        match tables.literals.symbol(bits)? {
            byte @ 0..=255 => output.literal(byte as u8).map_err(InflateError::Output)?,
            256 => return Ok(()),
            code @ 257..=285 => {
                let (base, extra) = LENGTHS[usize::from(code - 257)];
                let length = usize::from(base) + usize::from(bits.read(extra)?);
                let symbol = usize::from(tables.distances.symbol(bits)?);
                let &(base, extra) = DISTANCES.get(symbol).ok_or(Invalid)?;
                let distance = usize::from(base) + usize::from(bits.read(extra)?);
                output.copy(distance, length)?;
            }
            _ => return Err(InflateError::Invalid),
        }
    }
}

struct Bits<'a> {
    input: &'a [u8],
    next: usize,
    buffer: u64,
    count: u8,
}

impl<'a> Bits<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            next: 0,
            buffer: 0,
            count: 0,
        }
    }

    fn read(&mut self, width: u8) -> Result<u16, Invalid> {
        let value = self.peek(width).ok_or(Invalid)?;
        self.discard(width);
        Ok(value)
    }

    /// Fetches up to 16 low bits without consuming them. A short read still
    /// leaves the remaining bits available for a shorter Huffman code.
    fn peek(&mut self, width: u8) -> Option<u16> {
        if self.count < width {
            self.refill(width)?;
        }
        Some((self.buffer & ((1_u64 << width) - 1)) as u16)
    }

    fn refill(&mut self, width: u8) -> Option<()> {
        if let Some(word) = self.input[self.next..].first_chunk::<8>() {
            // Advance only by complete bytes that fit beside the buffered bits.
            let bytes = (64 - self.count) / 8;
            let word = u64::from_le_bytes(*word) & (u64::MAX >> (64 - bytes * 8));
            self.buffer |= word << self.count;
            self.count += bytes * 8;
            self.next += usize::from(bytes);
            return Some(());
        }
        while self.count < width {
            let byte = *self.input.get(self.next)?;
            self.next += 1;
            self.buffer |= u64::from(byte) << self.count;
            self.count += 8;
        }
        Some(())
    }

    fn discard(&mut self, width: u8) {
        self.buffer >>= width;
        self.count -= width;
    }

    /// Discards padding and reads a byte-aligned prefix. Return whole bytes
    /// fetched by Huffman lookahead to the input before reading the prefix.
    fn aligned(&mut self, length: usize) -> &'a [u8] {
        let start = self.input.len() - self.remaining().len();
        let end = start.saturating_add(length).min(self.input.len());
        self.next = end;
        self.buffer = 0;
        self.count = 0;
        &self.input[start..end]
    }

    /// Unconsumed whole bytes, including any bytes fetched by lookahead.
    fn remaining(&self) -> &'a [u8] {
        &self.input[self.next - usize::from(self.count / 8)..]
    }
}
