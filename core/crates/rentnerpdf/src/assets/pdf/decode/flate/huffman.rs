use std::sync::LazyLock;

use super::{Bits, Stop};

const MAX_CODE_BITS: u8 = 15;
const FAST_BITS: u8 = 9;
const MAX_SYMBOLS: usize = 288;
const MAX_LITERAL_CODES: usize = 286;
// Preserve the dynamic header limit accepted by zlib and miniz_oxide.
const MAX_DISTANCE_CODES: usize = 30;
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

pub(super) struct Tables {
    pub(super) literals: Huffman,
    pub(super) distances: Huffman,
}

impl Tables {
    pub(super) fn fixed() -> Result<&'static Self, Stop> {
        static FIXED: LazyLock<Result<Tables, Stop>> = LazyLock::new(|| {
            let mut literals = [8; MAX_SYMBOLS];
            literals[144..256].fill(9);
            literals[256..280].fill(7);
            Ok(Tables {
                literals: Huffman::new(&literals, false)?,
                distances: Huffman::new(&[5; 32], false)?,
            })
        });
        FIXED.as_ref().map_err(|_| Stop::Irregular)
    }

    pub(super) fn dynamic(bits: &mut Bits<'_>) -> Result<Self, Stop> {
        let literal_count = usize::from(bits.read(5)?) + 257;
        let distance_count = usize::from(bits.read(5)?) + 1;
        let code_length_count = usize::from(bits.read(4)?) + 4;
        if literal_count > MAX_LITERAL_CODES || distance_count > MAX_DISTANCE_CODES {
            return Err(Stop::Irregular);
        }

        let mut code_lengths = [0; CODE_LENGTH_ORDER.len()];
        for &symbol in &CODE_LENGTH_ORDER[..code_length_count] {
            code_lengths[symbol] = bits.read(3)? as u8;
        }
        let code_lengths = Huffman::new(&code_lengths, false)?;

        // A repeat may cross from the literal lengths into the distance lengths.
        let mut lengths = [0; MAX_LITERAL_CODES + MAX_DISTANCE_CODES];
        let lengths = &mut lengths[..literal_count + distance_count];
        let mut written = 0;
        while written < lengths.len() {
            let (length, count) = match code_lengths.symbol(bits)? {
                length @ 0..=15 => (length as u8, 1),
                16 if written != 0 => (lengths[written - 1], 3 + usize::from(bits.read(2)?)),
                17 => (0, 3 + usize::from(bits.read(3)?)),
                18 => (0, 11 + usize::from(bits.read(7)?)),
                _ => return Err(Stop::Irregular),
            };
            let end = written + count;
            lengths
                .get_mut(written..end)
                .ok_or(Stop::Irregular)?
                .fill(length);
            written = end;
        }

        let (literals, distances) = lengths.split_at(literal_count);
        if literals[256] == 0 {
            return Err(Stop::Irregular);
        }
        Ok(Self {
            literals: Huffman::new(literals, true)?,
            distances: Huffman::new(distances, true)?,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct CodeRange {
    first_code: u16,
    first_symbol: u16,
    count: u16,
}

pub(super) struct Huffman {
    ranges: [CodeRange; MAX_CODE_BITS as usize + 1],
    symbols: [u16; MAX_SYMBOLS],
    // Each entry packs a symbol and its length (low four bits). Zero is a miss.
    fast: [u16; 1 << FAST_BITS],
    max_length: u8,
}

impl Huffman {
    fn new(lengths: &[u8], allow_degenerate: bool) -> Result<Self, Stop> {
        if lengths.len() > MAX_SYMBOLS {
            return Err(Stop::Irregular);
        }
        let mut table = Self {
            ranges: [CodeRange::default(); MAX_CODE_BITS as usize + 1],
            symbols: [0; MAX_SYMBOLS],
            fast: [0; 1 << FAST_BITS],
            max_length: 0,
        };
        for &length in lengths {
            if length != 0 {
                table
                    .ranges
                    .get_mut(usize::from(length))
                    .ok_or(Stop::Irregular)?
                    .count += 1;
                table.max_length = table.max_length.max(length);
            }
        }

        // Shorter codes come first, and equal lengths are sorted by symbol.
        let mut end_code = 0;
        let mut end_symbol = 0;
        for length in 1..=table.max_length {
            let range = &mut table.ranges[usize::from(length)];
            range.first_code = end_code << 1;
            range.first_symbol = end_symbol;
            end_code = range.first_code + range.count;
            end_symbol += range.count;
            if end_code > 1 << length {
                return Err(Stop::Irregular);
            }
        }
        // Literal and distance alphabets may have a single one-bit code.
        // An empty distance alphabet is also legal for literal-only blocks.
        if end_code != 1 << table.max_length && !(allow_degenerate && table.max_length <= 1) {
            return Err(Stop::Irregular);
        }

        let fast_size = 1 << table.max_length.min(FAST_BITS);
        let mut next_symbol = table.ranges.map(|range| range.first_symbol);
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let symbol = symbol as u16;
            let ordinal = &mut next_symbol[usize::from(length)];
            table.symbols[usize::from(*ordinal)] = symbol;
            if length <= FAST_BITS {
                let range = table.ranges[usize::from(length)];
                let code = range.first_code + (*ordinal - range.first_symbol);
                let prefix = usize::from(code.reverse_bits() >> (16 - length));
                let entry = (symbol << 4) | u16::from(length);
                for slot in (prefix..fast_size).step_by(1 << length) {
                    table.fast[slot] = entry;
                }
            }
            *ordinal += 1;
        }
        Ok(table)
    }

    pub(super) fn symbol(&self, bits: &mut Bits<'_>) -> Result<u16, Stop> {
        if self.max_length == 0 {
            return Err(Stop::Irregular);
        }

        let mut code = 0;
        let mut read = 0;
        let fast_bits = self.max_length.min(FAST_BITS);
        if let Some(prefix) = bits.peek(fast_bits) {
            let entry = self.fast[usize::from(prefix)];
            let length = (entry & 15) as u8;
            if length != 0 {
                bits.discard(length);
                return Ok(entry >> 4);
            }
            bits.discard(fast_bits);
            code = prefix.reverse_bits() >> (16 - fast_bits);
            read = fast_bits;
        }

        // Continue a long code, or start with one bit when lookahead ran out.
        for length in read + 1..=self.max_length {
            code = (code << 1) | bits.read(1)?;
            let range = self.ranges[usize::from(length)];
            if let Some(offset) = code.checked_sub(range.first_code)
                && offset < range.count
            {
                return Ok(self.symbols[usize::from(range.first_symbol + offset)]);
            }
        }
        Err(Stop::Irregular)
    }
}
