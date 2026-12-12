//! Huffman tables (T.88 Annex B): the standard tables, tables from table segments and the
//! symbol ID tables of text regions, all decoded as binary trees.

mod standard;

use std::num::NonZeroU32;
use std::sync::Arc;

use crate::interpreter::codec::jbig2::error::{HuffmanError, ParseError, Result};
use crate::interpreter::codec::jbig2::memory::MemoryBudget;
use crate::interpreter::codec::jbig2::reader::Reader;

pub(crate) use standard::{
    TABLE_B1, TABLE_B2, TABLE_B3, TABLE_B4, TABLE_B5, TABLE_B6, TABLE_B7, TABLE_B8, TABLE_B9,
    TABLE_B10, TABLE_B11, TABLE_B12, TABLE_B13, TABLE_B14, TABLE_B15,
};

#[derive(Debug, Clone)]
pub(crate) enum HuffmanTable {
    /// One of the standard tables of Annex B.
    Standard(&'static [HuffmanNode]),
    /// A table built from code lengths.
    Custom(Arc<[HuffmanNode]>),
}

impl HuffmanTable {
    fn nodes(&self) -> &[HuffmanNode] {
        match self {
            Self::Standard(nodes) => nodes,
            Self::Custom(nodes) => nodes,
        }
    }

    /// The bytes a table holds beyond its handle: the nodes of a custom table.
    pub(crate) fn memory_size(&self) -> usize {
        match self {
            Self::Standard(_) => 0,
            Self::Custom(nodes) => size_of_val(&**nodes),
        }
    }

    /// Decode a value, or `None` for the out-of-band value.
    pub(crate) fn decode(&self, reader: &mut Reader<'_>) -> Result<Option<i32>> {
        HuffmanNode::decode_from(self.nodes(), 0, reader)
    }

    pub(crate) fn decode_no_oob(&self, reader: &mut Reader<'_>) -> Result<i32> {
        Ok(self.decode(reader)?.ok_or(HuffmanError::UnexpectedOob)?)
    }

    /// Build a table from its lines, assigning the prefix codes as Annex B describes: by
    /// prefix length, and in table order within a length.
    pub(crate) fn build(lines: &[TableLine]) -> Result<Self> {
        let max_prefix_length = lines.iter().map(|l| l.prefix_length).max().unwrap_or(0);

        // A counting sort of the lines by prefix length; lines of length 0 get no code.
        let mut starts = [0_usize; 257];
        for line in lines {
            starts[usize::from(line.prefix_length) + 1] += 1;
        }
        for length in 1..starts.len() {
            starts[length] += starts[length - 1];
        }
        let mut by_length = vec![0_usize; lines.len()];
        let mut next = starts;
        for (index, line) in lines.iter().enumerate() {
            let slot = &mut next[usize::from(line.prefix_length)];
            by_length[*slot] = index;
            *slot += 1;
        }

        let mut nodes = vec![HuffmanNode::new_intermediate()];

        // Prefix lengths go up to 255, so codes are bit vectors; `None` once a code overflows its length.
        let mut current_code = Some(Vec::with_capacity(max_prefix_length as usize));

        for &index in &by_length[starts[1]..] {
            let line = &lines[index];
            let code = current_code.as_mut().ok_or(HuffmanError::InvalidCode)?;
            code.resize(usize::from(line.prefix_length), false);
            Self::insert_code(&mut nodes, code, line)?;

            match code.iter().rposition(|&bit| !bit) {
                Some(i) => {
                    code[i] = true;
                    code[i + 1..].fill(false);
                }
                None => current_code = None,
            }
        }

        Ok(Self::Custom(nodes.into()))
    }

    pub(crate) fn build_uniform(num_symbols: u32, code_length: u32) -> Result<Self> {
        let lines: Vec<TableLine> = (0..num_symbols)
            .map(|i| TableLine::new(i as i32, code_length as u8, 0))
            .collect();
        Self::build(&lines)
    }

    fn insert_code(nodes: &mut Vec<HuffmanNode>, code: &[bool], line: &TableLine) -> Result<()> {
        let mut node_index = 0;

        for &bit in code {
            node_index = match nodes[node_index as usize].get_child(!bit) {
                Some(idx) => idx.get(),
                None => {
                    let new_idx =
                        NonZeroU32::new(nodes.len() as u32).ok_or(HuffmanError::InvalidCode)?;
                    nodes.push(HuffmanNode::new_intermediate());
                    nodes[node_index as usize].set_child(!bit, new_idx)?;
                    new_idx.get()
                }
            };
        }

        nodes[node_index as usize] = HuffmanNode::new_leaf(
            line.range_low,
            line.range_length,
            line.is_lower,
            line.is_out_of_band,
        );

        Ok(())
    }

