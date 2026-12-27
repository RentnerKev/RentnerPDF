//! Prefix codes, for up to 704 symbols each.

use crate::deflate::{Bits, Huffman, Invalid};

/// The order in which a stream states the lengths of the code lengths.
const LENGTH_ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// The fixed code of those lengths: the length and its bits for the next
/// four bits of the stream.
#[rustfmt::skip]
const LENGTH_CODE: [(u8, u8); 16] = [
    (0, 2), (4, 2), (3, 2), (2, 3), (0, 2), (4, 2), (3, 2), (1, 4),
    (0, 2), (4, 2), (3, 2), (2, 3), (0, 2), (4, 2), (3, 2), (5, 4),
];

const MAX_ALPHABET: usize = 704;

pub(super) enum Code {
    /// The only symbol, which takes no bits.
    Single(u16),
    Prefix(Box<Huffman>),
}

impl Code {
    pub(super) fn read_many(
        bits: &mut Bits<'_>,
        count: usize,
        alphabet: usize,
    ) -> Result<Vec<Self>, Invalid> {
        (0..count).map(|_| Self::read(bits, alphabet)).collect()
    }

    pub(super) fn read(bits: &mut Bits<'_>, alphabet: usize) -> Result<Self, Invalid> {
        match bits.read(2)? {
            1 => Self::simple(bits, alphabet),
            skip => Self::complex(bits, alphabet, usize::from(skip)),
        }
    }

    #[inline]
    pub(super) fn symbol(&self, bits: &mut Bits<'_>) -> Result<usize, Invalid> {
        match self {
            Self::Single(symbol) => Ok(usize::from(*symbol)),
            Self::Prefix(code) => code.symbol(bits).map(usize::from),
        }
    }

    fn prefix(lengths: &[u8]) -> Result<Self, Invalid> {
        Ok(Self::Prefix(Box::new(Huffman::new(lengths, false)?)))
    }

    /// A code that lists its one to four symbols.
    fn simple(bits: &mut Bits<'_>, alphabet: usize) -> Result<Self, Invalid> {
        let count = usize::from(bits.read(2)?) + 1;
        let width = (alphabet - 1).ilog2() as u8 + 1;
        let mut symbols = [0; 4];
        for symbol in &mut symbols[..count] {
            *symbol = bits.read(width)?;
        }
        if count == 1 {
            return if usize::from(symbols[0]) < alphabet {
                Ok(Self::Single(symbols[0]))
            } else {
                Err(Invalid)
            };
        }
        let code_lengths: [u8; 4] = match count {
            2 => [1, 1, 0, 0],
            3 => [1, 2, 2, 0],
            _ if bits.flag()? => [1, 2, 3, 3],
            _ => [2, 2, 2, 2],
        };
        let mut lengths = [0; MAX_ALPHABET];
        let lengths = &mut lengths[..alphabet];
        for (&symbol, length) in symbols[..count].iter().zip(code_lengths) {
            let slot = lengths.get_mut(usize::from(symbol)).ok_or(Invalid)?;
            // No symbol twice.
            if std::mem::replace(slot, length) != 0 {
                return Err(Invalid);
            }
        }
        Self::prefix(lengths)
    }

    /// A code that states the length of each symbol, again in a prefix code.
    fn complex(bits: &mut Bits<'_>, alphabet: usize, skip: usize) -> Result<Self, Invalid> {
        let mut code_lengths = [0; LENGTH_ORDER.len()];
        let mut space = 32_i32;
        for &symbol in &LENGTH_ORDER[skip..] {
            let (length, width) = LENGTH_CODE[usize::from(bits.peek_padded(4))];
            bits.read(width)?;
            code_lengths[symbol] = length;
            if length != 0 {
                space -= 32 >> length;
            }
            if space <= 0 {
                break;
            }
        }
        let mut used = (0_u16..)
            .zip(code_lengths)
            .filter(|&(_, length)| length != 0);
        let code = match (used.next(), used.next()) {
            (Some((symbol, _)), None) => Self::Single(symbol),
            _ => Self::prefix(&code_lengths)?,
        };

        let mut lengths = [0; MAX_ALPHABET];
        let lengths = &mut lengths[..alphabet];
        let mut space = 1_i32 << 15;
        let mut written = 0;
        // The last length other than 0, which code 16 repeats.
        let mut previous = 8;
        let mut repeat = (0, 0);
        while written < alphabet && space > 0 {
            let length = code.symbol(bits)? as u8;
            if length < 16 {
                lengths[written] = length;
                written += 1;
                repeat = (0, 0);
                if length != 0 {
                    previous = length;
                    space -= 1 << (15 - length);
                }
                continue;
            }
            // A repeat right after one of the same length extends it.
            let (length, extra) = if length == 16 { (previous, 2) } else { (0, 3) };
            let before = if repeat.0 == length { repeat.1 } else { 0 };
            let scaled = if before == 0 {
                0
            } else {
                (before - 2) << extra
            };
            let total = scaled + 3 + usize::from(bits.read(extra)?);
            let count = total - before;
            lengths
                .get_mut(written..written + count)
                .ok_or(Invalid)?
                .fill(length);
            written += count;
            repeat = (length, total);
            if length != 0 {
                space -= (count as i32) << (15 - length);
            }
        }
        if space != 0 {
            return Err(Invalid);
        }
        Self::prefix(lengths)
    }
}
