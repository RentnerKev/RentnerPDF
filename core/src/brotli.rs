//! A Brotli decoder (RFC 7932) for the tables of WOFF2 fonts.
//!
//! The container states the length of the data, so the output is one buffer
//! that also serves as the window. The bits and the prefix codes work as in
//! DEFLATE, whose reader this module shares.

mod bits;
mod block;
mod code;
mod context;
mod dictionary;

#[cfg(test)]
mod tests;

use crate::deflate::{Bits, Invalid};
use block::{Blocks, Categories};
use code::Code;
use context::Contexts;

/// Base length and extra bits of the insert lengths.
#[rustfmt::skip]
const INSERT_LENGTHS: [(u16, u8); 24] = [
    (0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 1), (8, 1),
    (10, 2), (14, 2), (18, 3), (26, 3), (34, 4), (50, 4), (66, 5), (98, 5),
    (130, 6), (194, 7), (322, 8), (578, 9), (1090, 10), (2114, 12), (6210, 14), (22594, 24),
];

/// Base length and extra bits of the copy lengths.
#[rustfmt::skip]
const COPY_LENGTHS: [(u16, u8); 24] = [
    (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0),
    (10, 1), (12, 1), (14, 2), (18, 2), (22, 3), (30, 3), (38, 4), (54, 4),
    (70, 5), (102, 5), (134, 6), (198, 7), (326, 8), (582, 9), (1094, 10), (2118, 24),
];

/// The first insert and copy length of every 64 commands. The commands of
/// the first two cells repeat the last distance.
#[rustfmt::skip]
const COMMAND_CELLS: [(usize, usize); 11] = [
    (0, 0), (0, 8), (0, 0), (0, 8), (8, 0), (8, 8), (0, 16), (16, 0), (8, 16), (16, 8), (16, 16),
];
const COMMANDS_WITHOUT_DISTANCE: usize = 128;

/// The distances that a stream starts with, the last one first.
const FIRST_DISTANCES: [usize; 4] = [4, 11, 15, 16];

/// The distance codes 0 to 15: which of the last distances, and what to add.
#[rustfmt::skip]
const LAST_DISTANCES: [(u8, i8); 16] = [
    (0, 0), (1, 0), (2, 0), (3, 0), (0, -1), (0, 1), (0, -2), (0, 2),
    (0, -3), (0, 3), (1, -1), (1, 1), (1, -2), (1, 2), (1, -3), (1, 3),
];

/// The data of a Brotli stream, which must have `length` bytes; `None` for
/// a malformed stream or one with another length. Memory grows with the
/// output, so a short stream cannot claim a long one's memory.
pub(crate) fn decompress(input: &[u8], length: usize) -> Option<Vec<u8>> {
    let mut decoder = Decoder {
        bits: Bits::new(input),
        output: Vec::with_capacity(length.min(input.len().saturating_mul(4))),
        length,
        window: 0,
        distances: FIRST_DISTANCES,
    };
    decoder.stream().ok()?;
    (decoder.output.len() == length).then_some(decoder.output)
}

struct Decoder<'a> {
    bits: Bits<'a>,
    output: Vec<u8>,
    /// The length of the whole output.
    length: usize,
    window: usize,
    /// The last four distances, the latest first.
    distances: [usize; 4],
}

/// How a meta-block codes its distances.
struct DistanceCodes {
    postfix_bits: u8,
    /// The number of codes that stand for one distance each.
    direct: usize,
    codes: Vec<Code>,
}

