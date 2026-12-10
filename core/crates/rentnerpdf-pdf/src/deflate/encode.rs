//! Deterministic zlib/DEFLATE encoding for PDF streams.

mod huffman;
mod lz77;

#[cfg(test)]
mod tests;

use std::cell::RefCell;

use super::{Adler32, DISTANCES, LENGTHS, WINDOW};
use huffman::{Code, Dynamic, FIXED_DISTANCES, FIXED_LITERALS};
use lz77::{MatchFinder, MAX_MATCH};

const MAX_BLOCK: usize = u16::MAX as usize;
const MIN_MATCH: u16 = 3;
const END_OF_BLOCK: usize = 256;
const FIRST_LENGTH: usize = END_OF_BLOCK + 1;
const LITERAL_COUNT: usize = FIRST_LENGTH + LENGTHS.len();
const DISTANCE_COUNT: usize = DISTANCES.len();

/// Compresses a complete PDF stream with a zlib wrapper.
#[must_use]
pub fn zlib(input: &[u8]) -> Vec<u8> {
    let mut blocks = Blocks::new((input.len() / 2).min(MAX_BLOCK) + 16);
    let mut start = 0;
    loop {
        let end = (start + MAX_BLOCK).min(input.len());
        let last = end == input.len();
        let base = start.saturating_sub(WINDOW);
        blocks.write(&input[base..end], start - base, base as u64, last);
        if last {
            break;
        }
        start = end;
    }

    let mut adler = Adler32::new();
    adler.update(input);
    blocks.finish(adler)
}

/// A zlib encoder that accepts parts of a PDF stream in order.
pub struct ZlibEncoder {
    blocks: Blocks,
    adler: Adler32,
    buffer: Vec<u8>,
    base: u64,
    history: usize,
}

impl ZlibEncoder {
    /// Creates an encoder for an empty stream.
    #[must_use]
    pub fn new() -> Self {
        Self {
            blocks: Blocks::new(16),
            adler: Adler32::new(),
            buffer: Vec::new(),
            base: 0,
            history: 0,
        }
    }

    /// Appends more uncompressed bytes.
    pub fn write(&mut self, mut input: &[u8]) {
        self.adler.update(input);
        while !input.is_empty() {
            if self.buffer.len() == self.history + MAX_BLOCK {
                self.blocks
                    .write(&self.buffer, self.history, self.base, false);
                let keep = self.buffer.len() - WINDOW;
                self.buffer.copy_within(keep.., 0);
                self.buffer.truncate(WINDOW);
                self.buffer.reserve_exact(MAX_BLOCK);
                self.base += keep as u64;
                self.history = WINDOW;
            }
            let room = self.history + MAX_BLOCK - self.buffer.len();
            let (chunk, rest) = input.split_at(input.len().min(room));
            self.buffer.extend_from_slice(chunk);
            input = rest;
        }
    }

    /// Finishes the zlib stream and returns its compressed bytes.
    #[must_use]
    pub fn finish(mut self) -> Vec<u8> {
        self.blocks
            .write(&self.buffer, self.history, self.base, true);
        self.blocks.finish(self.adler)
    }
}

impl Default for ZlibEncoder {
    fn default() -> Self {
        Self::new()
    }
}

struct Blocks {
    bits: Bits,
    scratch: Option<Scratch>,
}

#[derive(Default)]
struct Scratch {
    finder: MatchFinder,
    tokens: Vec<Token>,
}

thread_local! {
    static ENCODE_SCRATCH: RefCell<Option<Scratch>> = const { RefCell::new(None) };
}

impl Blocks {
    fn new(capacity: usize) -> Self {
        Self {
            bits: Bits::new(capacity),
            scratch: None,
        }
    }

    fn write(&mut self, input: &[u8], start: usize, base: u64, last: bool) {
        let scratch = self.scratch.get_or_insert_with(|| {
            let mut scratch = ENCODE_SCRATCH
                .try_with(|cache| cache.borrow_mut().take())
                .unwrap_or_default()
                .unwrap_or_default();
            scratch.finder.reset(input);
            scratch
        });
        let stats = scratch
            .finder
            .tokenize(input, start, base, &mut scratch.tokens);
        block(
            &mut self.bits,
            &input[start..],
            &scratch.tokens,
            &stats,
            last,
        );
    }

