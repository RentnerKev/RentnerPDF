#[cfg(not(feature = "std"))]
pub(crate) use alloc::collections::BTreeMap as FxHashMap;
#[cfg(feature = "std")]
pub(crate) use rustc_hash::FxHashMap;

pub(crate) use std::sync::Arc;