    /// Read the table of a table segment, charging its lines and nodes to `budget`.
    pub(crate) fn read_custom(reader: &mut Reader<'_>, budget: &mut MemoryBudget) -> Result<Self> {
        let flags = reader.read_byte().ok_or(ParseError::UnexpectedEof)?;

        let has_out_of_band = (flags & 1) != 0;
        let prefix_length_bits = ((flags >> 1) & 7) + 1;
        let range_length_bits = ((flags >> 4) & 7) + 1;

        let minimum_value = reader.read_i32().ok_or(ParseError::UnexpectedEof)?;

        let maximum_value = reader.read_i32().ok_or(ParseError::UnexpectedEof)?;

        let mut lines = Vec::new();
        let mut current_range_low = minimum_value;

        while current_range_low < maximum_value {
            let prefix_length = reader
                .read_bits(prefix_length_bits)
                .ok_or(HuffmanError::InvalidCode)? as u8;
            let range_length = reader
                .read_bits(range_length_bits)
                .ok_or(HuffmanError::InvalidCode)? as u8;

            budget.charge(size_of::<TableLine>())?;
            lines.push(TableLine::new(
                current_range_low,
                prefix_length,
                range_length,
            ));

            let range_size = 1_i64
                .checked_shl(range_length as u32)
                .ok_or(HuffmanError::InvalidCode)?;
            let next_range_low = (current_range_low as i64)
                .checked_add(range_size)
                .ok_or(HuffmanError::InvalidCode)?;
            current_range_low =
                i32::try_from(next_range_low).map_err(|_| HuffmanError::InvalidCode)?;
        }

        lines.push(TableLine::lower(
            i64::from(minimum_value) - 1,
            reader
                .read_bits(prefix_length_bits)
                .ok_or(HuffmanError::InvalidCode)? as u8,
            32,
        ));

        lines.push(TableLine::upper(
            maximum_value,
            reader
                .read_bits(prefix_length_bits)
                .ok_or(HuffmanError::InvalidCode)? as u8,
            32,
        ));

        if has_out_of_band {
            lines.push(TableLine::oob(
                reader
                    .read_bits(prefix_length_bits)
                    .ok_or(HuffmanError::InvalidCode)? as u8,
            ));
        }

        // The lines charged above bound the nodes, which are charged once they are built.
        let table = Self::build(&lines)?;
        budget.charge(table.memory_size())?;

        Ok(table)
    }
}

/// A line of a Huffman table: the codes of `prefix_length` bits followed by `range_length`
/// bits of offset from `range_low`.
pub(crate) struct TableLine {
    pub(crate) range_low: i64,
    pub(crate) prefix_length: u8,
    pub(crate) range_length: u8,
    pub(crate) is_lower: bool,
    pub(crate) is_out_of_band: bool,
}

impl TableLine {
    pub(crate) const fn new(range_low: i32, prefix_length: u8, range_length: u8) -> Self {
        Self {
            range_low: range_low as i64,
            prefix_length,
            range_length,
            is_lower: false,
            is_out_of_band: false,
        }
    }

    /// The lower range line, which counts down from `range_high`.
    const fn lower(range_high: i64, prefix_length: u8, range_length: u8) -> Self {
        Self {
            range_low: range_high,
            prefix_length,
            range_length,
            is_lower: true,
            is_out_of_band: false,
        }
    }

    const fn upper(range_low: i32, prefix_length: u8, range_length: u8) -> Self {
        Self {
            range_low: range_low as i64,
            prefix_length,
            range_length,
            is_lower: false,
            is_out_of_band: false,
        }
    }

