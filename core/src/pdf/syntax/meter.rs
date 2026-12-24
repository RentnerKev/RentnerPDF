//! The work reading or copying a PDF may cost, in bytes read, decoded or allocated.

/// The budget is used up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Exceeded;

/// Work counted against a cap; stops at the first charge beyond it.
#[derive(Debug)]
pub(crate) struct Meter {
    used: u64,
    cap: u64,
}

impl Meter {
    pub(crate) fn new(cap: u64) -> Self {
        Self { used: 0, cap }
    }

    /// Counts `amount`.
    ///
    /// # Errors
    ///
    /// [`Exceeded`] once the total is beyond the cap.
    #[inline(always)]
    pub(crate) fn charge(&mut self, amount: u64) -> Result<(), Exceeded> {
        self.used = self
            .used
            .checked_add(amount)
            .filter(|used| *used <= self.cap)
            .ok_or(Exceeded)?;
        Ok(())
    }

    /// [`Meter::charge`] for a count of bytes times a weight.
    #[inline(always)]
    pub(crate) fn charge_bytes(&mut self, bytes: usize, weight: u64) -> Result<(), Exceeded> {
        let bytes = u64::try_from(bytes).map_err(|_| Exceeded)?;
        self.charge(bytes.checked_mul(weight).ok_or(Exceeded)?)
    }

    /// What may still be charged.
    #[inline(always)]
    pub(crate) fn left(&self) -> u64 {
        self.cap.saturating_sub(self.used)
    }

    pub(super) fn used(&self) -> u64 {
        self.used
    }
}
