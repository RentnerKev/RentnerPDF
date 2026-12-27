//! Contexts: the bytes before a literal and the length of a copy choose among
//! the prefix codes of a block type.

use super::code::Code;
use crate::deflate::{Bits, Invalid};

const LITERAL_CONTEXTS: usize = 64;
const DISTANCE_CONTEXTS: usize = 4;

/// The part of a literal's UTF-8 context that comes from the last byte, for
/// ASCII.
#[rustfmt::skip]
const UTF8_LAST: [u8; 128] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  4,  4,  0,  0,  4,  0,  0,
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     8, 12, 16, 12, 12, 20, 12, 16, 24, 28, 12, 12, 32, 12, 36, 12,
    44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 32, 32, 24, 40, 28, 12,
    12, 48, 52, 52, 52, 48, 52, 52, 52, 48, 52, 52, 52, 52, 52, 48,
    52, 52, 52, 52, 52, 48, 52, 52, 52, 52, 52, 24, 12, 28, 12, 12,
    12, 56, 60, 60, 60, 56, 60, 60, 60, 56, 60, 60, 60, 60, 60, 56,
    60, 60, 60, 60, 60, 56, 60, 60, 60, 60, 60, 24, 12, 28, 12,  0,
];

pub(super) struct Contexts {
    /// How each literal block type reads its context.
    modes: Vec<u16>,
    pub(super) literals: Map,
    pub(super) distances: Map,
}

impl Contexts {
    pub(super) fn read(
        bits: &mut Bits<'_>,
        literal_types: usize,
        distance_types: usize,
    ) -> Result<Self, Invalid> {
        Ok(Self {
            modes: (0..literal_types)
                .map(|_| bits.read(2))
                .collect::<Result<_, _>>()?,
            literals: Map::read(bits, literal_types, LITERAL_CONTEXTS)?,
            distances: Map::read(bits, distance_types, DISTANCE_CONTEXTS)?,
        })
    }

    /// The context of the literal after `output` in a block of type `kind`.
    #[inline]
    pub(super) fn literal(&self, kind: usize, output: &[u8]) -> usize {
        if self.literals.codes == 1 {
            return 0;
        }
        let (last, second) = match output {
            [.., second, last] => (*last, *second),
            [last] => (*last, 0),
            [] => (0, 0),
        };
        usize::from(match self.modes[kind] {
            0 => last & 0x3f,
            1 => last >> 2,
            2 => utf8_last(last) | utf8_second(second),
            _ => signed(last) << 3 | signed(second),
        })
    }
}

fn utf8_last(byte: u8) -> u8 {
    match UTF8_LAST.get(usize::from(byte)) {
        Some(&context) => context,
        None => byte >> 5 & 2 | byte & 1,
    }
}

fn utf8_second(byte: u8) -> u8 {
    match byte {
        0..=b' ' | 0x7f..=0xdf => 0,
        b'a'..=b'z' => 3,
        b'0'..=b'9' | b'A'..=b'Z' | 0xe0.. => 2,
        _ => 1,
    }
}

fn signed(byte: u8) -> u8 {
    match byte {
        0 => 0,
        1..=15 => 1,
        16..=63 => 2,
        64..=127 => 3,
        128..=191 => 4,
        192..=239 => 5,
        240..=254 => 6,
        255 => 7,
    }
}

/// The prefix code of every block type and context.
pub(super) struct Map {
    /// How many codes there are.
    pub(super) codes: usize,
    contexts: usize,
    entries: Vec<u8>,
}

impl Map {
    #[inline]
    pub(super) fn code(&self, kind: usize, context: usize) -> usize {
        usize::from(self.entries[kind * self.contexts + context])
    }

    fn read(bits: &mut Bits<'_>, types: usize, contexts: usize) -> Result<Self, Invalid> {
        let codes = bits.read_count()?;
        let mut entries = vec![0; types * contexts];
        if codes > 1 {
            read_entries(bits, codes, &mut entries)?;
        }
        Ok(Self {
            codes,
            contexts,
            entries,
        })
    }
}

fn read_entries(bits: &mut Bits<'_>, codes: usize, entries: &mut [u8]) -> Result<(), Invalid> {
    // The first symbols stand for runs of zeros.
    let runs = if bits.flag()? {
        usize::from(bits.read(4)?) + 1
    } else {
        0
    };
    let code = Code::read(bits, codes + runs)?;
    let mut written = 0;
    while written < entries.len() {
        let symbol = code.symbol(bits)?;
        if symbol == 0 {
            written += 1;
        } else if symbol <= runs {
            written += (1 << symbol) + bits.read_long(symbol as u8)?;
            if written > entries.len() {
                return Err(Invalid);
            }
        } else {
            entries[written] = (symbol - runs) as u8;
            written += 1;
        }
    }
    if bits.flag()? {
        undo_move_to_front(entries);
    }
    Ok(())
}

fn undo_move_to_front(entries: &mut [u8]) {
    let mut order: [u8; 256] = std::array::from_fn(|index| index as u8);
    for entry in entries {
        let index = usize::from(*entry);
        *entry = order[index];
        order[..=index].rotate_right(1);
    }
}