    fn finish(mut self, adler: Adler32) -> Vec<u8> {
        self.bits.align();
        self.bits
            .output
            .extend_from_slice(&adler.checksum().to_be_bytes());
        std::mem::take(&mut self.bits.output)
    }
}

impl Drop for Blocks {
    fn drop(&mut self) {
        if let Some(scratch) = self.scratch.take() {
            let _ = ENCODE_SCRATCH.try_with(|cache| *cache.borrow_mut() = Some(scratch));
        }
    }
}

fn block(bits: &mut Bits, input: &[u8], tokens: &[Token], stats: &Frequencies, last: bool) {
    let fixed_cost = stats.coded_cost(&FIXED_LITERALS, &FIXED_DISTANCES);
    let stored_cost = bits.stored_cost(input.len());
    let best_cost = fixed_cost.min(stored_cost);

    // Every dynamic block needs HLIT, HDIST, HCLEN, and four code lengths.
    let dynamic = (best_cost > 3 + 14 + 12).then(|| Dynamic::new(stats));
    if let Some(dynamic) = dynamic.filter(|plan| plan.cost < best_cost) {
        bits.write(u32::from(last) | 4, 3);
        dynamic.write_header(bits);
        write_tokens(bits, tokens, &dynamic.literals, &dynamic.distances);
    } else if stored_cost < fixed_cost {
        bits.write(u32::from(last), 3);
        bits.align();
        let length = input.len() as u16;
        bits.output.extend_from_slice(&length.to_le_bytes());
        bits.output.extend_from_slice(&(!length).to_le_bytes());
        bits.output.extend_from_slice(input);
    } else {
        bits.write(u32::from(last) | 2, 3);
        write_tokens(bits, tokens, &FIXED_LITERALS, &FIXED_DISTANCES);
    }
}

// Low to high: literal/length symbol (9 bits), length extra (5 bits),
// distance symbol (5 bits), distance extra (13 bits).
struct Token(u32);

fn write_tokens(bits: &mut Bits, tokens: &[Token], literals: &[Code], distances: &[Code]) {
    for &Token(token) in tokens {
        let symbol = (token & 0x1ff) as usize;
        let code = literals[symbol];
        if symbol < FIRST_LENGTH {
            bits.code(code);
        } else {
            let distance_symbol = ((token >> 14) & 0x1f) as usize;
            let (length, length_width) =
                with_extra(code, (token >> 9) & 0x1f, LENGTHS[symbol - FIRST_LENGTH].1);
            let (distance, distance_width) = with_extra(
                distances[distance_symbol],
                token >> 19,
                DISTANCES[distance_symbol].1,
            );
            bits.write_wide(
                u64::from(length) | (u64::from(distance) << length_width),
                length_width + distance_width,
            );
        }
    }
    bits.code(literals[END_OF_BLOCK]);
}

/// A Huffman code followed by `width` extra bits, with its total width.
#[inline]
fn with_extra(code: Code, extra: u32, width: u8) -> (u32, u8) {
    (
        u32::from(code.bits) | (extra << code.width),
        code.width + width,
    )
}

struct Frequencies {
    literals: [u32; LITERAL_COUNT],
    distances: [u32; DISTANCE_COUNT],
    extra_bits: usize,
}

impl Frequencies {
    fn new() -> Self {
        let mut stats = Self {
            literals: [0; LITERAL_COUNT],
            distances: [0; DISTANCE_COUNT],
            extra_bits: 0,
        };
        stats.literals[END_OF_BLOCK] = 1;
        stats
    }

    #[inline(always)]
    fn literal(&mut self, byte: u8) -> Token {
        self.literals[usize::from(byte)] += 1;
        Token(u32::from(byte))
    }

