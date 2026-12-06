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

type Bytes<'a, E> = dyn FnMut(&[u8]) -> Result<(), E> + 'a;

/// Decodes one raw DEFLATE stream and returns its unconsumed byte-aligned suffix.
///
/// The callback receives output in chunks of at most 32 KiB. An empty chunk
/// signals the start of a block so callers can check for cancellation even
/// when no output is produced. Any callback error stops decoding.
pub fn raw<E>(
    input: &[u8],
    mut emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<&[u8], InflateError<E>> {
    let mut bits = Bits::new(input);
    let mut output = Output::new();
    let result = blocks(&mut bits, &mut output, &mut emit);
    if let Err(InflateError::Output(error)) = result {
        return Err(InflateError::Output(error));
    }
    // Charge the decoded prefix even when corruption stops a block early.
    output.flush(&mut emit).map_err(InflateError::Output)?;
    result?;
    Ok(bits.remaining())
}

/// Decodes a PDF Flate stream and returns its unconsumed suffix.
///
/// Matches hayro-syntax's zlib header detection and raw DEFLATE fallback.
/// The callback follows the same contract as the raw decoder.
pub fn pdf<E>(
    input: &[u8],
    mut emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<&[u8], InflateError<E>> {
    match input {
        [cmf, flg, rest @ ..]
            if cmf & 0x0f == 8
                && flg & 0x20 == 0
                && u16::from_be_bytes([*cmf, *flg]).is_multiple_of(31) =>
        {
            if cmf >> 4 > 7 {
                return Err(InflateError::Invalid);
            }
            let mut adler = Adler32::new();
            let rest = raw(rest, |bytes| {
                adler.update(bytes);
                emit(bytes)
            })?;
            let (trailer, rest) = rest.split_first_chunk::<4>().ok_or(Invalid)?;
            if u32::from_be_bytes(*trailer) != adler.checksum() {
                return Err(InflateError::Invalid);
            }
            Ok(rest)
        }
        _ => raw(input, emit),
    }
}

fn blocks<E>(
    bits: &mut Bits<'_>,
    output: &mut Output,
    emit: &mut Bytes<'_, E>,
) -> Result<(), InflateError<E>> {
    loop {
        emit(&[]).map_err(InflateError::Output)?;
        let last = bits.read(1)? != 0;
        match bits.read(2)? {
            0 => stored_block(bits, output, emit)?,
            1 => coded_block(bits, Tables::fixed()?, output, emit)?,
            2 => {
                let tables = Tables::dynamic(bits)?;
                coded_block(bits, &tables, output, emit)?;
            }
            _ => return Err(InflateError::Invalid),
        }
        if last {
            return Ok(());
        }
    }
}

fn stored_block<E>(
    bits: &mut Bits<'_>,
    output: &mut Output,
    emit: &mut Bytes<'_, E>,
) -> Result<(), InflateError<E>> {
    let [low, high, inverse_low, inverse_high] = bits.aligned(4) else {
        return Err(InflateError::Invalid);
    };
    let length = u16::from_le_bytes([*low, *high]);
    if length != !u16::from_le_bytes([*inverse_low, *inverse_high]) {
        return Err(InflateError::Invalid);
    }
    let bytes = bits.aligned(usize::from(length));
    output.stored(bytes, emit).map_err(InflateError::Output)?;
    if bytes.len() != usize::from(length) {
        return Err(InflateError::Invalid);
    }
    Ok(())
}

fn coded_block<E>(
    bits: &mut Bits<'_>,
    tables: &Tables,
    output: &mut Output,
    emit: &mut Bytes<'_, E>,
) -> Result<(), InflateError<E>> {
    loop {
        match tables.literals.symbol(bits)? {
            byte @ 0..=255 => output
                .literal(byte as u8, emit)
                .map_err(InflateError::Output)?,
            256 => return Ok(()),
            code @ 257..=285 => {
                let (base, extra) = LENGTHS[usize::from(code - 257)];
                let length = usize::from(base) + usize::from(bits.read(extra)?);
                let symbol = usize::from(tables.distances.symbol(bits)?);
                let &(base, extra) = DISTANCES.get(symbol).ok_or(Invalid)?;
                let distance = usize::from(base) + usize::from(bits.read(extra)?);
                output.copy(distance, length, emit)?;
            }
            _ => return Err(InflateError::Invalid),
        }
    }
}

struct Bits<'a> {
    input: &'a [u8],
    next: usize,
    buffer: u32,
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
        while self.count < width {
            let byte = *self.input.get(self.next)?;
            self.next += 1;
            self.buffer |= u32::from(byte) << self.count;
            self.count += 8;
        }
        Some((self.buffer & ((1_u32 << width) - 1)) as u16)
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
