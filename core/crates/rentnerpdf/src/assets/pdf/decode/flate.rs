//! Raw DEFLATE and zlib for the letterhead stream meter (RFC 1951 and 1950).
//! The caller already has the compressed bytes. Output is produced and
//! charged in bounded chunks using one sliding history window.

mod huffman;
mod output;

#[cfg(test)]
mod tests;

use super::{Emit, Stop};
use huffman::Tables;
use output::Output;

const WINDOW: usize = 32 * 1024;
type Bytes<'a> = dyn FnMut(&[u8]) -> Result<(), Stop> + 'a;

// Base length and extra bits for symbols 257 through 285.
#[rustfmt::skip]
const LENGTHS: [(u16, u8); 29] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0),
    (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2),
    (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4),
    (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
];

// Base distance and extra bits for symbols 0 through 29.
#[rustfmt::skip]
const DISTANCES: [(u16, u8); 30] = [
    (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2),
    (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6),
    (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9),
    (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11),
    (8193, 12), (12289, 12), (16385, 13), (24577, 13),
];

pub(super) fn measure(input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
    decode(input, &mut |bytes| emit(bytes.len()))
}

fn decode(input: &[u8], emit: &mut Bytes<'_>) -> Result<(), Stop> {
    // Select the format in the same way as hayro-syntax's fallback reader.
    let (deflate, zlib) = match input {
        [cmf, flg, rest @ ..]
            if cmf & 0x0f == 8
                && flg & 0x20 == 0
                && u16::from_be_bytes([*cmf, *flg]).is_multiple_of(31) =>
        {
            if cmf >> 4 > 7 {
                return Err(Stop::Irregular);
            }
            (rest, true)
        }
        _ => (input, false),
    };
    let mut bits = Bits::new(deflate);
    let mut output = Output::new(zlib);
    let result = blocks(&mut bits, &mut output, emit);
    if result == Err(Stop::Exceeded) {
        return result;
    }
    // Count the decoded prefix even when corruption stops a block early.
    output.flush(emit)?;
    result?;
    if zlib {
        let trailer: [u8; 4] = bits.aligned(4).try_into().map_err(|_| Stop::Irregular)?;
        if u32::from_be_bytes(trailer) != output.checksum() {
            return Err(Stop::Irregular);
        }
    }
    Ok(())
}

fn blocks(bits: &mut Bits<'_>, output: &mut Output, emit: &mut Bytes<'_>) -> Result<(), Stop> {
    loop {
        let last = bits.read(1)? != 0;
        match bits.read(2)? {
            0 => stored_block(bits, output, emit)?,
            1 => coded_block(bits, Tables::fixed()?, output, emit)?,
            2 => {
                let tables = Tables::dynamic(bits)?;
                coded_block(bits, &tables, output, emit)?;
            }
            _ => return Err(Stop::Irregular),
        }
        if last {
            return Ok(());
        }
    }
}

fn stored_block(
    bits: &mut Bits<'_>,
    output: &mut Output,
    emit: &mut Bytes<'_>,
) -> Result<(), Stop> {
    let [low, high, inverse_low, inverse_high] = bits.aligned(4) else {
        return Err(Stop::Irregular);
    };
    let length = u16::from_le_bytes([*low, *high]);
    if length != !u16::from_le_bytes([*inverse_low, *inverse_high]) {
        return Err(Stop::Irregular);
    }
    let bytes = bits.aligned(usize::from(length));
    output.stored(bytes, emit)?;
    if bytes.len() != usize::from(length) {
        return Err(Stop::Irregular);
    }
    Ok(())
}

fn coded_block(
    bits: &mut Bits<'_>,
    tables: &Tables,
    output: &mut Output,
    emit: &mut Bytes<'_>,
) -> Result<(), Stop> {
    loop {
        match tables.literals.symbol(bits)? {
            byte @ 0..=255 => output.literal(byte as u8, emit)?,
            256 => return Ok(()),
            code @ 257..=285 => {
                let (base, extra) = LENGTHS[usize::from(code - 257)];
                let length = usize::from(base) + usize::from(bits.read(extra)?);
                let symbol = usize::from(tables.distances.symbol(bits)?);
                let &(base, extra) = DISTANCES.get(symbol).ok_or(Stop::Irregular)?;
                let distance = usize::from(base) + usize::from(bits.read(extra)?);
                output.copy(distance, length, emit)?;
            }
            _ => return Err(Stop::Irregular),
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

    fn read(&mut self, width: u8) -> Result<u16, Stop> {
        let value = self.peek(width).ok_or(Stop::Irregular)?;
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
        let start = self.next - usize::from(self.count / 8);
        let end = start.saturating_add(length).min(self.input.len());
        self.next = end;
        self.buffer = 0;
        self.count = 0;
        &self.input[start..end]
    }
}