    #[inline(always)]
    fn matched(&mut self, length: u16, distance: u16) -> Token {
        let length = length_code(length);
        let distance = distance_code(distance);
        self.literals[length.symbol] += 1;
        self.distances[distance.symbol] += 1;
        self.extra_bits += usize::from(length.width + distance.width);
        Token(
            length.symbol as u32
                | (u32::from(length.extra) << 9)
                | ((distance.symbol as u32) << 14)
                | (u32::from(distance.extra) << 19),
        )
    }

    fn coded_cost(&self, literals: &[Code], distances: &[Code]) -> usize {
        let symbol_cost = self
            .literals
            .iter()
            .zip(literals)
            .chain(self.distances.iter().zip(distances))
            .map(|(&count, code)| count as usize * usize::from(code.width))
            .sum::<usize>();
        3 + symbol_cost + self.extra_bits
    }
}

struct ValueCode {
    symbol: usize,
    extra: u16,
    width: u8,
}

const LENGTH_INDEX: [u8; (MAX_MATCH - MIN_MATCH + 1) as usize] = {
    let mut index = [0; (MAX_MATCH - MIN_MATCH + 1) as usize];
    let mut symbol = 0;
    let mut length = MIN_MATCH;
    while length <= MAX_MATCH {
        if symbol + 1 < LENGTHS.len() && LENGTHS[symbol + 1].0 == length {
            symbol += 1;
        }
        index[(length - MIN_MATCH) as usize] = symbol as u8;
        length += 1;
    }
    index
};

fn length_code(length: u16) -> ValueCode {
    let index = usize::from(LENGTH_INDEX[usize::from(length - MIN_MATCH)]);
    let (base, width) = LENGTHS[index];
    ValueCode {
        symbol: FIRST_LENGTH + index,
        extra: length - base,
        width,
    }
}

fn distance_code(distance: u16) -> ValueCode {
    let offset = usize::from(distance - 1);
    // For longer distances the two highest bits select the code. The low
    // bits are the offset from that code's base distance.
    let symbol = if offset < 4 {
        offset
    } else {
        let width = offset.ilog2() - 1;
        (width as usize * 2) + (offset >> width)
    };
    let (base, width) = DISTANCES[symbol];
    ValueCode {
        symbol,
        extra: distance - base,
        width,
    }
}

struct Bits {
    output: Vec<u8>,
    buffer: u64,
    width: u8,
}

impl Bits {
    fn new(capacity: usize) -> Self {
        let mut output = Vec::with_capacity(capacity);
        // DEFLATE, 32 KiB window, no dictionary, default compression.
        output.extend_from_slice(&[0x78, 0x9c]);
        Self {
            output,
            buffer: 0,
            width: 0,
        }
    }

    fn code(&mut self, code: Code) {
        self.write(u32::from(code.bits), code.width);
    }

    fn code_with_extra(&mut self, code: Code, extra: u32, width: u8) {
        let (value, width) = with_extra(code, extra, width);
        self.write(value, width);
    }

    fn write(&mut self, value: u32, width: u8) {
        self.write_wide(u64::from(value), width);
    }

    #[inline(always)]
    fn write_wide(&mut self, value: u64, width: u8) {
        let shift = self.width;
        self.buffer |= value << shift;
        self.width += width;
        if self.width >= 64 {
            self.output.extend_from_slice(&self.buffer.to_le_bytes());
            // A length/distance pair uses at most 48 bits. A full buffer
            // therefore contains bits from this write and earlier ones.
            self.buffer = value >> (64 - shift);
            self.width -= 64;
        }
    }

    fn stored_cost(&self, length: usize) -> usize {
        let current = usize::from(self.width);
        (current + 3).next_multiple_of(8) - current + 32 + 8 * length
    }

    fn align(&mut self) {
        if self.width != 0 {
            let bytes = usize::from(self.width.div_ceil(8));
            self.output
                .extend_from_slice(&self.buffer.to_le_bytes()[..bytes]);
            self.buffer = 0;
            self.width = 0;
        }
    }
}
