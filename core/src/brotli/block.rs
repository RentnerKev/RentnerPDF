//! Block types: a meta-block can switch between several prefix codes for its
//! literals, commands and distances.

use super::code::Code;
use crate::deflate::{Bits, Invalid};

/// Base count and extra bits of the block lengths.
#[rustfmt::skip]
const LENGTHS: [(u16, u8); 26] = [
    (1, 2), (5, 2), (9, 2), (13, 2), (17, 3), (25, 3), (33, 3), (41, 3), (49, 4),
    (65, 4), (81, 4), (97, 4), (113, 5), (145, 5), (177, 5), (209, 5), (241, 6), (305, 6),
    (369, 7), (497, 8), (753, 9), (1265, 10), (2289, 11), (4337, 12), (8433, 13), (16625, 24),
];

/// The length of the only block where the types do not switch: the longest
/// meta-block.
const WHOLE: usize = 1 << 24;

pub(super) struct Categories {
    pub(super) literals: Blocks,
    pub(super) commands: Blocks,
    pub(super) distances: Blocks,
}

impl Categories {
    pub(super) fn read(bits: &mut Bits<'_>) -> Result<Self, Invalid> {
        Ok(Self {
            literals: Blocks::read(bits)?,
            commands: Blocks::read(bits)?,
            distances: Blocks::read(bits)?,
        })
    }
}

/// The blocks of one category.
pub(super) struct Blocks {
    types: usize,
    current: usize,
    previous: usize,
    /// The symbols left in the current block.
    left: usize,
    /// The codes of the next block's type and length.
    codes: Option<(Code, Code)>,
}

impl Blocks {
    fn read(bits: &mut Bits<'_>) -> Result<Self, Invalid> {
        let types = bits.read_count()?;
        let mut blocks = Self {
            types,
            current: 0,
            previous: 1,
            left: WHOLE,
            codes: None,
        };
        if types > 1 {
            let kinds = Code::read(bits, types + 2)?;
            let lengths = Code::read(bits, LENGTHS.len())?;
            blocks.left = length(bits, &lengths)?;
            blocks.codes = Some((kinds, lengths));
        }
        Ok(blocks)
    }

    pub(super) fn types(&self) -> usize {
        self.types
    }

    /// The block type of the next symbol.
    #[inline]
    pub(super) fn next(&mut self, bits: &mut Bits<'_>) -> Result<usize, Invalid> {
        if self.left == 0 {
            self.switch(bits)?;
        }
        self.left -= 1;
        Ok(self.current)
    }

    fn switch(&mut self, bits: &mut Bits<'_>) -> Result<(), Invalid> {
        let (kinds, lengths) = self.codes.as_ref().ok_or(Invalid)?;
        let next = match kinds.symbol(bits)? {
            0 => self.previous,
            1 => (self.current + 1) % self.types,
            kind => kind - 2,
        };
        self.previous = self.current;
        self.current = next;
        self.left = length(bits, lengths)?;
        Ok(())
    }
}

fn length(bits: &mut Bits<'_>, code: &Code) -> Result<usize, Invalid> {
    let (base, extra) = LENGTHS[code.symbol(bits)?];
    Ok(usize::from(base) + bits.read_long(extra)?)
}
