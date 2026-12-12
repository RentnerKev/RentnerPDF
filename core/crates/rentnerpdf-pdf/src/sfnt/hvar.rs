//! The `HVAR` table: variations of advance widths and side bearings.

use super::ReadError;
use super::fixed::{F2Dot14, Fixed};
use super::read::field;
use super::variations::{DeltaSetIndex, DeltaSetIndexMap, ItemVariationStore, resolve};

/// The `HVAR` table.
#[derive(Clone, Copy)]
pub(crate) struct Hvar<'a>(&'a [u8]);

impl<'a> Hvar<'a> {
    /// version, itemVariationStoreOffset and the three mapping offsets.
    const SIZE: usize = 20;

    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    fn item_variation_store(&self) -> Result<ItemVariationStore<'a>, ReadError> {
        ItemVariationStore::read(resolve(self.0, field(self.0, 4))?)
    }

    /// The mapping at the offset at `position`; `None` for a null offset.
    fn mapping(&self, position: usize) -> Option<Result<DeltaSetIndexMap<'a>, ReadError>> {
        let offset: u32 = field(self.0, position);
        (offset != 0).then(|| resolve(self.0, offset).and_then(DeltaSetIndexMap::read))
    }

    /// The delta of the advance width of `glyph`; glyphs map to the inner
    /// indices of the first item variation data without a mapping.
    pub(crate) fn advance_width_delta(
        &self,
        glyph: u32,
        coords: &[F2Dot14],
    ) -> Result<Fixed, ReadError> {
        if coords.is_empty() {
            return Ok(Fixed::ZERO);
        }
        let index = match self.mapping(8) {
            Some(Ok(mapping)) => mapping.get(glyph)?,
            _ => DeltaSetIndex {
                outer: 0,
                inner: glyph as u16,
            },
        };
        let store = self.item_variation_store()?;
        Ok(Fixed::from_i32(store.compute_delta(index, coords)?))
    }

    /// The vertical origin adjustment when this layout is used by VVAR.
    pub(crate) fn origin_delta(&self, glyph: u32, coords: &[F2Dot14]) -> Result<i32, ReadError> {
        let mapping = self.mapping(20).ok_or(ReadError::NullOffset)??;
        self.item_variation_store()?
            .compute_delta(mapping.get(glyph)?, coords)
    }

    /// The delta of the left side bearing of `glyph`; an error without a
    /// mapping.
    pub(crate) fn lsb_delta(&self, glyph: u32, coords: &[F2Dot14]) -> Result<Fixed, ReadError> {
        if coords.is_empty() {
            return Ok(Fixed::ZERO);
        }
        let index = match self.mapping(12) {
            Some(Ok(mapping)) => mapping.get(glyph)?,
            _ => return Err(ReadError::NullOffset),
        };
        let store = self.item_variation_store()?;
        Ok(Fixed::from_i32(store.compute_delta(index, coords)?))
    }
}
