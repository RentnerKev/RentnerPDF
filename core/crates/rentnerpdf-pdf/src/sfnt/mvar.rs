//! The `MVAR` table: variations of global metrics.

use super::fixed::{F2Dot14, Fixed};
use super::read::{Records, field};
use super::variations::{DeltaSetIndex, ItemVariationStore};
use super::{ReadError, Tag};

/// The `MVAR` table.
#[derive(Clone, Copy)]
pub(crate) struct Mvar<'a>(&'a [u8]);

impl<'a> Mvar<'a> {
    /// version, reserved, valueRecordSize, valueRecordCount and
    /// itemVariationStoreOffset.
    const SIZE: usize = 12;
    /// A value record: a tag and a delta-set index.
    const RECORD: usize = 8;

    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The delta of the metric `tag`, found by a binary search of the value
    /// records; an error if no record has the tag or the store is missing.
    pub(crate) fn metric_delta(&self, tag: Tag, coords: &[F2Dot14]) -> Result<Fixed, ReadError> {
        let count: u16 = field(self.0, 8);
        let records = Records::new(self.0, Self::SIZE, usize::from(count), Self::RECORD);
        let (mut low, mut high) = (0, records.len());
        while low < high {
            let middle = (low + high) / 2;
            let record = records.get(middle).unwrap_or_default();
            let record_tag = Tag::new(&[
                field(record, 0),
                field(record, 1),
                field(record, 2),
                field(record, 3),
            ]);
            match tag.cmp(&record_tag) {
                std::cmp::Ordering::Less => high = middle,
                std::cmp::Ordering::Greater => low = middle + 1,
                std::cmp::Ordering::Equal => {
                    let offset: u16 = field(self.0, 10);
                    if offset == 0 {
                        return Err(ReadError::NullOffset);
                    }
                    let data = self
                        .0
                        .get(usize::from(offset)..)
                        .ok_or(ReadError::OutOfBounds)?;
                    let store = ItemVariationStore::read(data)?;
                    let index = DeltaSetIndex {
                        outer: field(record, 4),
                        inner: field(record, 6),
                    };
                    return Ok(Fixed::from_i32(store.compute_delta(index, coords)?));
                }
            }
        }
        Err(ReadError::OutOfBounds)
    }
}
