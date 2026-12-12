//! Variation region scalars for CFF2 DICTs and charstrings.

use super::Error;
use super::fixed::Fixed;
use crate::fonts::sfnt::F2Dot14;
use crate::fonts::sfnt::read::Array;
use crate::fonts::sfnt::variations::{ItemVariationStore, RegionList};

/// Keep common blends allocation-free, computing any other scalars on demand.
const CACHED_SCALARS: usize = 16;

pub(super) struct BlendState<'a> {
    store: ItemVariationStore<'a>,
    coords: &'a [F2Dot14],
    store_index: u16,
    regions: RegionList<'a>,
    indices: Array<'a, u16>,
    cached: [Fixed; CACHED_SCALARS],
}

impl<'a> BlendState<'a> {
    pub(super) fn new(
        store: ItemVariationStore<'a>,
        coords: &'a [F2Dot14],
        store_index: u16,
    ) -> Result<Self, Error> {
        let (regions, indices) = store
            .region_indices(store_index)
            .map_err(|_| Error::InvalidVariationStoreIndex(store_index))?;
        let mut state = Self {
            store,
            coords,
            store_index,
            regions,
            indices,
            cached: [Fixed::ZERO; CACHED_SCALARS],
        };
        for index in 0..state.region_count().min(CACHED_SCALARS) {
            state.cached[index] = state.read_scalar(index)?;
        }
        Ok(state)
    }

    pub(super) fn select(&mut self, store_index: u16) -> Result<(), Error> {
        if self.store_index != store_index {
            *self = Self::new(self.store, self.coords, store_index)?;
        }
        Ok(())
    }

    pub(super) fn region_count(&self) -> usize {
        self.indices.len()
    }

    pub(super) fn scalar(&self, index: usize) -> Result<Fixed, Error> {
        self.cached
            .get(index)
            .copied()
            .map_or_else(|| self.read_scalar(index), Ok)
    }

    fn read_scalar(&self, index: usize) -> Result<Fixed, Error> {
        let region = self.indices.get(index).ok_or(Error::OutOfBounds)?;
        self.regions
            .scalar(region, self.coords)
            .map(|scalar| Fixed::from_bits(scalar.to_bits()))
            .map_err(|_| Error::OutOfBounds)
    }
}
