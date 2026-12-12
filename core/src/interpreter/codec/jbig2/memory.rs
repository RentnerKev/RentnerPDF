//! The memory budget of a decode, which keeps malformed data from allocating without bound.
//!
//! Memory charged while decoding a segment is released when the segment ends, unless it is
//! retained because the result (a dictionary, a stored region or the page) outlives it.

use crate::interpreter::codec::jbig2::error::{DecodeError, Result, bail};

pub(crate) struct MemoryBudget {
    limit: usize,
    retained: usize,
    segment: usize,
}

impl MemoryBudget {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            retained: 0,
            segment: 0,
        }
    }

    pub(crate) fn charge(&mut self, bytes: usize) -> Result<()> {
        let used = self
            .retained
            .checked_add(self.segment)
            .and_then(|used| used.checked_add(bytes));

        match used {
            Some(used) if used <= self.limit => {
                self.segment += bytes;
                Ok(())
            }
            _ => bail!(DecodeError::MemoryLimitExceeded),
        }
    }

    /// Charges an array of `len` values of `T`, before it is allocated.
    pub(crate) fn charge_array<T>(&mut self, len: usize) -> Result<()> {
        match len.checked_mul(size_of::<T>()) {
            Some(bytes) => self.charge(bytes),
            None => bail!(DecodeError::MemoryLimitExceeded),
        }
    }

    /// The bytes retained beyond the segments that charged them.
    pub(crate) fn retained(&self) -> usize {
        self.retained
    }

    pub(crate) fn release(&mut self, bytes: usize) {
        self.segment = self.segment.saturating_sub(bytes);
    }

    pub(crate) fn retain(&mut self, bytes: usize) {
        let bytes = bytes.min(self.segment);
        self.segment -= bytes;
        self.retained += bytes;
    }

    pub(crate) fn end_segment(&mut self) {
        self.segment = 0;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn segment_memory_is_released() {
        let mut budget = MemoryBudget::new(100);
        budget.charge(60).unwrap();
        assert!(budget.charge(60).is_err());
        budget.end_segment();
        budget.charge(60).unwrap();
    }

    #[test]
    fn retained_memory_is_kept() {
        let mut budget = MemoryBudget::new(100);
        budget.charge(60).unwrap();
        budget.retain(60);
        budget.end_segment();
        assert!(budget.charge(60).is_err());
        budget.charge(40).unwrap();
    }

    #[test]
    fn arrays_are_charged_by_their_size() {
        let mut budget = MemoryBudget::new(100);
        budget.charge_array::<u32>(25).unwrap();
        assert!(budget.charge_array::<u8>(1).is_err());
        budget.end_segment();
        assert_eq!(
            budget.charge_array::<u64>(usize::MAX),
            Err(DecodeError::MemoryLimitExceeded)
        );
    }

    #[test]
    fn released_memory_can_be_charged_again() {
        let mut budget = MemoryBudget::new(100);
        budget.charge(60).unwrap();
        budget.release(60);
        budget.charge(60).unwrap();
    }
}
