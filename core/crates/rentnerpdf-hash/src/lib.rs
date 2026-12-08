//! Standard-library hash builders for the two types used by the font and collection crates.

#![forbid(unsafe_code)]

pub mod fast {
    use std::hash::{BuildHasherDefault, DefaultHasher};

    pub use std::hash::RandomState;

    /// A deterministic builder for font-table maps.
    pub type FixedState = BuildHasherDefault<DefaultHasher>;
}
