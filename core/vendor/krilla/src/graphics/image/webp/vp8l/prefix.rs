//! Canonical prefix codes and the code-length alphabet (RFC 9649 §3.7.2.1).

use super::{BitReader, Error, Result};

const LENGTH_ORDER: [usize; 19] = [
    17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const LEAF: u16 = 1 << 15;

pub(super) enum Prefix {
    Constant(u16),
    Tree(Vec<[u16; 2]>),
}

impl Prefix {
    pub(super) fn read(bits: &mut BitReader<'_>, alphabet: usize) -> Result<Self> {
        if bits.read(1)? != 0 {
            let pair = bits.read(1)? != 0;
            let width = if bits.read(1)? == 0 { 1 } else { 8 };
            let first = bits.read(width)? as u16;
            if usize::from(first) >= alphabet {
                return Err(Error::Invalid("invalid VP8L prefix symbol"));
            }
            if !pair {
                return Ok(Self::Constant(first));
            }
            let second = bits.read(8)? as u16;
            if first == second || usize::from(second) >= alphabet {
                return Err(Error::Invalid("invalid VP8L prefix symbol pair"));
            }
            return Ok(Self::Tree(vec![[
                LEAF | first.min(second),
                LEAF | first.max(second),
            ]]));
        }

        let mut lengths = [0; 19];
        let count = 4 + bits.read(4)? as usize;
        for &symbol in &LENGTH_ORDER[..count] {
            lengths[symbol] = bits.read(3)? as u8;
        }
        let length_tree = Self::canonical(&lengths)?;
        let codes = if bits.read(1)? == 0 {
            alphabet
        } else {
            let width = 2 + 2 * bits.read(3)? as u8;
            let count = 2 + bits.read(width)? as usize;
            if count > alphabet {
                return Err(Error::Invalid("too many VP8L prefix lengths"));
            }
            count
        };
        let mut lengths = [0; 256 + 24 + (1 << 11)];
        let lengths = &mut lengths[..alphabet];
        let mut position = 0;
        let mut last_nonzero = 8;
        for _ in 0..codes {
            if position == alphabet {
                break;
            }
            let code = length_tree.symbol(bits)?;
            let (length, count) = match code {
                16 => (last_nonzero, 3 + bits.read(2)? as usize),
                17 => (0, 3 + bits.read(3)? as usize),
                18 => (0, 11 + bits.read(7)? as usize),
                length => (length as u8, 1),
            };
            lengths
                .get_mut(position..position + count)
                .ok_or(Error::Invalid("VP8L prefix repeat exceeds its alphabet"))?
                .fill(length);
            position += count;
            if length != 0 {
                last_nonzero = length;
            }
        }
        Self::canonical(lengths)
    }

    fn canonical(lengths: &[u8]) -> Result<Self> {
        let mut counts = [0u16; 16];
        let mut last = 0;
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                counts[usize::from(length)] += 1;
                last = symbol;
            }
        }
        let leaves: u16 = counts.iter().sum();
        if leaves == 1 && counts[1] == 1 {
            return Ok(Self::Constant(last as u16));
        }
        let mut next = [0u16; 16];
        for length in 1..16 {
            next[length] = (next[length - 1] + counts[length - 1]) << 1;
            if next[length] + counts[length] > 1 << length {
                return Err(Error::Invalid("oversubscribed VP8L prefix tree"));
            }
        }
        if next[15] + counts[15] != 1 << 15 {
            return Err(Error::Invalid("incomplete VP8L prefix tree"));
        }

        let mut nodes = Vec::with_capacity(usize::from(leaves - 1));
        nodes.push([0; 2]);
        for (symbol, &length) in lengths.iter().enumerate().filter(|(_, len)| **len != 0) {
            let prefix = &mut next[usize::from(length)];
            let mut node = 0;
            for shift in (1..length).rev() {
                let edge = usize::from((*prefix >> shift) & 1);
                let child = nodes[node][edge];
                if child == 0 {
                    nodes[node][edge] = nodes.len() as u16;
                    node = nodes.len();
                    nodes.push([0; 2]);
                } else {
                    node = usize::from(child);
                }
            }
            nodes[node][usize::from(*prefix & 1)] = LEAF | symbol as u16;
            *prefix += 1;
        }
        Ok(Self::Tree(nodes))
    }

    pub(super) fn symbol(&self, bits: &mut BitReader<'_>) -> Result<usize> {
        match self {
            Self::Constant(value) => Ok(usize::from(*value)),
            Self::Tree(nodes) => {
                let mut index = 0;
                loop {
                    let child = nodes[index][bits.read(1)? as usize];
                    if child & LEAF != 0 {
                        return Ok(usize::from(child & !LEAF));
                    }
                    index = usize::from(child);
                }
            }
        }
    }
}
