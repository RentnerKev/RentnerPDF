//! The memory budget of a decode, which keeps malformed headers from allocating without bound.
//!
//! Upstream has no such limit. Sizes in the headers (image, tile, precinct and code-block
//! dimensions, tile and component counts) are charged before the buffers they imply are
//! allocated, so a malformed header fails with [`LimitError::MemoryLimitExceeded`] instead of
//! exhausting memory. Memory charged for a tile is released when the tile is decoded; memory
//! retained (the tiles and the decoded components) is kept until the image is decoded.

use crate::interpreter::codec::jpx::error::{LimitError, Result, bail};

/// The memory a single decode may use, like the JBIG2 decoder's limit.
pub(crate) const MEMORY_LIMIT: usize = 1 << 30;

pub(crate) struct MemoryBudget {
    limit: usize,
    retained: usize,
    tile: usize,
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self::new(MEMORY_LIMIT)
    }
}

impl MemoryBudget {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            retained: 0,
            tile: 0,
        }
    }

    /// Charge `count` values of type `T` for the current tile.
    pub(crate) fn charge<T>(&mut self, count: u64) -> Result<()> {
        let bytes = Self::bytes::<T>(count)?;
        self.check(bytes)?;
        self.tile += bytes;

        Ok(())
    }

    /// Charge `count` values of type `T` until the image is decoded.
    pub(crate) fn retain<T>(&mut self, count: u64) -> Result<()> {
        let bytes = Self::bytes::<T>(count)?;
        self.check(bytes)?;
        self.retained += bytes;

        Ok(())
    }

    /// The number of values of type `T` that still fit into the budget.
    pub(crate) fn remaining<T>(&self) -> usize {
        let used = self.retained.saturating_add(self.tile);

        self.limit.saturating_sub(used) / size_of::<T>().max(1)
    }

    /// Release the memory charged for the current tile.
    pub(crate) fn end_tile(&mut self) {
        self.tile = 0;
    }

    fn bytes<T>(count: u64) -> Result<usize> {
        match usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(size_of::<T>()))
        {
            Some(bytes) => Ok(bytes),
            None => bail!(LimitError::MemoryLimitExceeded),
        }
    }

    fn check(&self, bytes: usize) -> Result<()> {
        let used = self
            .retained
            .checked_add(self.tile)
            .and_then(|used| used.checked_add(bytes));

        match used {
            Some(used) if used <= self.limit => Ok(()),
            _ => bail!(LimitError::MemoryLimitExceeded),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn tile_memory_is_released() {
        let mut budget = MemoryBudget::new(100);
        budget.charge::<u8>(60).unwrap();
        assert!(budget.charge::<u8>(60).is_err());
        budget.end_tile();
        budget.charge::<u8>(60).unwrap();
    }

    #[test]
    fn retained_memory_is_kept() {
        let mut budget = MemoryBudget::new(100);
        budget.retain::<u32>(15).unwrap();
        budget.end_tile();
        assert!(budget.charge::<u8>(41).is_err());
        assert_eq!(budget.remaining::<u8>(), 40);
        assert_eq!(budget.remaining::<u32>(), 10);
        budget.charge::<u8>(40).unwrap();
    }

    #[test]
    fn overflowing_charges_fail() {
        let mut budget = MemoryBudget::new(usize::MAX);
        assert!(budget.charge::<u64>(u64::MAX).is_err());
        budget.retain::<u8>(usize::MAX as u64).unwrap();
        assert!(budget.charge::<u8>(1).is_err());
    }
}
