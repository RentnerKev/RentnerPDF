//! Numbers that the drawing API restricts to a range.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

/// A finite `f32` in `0.0..=1.0`, used for opacities and gradient offsets.
#[derive(Copy, Clone, Debug)]
pub struct NormalizedF32(f32);

impl NormalizedF32 {
    /// Zero.
    pub const ZERO: Self = Self(0.0);
    /// One.
    pub const ONE: Self = Self(1.0);

    /// The value if it is in `0.0..=1.0`.
    pub fn new(value: f32) -> Option<Self> {
        (0.0..=1.0).contains(&value).then(|| Self::clean(value))
    }

    /// The value limited to `0.0..=1.0`; not-a-number becomes zero.
    pub fn new_clamped(value: f32) -> Self {
        if value.is_nan() {
            Self::ZERO
        } else {
            Self::clean(value.clamp(0.0, 1.0))
        }
    }

    /// The value.
    pub const fn get(self) -> f32 {
        self.0
    }

    // `-0.0` and `0.0` are equal, so they must hash alike.
    fn clean(value: f32) -> Self {
        Self(if value == 0.0 { 0.0 } else { value })
    }
}

impl PartialEq for NormalizedF32 {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for NormalizedF32 {}

impl PartialOrd for NormalizedF32 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NormalizedF32 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Hash for NormalizedF32 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}
