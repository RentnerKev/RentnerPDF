//! Writes a font file from its tables: the subsets that documents embed and
//! the fonts unpacked from web fonts.

use std::borrow::Cow;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct FontTables<'a>(BTreeMap<[u8; 4], Cow<'a, [u8]>>);

impl<'a> FontTables<'a> {
    pub(crate) fn add(&mut self, tag: &[u8; 4], bytes: impl Into<Cow<'a, [u8]>>) -> &mut Self {
        self.0.insert(*tag, bytes.into());
        self
    }

    pub(crate) fn contains(&self, tag: &[u8; 4]) -> bool {
        self.0.contains_key(tag)
    }

    pub(crate) fn get(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.0.get(tag).map(|table| &**table)
    }

    /// The font file; `None` if the tables do not fit the fields of the format.
    pub(crate) fn finish(self) -> Option<Vec<u8>> {
        // OpenType's recommended physical order for the tables emitted by the subsetter.
        // Unlisted tables follow in tag order. For CFF this includes hmtx.
        let cff = self.contains(b"CFF ") || self.contains(b"CFF2");
        let order: &[&[u8; 4]] = if cff {
            &[b"head", b"hhea", b"maxp", b"name", b"post", b"CFF "]
        } else {
            &[
                b"head", b"hhea", b"maxp", b"hmtx", b"fpgm", b"prep", b"cvt ", b"loca", b"glyf",
                b"name", b"post",
            ]
        };
        let count = u16::try_from(self.0.len()).ok()?;
        let record_bytes = count.checked_mul(16)?;
        let selector = count.max(1).ilog2() as u16;
        let search_range = (1_u16 << selector).checked_mul(16)?;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(if cff { b"OTTO" } else { b"\0\x01\0\0" });
        for field in [
            count,
            search_range,
            selector,
            record_bytes.saturating_sub(search_range),
        ] {
            bytes.extend_from_slice(&field.to_be_bytes());
        }
        let directory_end = 12 + usize::from(record_bytes);
        bytes.resize(directory_end, 0);

        // Iterating the map assigns the directory slots in ascending tag order.
        let mut tables: Vec<_> = self.0.into_iter().enumerate().collect();
        tables.sort_by_key(|(_, (tag, _))| {
            order.iter().position(|&t| t == tag).unwrap_or(order.len())
        });
        let mut table_sum = 0_u32;
        let mut adjustment_offset = None;
        for (index, (tag, data)) in tables {
            let start = bytes.len();
            let offset = u32::try_from(start).ok()?;
            let length = u32::try_from(data.len()).ok()?;
            let end = offset
                .checked_add(length)
                .and_then(|n| n.checked_next_multiple_of(4))?;
            bytes.extend_from_slice(&data);
            bytes.resize(end as usize, 0);
            if &tag == b"head" && length >= 12 {
                bytes[start + 8..start + 12].fill(0);
                adjustment_offset = Some(start + 8);
            }
            let sum = checksum(&bytes[start..]);
            table_sum = table_sum.wrapping_add(sum);
            let record = 12 + 16 * index;
            bytes[record..record + 4].copy_from_slice(&tag);
            bytes[record + 4..record + 8].copy_from_slice(&sum.to_be_bytes());
            bytes[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
            bytes[record + 12..record + 16].copy_from_slice(&length.to_be_bytes());
        }
        if let Some(offset) = adjustment_offset {
            let sum = table_sum.wrapping_add(checksum(&bytes[..directory_end]));
            bytes[offset..offset + 4]
                .copy_from_slice(&0xB1B0_AFBA_u32.wrapping_sub(sum).to_be_bytes());
        }
        Some(bytes)
    }
}

/// All tables and the directory are padded to four-byte boundaries.
fn checksum(bytes: &[u8]) -> u32 {
    bytes.as_chunks::<4>().0.iter().fold(0_u32, |sum, &word| {
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

#[cfg(test)]
mod tests;