    const fn oob(prefix_length: u8) -> Self {
        Self {
            range_low: 0,
            prefix_length,
            range_length: 0,
            is_lower: false,
            is_out_of_band: true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum HuffmanNode {
    Intermediate {
        zero: Option<NonZeroU32>,
        one: Option<NonZeroU32>,
    },
    Leaf(LeafData),
}

impl HuffmanNode {
    fn new_intermediate() -> Self {
        Self::Intermediate {
            zero: None,
            one: None,
        }
    }

    fn new_leaf(range_low: i64, range_length: u8, is_lower: bool, is_out_of_band: bool) -> Self {
        Self::Leaf(LeafData {
            range_low,
            range_length,
            is_lower,
            is_out_of_band,
        })
    }

    fn get_child(&self, child_zero: bool) -> Option<NonZeroU32> {
        match self {
            Self::Intermediate { zero, one } => {
                if child_zero {
                    *zero
                } else {
                    *one
                }
            }
            Self::Leaf(_) => None,
        }
    }

    fn set_child(
        &mut self,
        child_zero: bool,
        index: NonZeroU32,
    ) -> core::result::Result<(), HuffmanError> {
        match self {
            Self::Intermediate { zero, one } => {
                if child_zero {
                    *zero = Some(index);
                } else {
                    *one = Some(index);
                }
                Ok(())
            }
            Self::Leaf(_) => Err(HuffmanError::ConflictingCodes),
        }
    }

    fn decode_from(
        nodes: &[Self],
        mut node_index: u32,
        reader: &mut Reader<'_>,
    ) -> Result<Option<i32>> {
        loop {
            match nodes[node_index as usize] {
                Self::Intermediate { zero, one } => {
                    let bit = reader.read_bit().ok_or(ParseError::UnexpectedEof)?;
                    let child_index = if bit == 0 { zero } else { one };
                    node_index = child_index.ok_or(HuffmanError::InvalidCode)?.get();
                }
                Self::Leaf(leaf) => {
                    if leaf.is_out_of_band {
                        return Ok(None);
                    }

                    let range_offset = i64::from(
                        reader
                            .read_bits(leaf.range_length)
                            .ok_or(HuffmanError::InvalidCode)?,
                    );

                    let value = if leaf.is_lower {
                        leaf.range_low - range_offset
                    } else {
                        leaf.range_low + range_offset
                    };

                    return Ok(Some(
                        i32::try_from(value).map_err(|_| HuffmanError::InvalidCode)?,
                    ));
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LeafData {
    range_low: i64,
    range_length: u8,
    is_lower: bool,
    is_out_of_band: bool,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::interpreter::codec::jbig2::error::DecodeError;

    /// Packs a string of `0` and `1` MSB-first into bytes, padding the last byte with zeros.
    fn bits(code: &str) -> Vec<u8> {
        let bits: Vec<u8> = code
            .bytes()
            .filter(|b| *b != b' ')
            .map(|b| b - b'0')
            .collect();

        bits.chunks(8)
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0, |byte, (i, bit)| byte | (bit << (7 - i)))
            })
            .collect()
    }

    fn decode(table: &HuffmanTable, code: &str) -> Result<Option<i32>> {
        table.decode(&mut Reader::new(&bits(code)))
    }

    #[test]
    fn table_b1() {
        assert_eq!(decode(&TABLE_B1, "0 0101"), Ok(Some(5)));
        assert_eq!(decode(&TABLE_B1, "10 00000001"), Ok(Some(17)));
        assert_eq!(decode(&TABLE_B1, "110 1111111111111111"), Ok(Some(65807)));
        assert_eq!(
            decode(&TABLE_B1, &format!("111 {:032b}", 7)),
            Ok(Some(65815))
        );
    }

    // The lines of table B.15, whose codes the prefix code assignment reproduces.
    fn table_b15_lines() -> Vec<TableLine> {
        vec![
            TableLine::new(-24, 7, 4),
            TableLine::new(-8, 6, 2),
            TableLine::new(-4, 5, 1),
            TableLine::new(-2, 4, 0),
            TableLine::new(-1, 3, 0),
            TableLine::new(0, 1, 0),
            TableLine::new(1, 3, 0),
            TableLine::new(2, 4, 0),
            TableLine::new(3, 5, 1),
            TableLine::new(5, 6, 2),
            TableLine::new(9, 7, 4),
            TableLine::lower(-25, 7, 32),
            TableLine::upper(25, 7, 32),
        ]
    }

    #[test]
    fn table_b15_matches_the_built_table() {
        let built = HuffmanTable::build(&table_b15_lines()).unwrap();
        let cases = [
            ("0", 0),
            ("100", -1),
            ("101", 1),
            ("1100", -2),
            ("1101", 2),
            ("11100 1", -3),
            ("11101 1", 4),
            ("111100 11", -5),
            ("111101 00", 5),
            ("1111100 0000", -24),
            ("1111101 1111", 24),
        ];

        for (code, value) in cases {
            assert_eq!(decode(&TABLE_B15, code), Ok(Some(value)), "{code}");
            assert_eq!(decode(&built, code), Ok(Some(value)), "{code}");
        }

        for (code, value) in [("1111110", -25 - 3), ("1111111", 25 + 3)] {
            let code = format!("{code} {:032b}", 3);
            assert_eq!(decode(&TABLE_B15, &code), Ok(Some(value)), "{code}");
            assert_eq!(decode(&built, &code), Ok(Some(value)), "{code}");
        }
    }

    #[test]
    fn out_of_band_and_truncated_codes() {
        // B.2 ends with the out-of-band code 111111.
        assert_eq!(decode(&TABLE_B2, "111111"), Ok(None));
        assert_eq!(
            TABLE_B2.decode_no_oob(&mut Reader::new(&bits("111111"))),
            Err(DecodeError::Huffman(HuffmanError::UnexpectedOob))
        );
        assert_eq!(
            TABLE_B1.decode(&mut Reader::new(&[])),
            Err(DecodeError::Parse(ParseError::UnexpectedEof))
        );
    }
}
