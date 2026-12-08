//! Writes the sfnt container for the tables in an embedded font subset.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::Error;

#[derive(Default)]
pub(super) struct FontTables<'a>(BTreeMap<[u8; 4], Cow<'a, [u8]>>);

impl<'a> FontTables<'a> {
    pub(super) fn add(&mut self, tag: &[u8; 4], bytes: impl Into<Cow<'a, [u8]>>) -> &mut Self {
        self.0.insert(*tag, bytes.into());
        self
    }

    pub(super) fn finish(self) -> Result<Vec<u8>, Error> {
        // OpenType's recommended physical order for the tables emitted by the subsetter.
        // Unlisted tables follow in tag order. For CFF this includes hmtx.
        let cff = self.0.contains_key(b"CFF ");
        let order: &[&[u8; 4]] = if cff {
            &[b"head", b"hhea", b"maxp", b"name", b"post", b"CFF "]
        } else {
            &[
                b"head", b"hhea", b"maxp", b"hmtx", b"fpgm", b"prep", b"cvt ", b"loca", b"glyf",
                b"name", b"post",
            ]
        };
        let count = u16::try_from(self.0.len()).map_err(|_| Error::Size)?;
        let record_bytes = count.checked_mul(16).ok_or(Error::Size)?;
        let selector = count.max(1).ilog2() as u16;
        let search_range = (1_u16 << selector).checked_mul(16).ok_or(Error::Size)?;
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
            let offset = u32::try_from(start).map_err(|_| Error::Size)?;
            let length = u32::try_from(data.len()).map_err(|_| Error::Size)?;
            let end = offset
                .checked_add(length)
                .and_then(|n| n.checked_next_multiple_of(4))
                .ok_or(Error::Size)?;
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
        Ok(bytes)
    }
}

/// All tables and the directory are padded to four-byte boundaries.
fn checksum(bytes: &[u8]) -> u32 {
    bytes.as_chunks::<4>().0.iter().fold(0_u32, |sum, &word| {
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

#[cfg(test)]
mod tests {
    use super::{Error, FontTables};

    #[test]
    fn cff_directory_padding_and_head_adjustment() -> Result<(), Error> {
        let mut tables = FontTables::default();
        tables.add(b"CFF ", &[0x81, 4, 0xfe][..]);
        tables.add(b"head", &[0, 0, 0, 1, 0, 0, 0, 0, 9, 9, 9, 9][..]);
        // Complete sfnt produced by write-fonts 0.48.1 for these tables.
        let expected = [
            b"OTTO".as_slice(),
            &[0, 2, 0, 32, 0, 1, 0, 0],
            b"CFF ",
            &[0x81, 4, 0xfe, 0, 0, 0, 0, 56, 0, 0, 0, 3],
            b"head",
            &[0, 0, 0, 1, 0, 0, 0, 44, 0, 0, 0, 12],
            &[0, 0, 0, 1, 0, 0, 0, 0, 0xb4, 0xa3, 0xb7, 0x52],
            &[0x81, 4, 0xfe, 0],
        ]
        .concat();
        assert_eq!(tables.finish()?, expected);
        Ok(())
    }
}