impl Decoder<'_> {
    fn stream(&mut self) -> Result<(), Invalid> {
        self.window = window(&mut self.bits)?;
        loop {
            let last = self.bits.flag()?;
            let empty = last && self.bits.flag()?;
            if !empty {
                self.meta_block(last)?;
            }
            if last {
                return self.bits.align();
            }
        }
    }

    fn meta_block(&mut self, last: bool) -> Result<(), Invalid> {
        let nibbles = match self.bits.read(2)? {
            3 => return self.metadata(),
            count => count as u8 + 4,
        };
        let length = self.bits.read_long(4 * nibbles)?;
        // The highest nibble is there only when it is needed.
        if nibbles > 4 && length >> (4 * (nibbles - 1)) == 0 {
            return Err(Invalid);
        }
        let end = self.output.len() + length + 1;
        if end > self.length {
            return Err(Invalid);
        }
        if !last && self.bits.flag()? {
            let bytes = self.bits.aligned_bytes(length + 1)?;
            self.output.extend_from_slice(bytes);
            return Ok(());
        }
        self.commands(end)
    }

    /// Skips a meta-block without output.
    fn metadata(&mut self) -> Result<(), Invalid> {
        if self.bits.flag()? {
            return Err(Invalid);
        }
        let bytes = self.bits.read(2)? as u8;
        let length = match bytes {
            0 => 0,
            _ => self.bits.read_long(8 * bytes)? + 1,
        };
        if bytes > 1 && (length - 1) >> (8 * (bytes - 1)) == 0 {
            return Err(Invalid);
        }
        self.bits.aligned_bytes(length)?;
        Ok(())
    }

    /// A compressed meta-block, which fills the output up to `end`.
    fn commands(&mut self, end: usize) -> Result<(), Invalid> {
        let bits = &mut self.bits;
        let Categories {
            mut literals,
            mut commands,
            mut distances,
        } = Categories::read(bits)?;
        let postfix_bits = bits.read(2)? as u8;
        let direct = usize::from(bits.read(4)?) << postfix_bits;
        let contexts = Contexts::read(bits, literals.types(), distances.types())?;
        let literal_codes = Code::read_many(bits, contexts.literals.codes, 256)?;
        let command_codes = Code::read_many(bits, commands.types(), 704)?;
        let distance_codes = DistanceCodes {
            postfix_bits,
            direct,
            codes: Code::read_many(
                bits,
                contexts.distances.codes,
                LAST_DISTANCES.len() + direct + (48 << postfix_bits),
            )?,
        };

        // Every command adds output or reads bits, also where all codes have
        // one symbol: a distance without bits of its own only reaches the
        // first words of the dictionary, which no transform cuts to nothing.
        while self.output.len() < end {
            let kind = commands.next(&mut self.bits)?;
            let command = command_codes[kind].symbol(&mut self.bits)?;
            let (insert, copy) = COMMAND_CELLS[command >> 6];
            let (base, extra) = INSERT_LENGTHS[insert + (command >> 3 & 7)];
            let insert = usize::from(base) + self.bits.read_long(extra)?;
            let (base, extra) = COPY_LENGTHS[copy + (command & 7)];
            let copy = usize::from(base) + self.bits.read_long(extra)?;
            if insert > end - self.output.len() {
                return Err(Invalid);
            }
            self.literals(insert, &mut literals, &contexts, &literal_codes)?;
            // The last command of a meta-block may end after its literals.
            if self.output.len() == end {
                break;
            }

            let distance = if command < COMMANDS_WITHOUT_DISTANCE {
                0
            } else {
                let kind = distances.next(&mut self.bits)?;
                let code = contexts.distances.code(kind, copy.min(5) - 2);
                distance_codes.codes[code].symbol(&mut self.bits)?
            };
            self.copy(distance, &distance_codes, copy, end)?;
        }
        Ok(())
    }

    fn literals(
        &mut self,
        count: usize,
        blocks: &mut Blocks,
        contexts: &Contexts,
        codes: &[Code],
    ) -> Result<(), Invalid> {
        for _ in 0..count {
            let kind = blocks.next(&mut self.bits)?;
            let context = contexts.literal(kind, &self.output);
            let code = contexts.literals.code(kind, context);
            let literal = codes[code].symbol(&mut self.bits)?;
            self.output.push(literal as u8);
        }
        Ok(())
    }

    /// Repeats earlier output, or adds a word of the dictionary for a
    /// distance beyond the start of the output or the window.
    fn copy(
        &mut self,
        code: usize,
        codes: &DistanceCodes,
        length: usize,
        end: usize,
    ) -> Result<(), Invalid> {
        let distance = self.distance(code, codes)?;
        let written = self.output.len();
        let reach = written.min(self.window);
        if distance > reach {
            dictionary::append(&mut self.output, distance - reach - 1, length)?;
            return if self.output.len() > end {
                Err(Invalid)
            } else {
                Ok(())
            };
        }
        if length > end - written {
            return Err(Invalid);
        }
        if code != 0 {
            self.distances.rotate_right(1);
            self.distances[0] = distance;
        }
        // A copy that reaches its own output repeats it.
        let start = written - distance;
        let mut left = length;
        while left > 0 {
            let count = left.min(self.output.len() - start);
            self.output.extend_from_within(start..start + count);
            left -= count;
        }
        Ok(())
    }

    fn distance(&mut self, code: usize, codes: &DistanceCodes) -> Result<usize, Invalid> {
        if let Some(&(index, offset)) = LAST_DISTANCES.get(code) {
            return self.distances[usize::from(index)]
                .checked_add_signed(isize::from(offset))
                .filter(|&distance| distance > 0)
                .ok_or(Invalid);
        }
        let code = code - LAST_DISTANCES.len();
        let Some(code) = code.checked_sub(codes.direct) else {
            return Ok(code + 1);
        };
        let extra = 1 + (code >> (codes.postfix_bits + 1)) as u8;
        let prefix = code >> codes.postfix_bits;
        let postfix = code & ((1 << codes.postfix_bits) - 1);
        let offset = ((2 + (prefix & 1)) << extra) - 4 + self.bits.read_long(extra)?;
        Ok((offset << codes.postfix_bits) + postfix + codes.direct + 1)
    }
}

/// How far back a copy may reach.
fn window(bits: &mut Bits<'_>) -> Result<usize, Invalid> {
    let size = if !bits.flag()? {
        16
    } else {
        match bits.read(3)? {
            0 => match bits.read(3)? {
                0 => 17,
                // Windows beyond 16 MiB are an extension that WOFF2 does not allow.
                1 => return Err(Invalid),
                size => 8 + size,
            },
            size => 17 + size,
        }
    };
    Ok((1 << size) - 16)
}
