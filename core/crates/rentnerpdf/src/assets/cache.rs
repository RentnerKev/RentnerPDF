//! The engine-scoped asset cache (D-11): decoded images by content, so
//! repeated renders and repeated assets (the same logo in every invoice, or
//! the same bytes in two buffers) reuse them instead of decoding again.
//!
//! Entries are found by a hash of the asset bytes and confirmed by comparing
//! the bytes, so a hash collision can never return another asset. The cache
//! is bounded by an approximate memory budget and evicts the least recently
//! used entries first. Failed reads are not cached.
//!
//! Converted SVGs depend on the engine's fonts (their text is shaped while
//! they are converted), so they are also keyed by the generation of the
//! font set they were converted with. Registering a font starts a new
//! generation: older SVGs
//! are dropped, and a render that still runs with the old fonts never
//! stores its SVGs for later renders.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{Asset, Kind};
use crate::error::Error;

/// Default budget: decoded images of about 64 MiB.
pub(crate) const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct AssetCache {
    max_bytes: usize,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Entries by key; a bucket holds hash collisions.
    entries: HashMap<Key, Vec<Entry>>,
    /// Sum of the entries' costs.
    bytes: usize,
    /// Increases with every use, for least-recently-used eviction.
    clock: u64,
    /// The newest font generation; SVGs of older ones are not stored.
    fonts: u64,
}

/// What an entry is found by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    kind: Kind,
    /// The font generation for kinds that depend on fonts, else 0.
    fonts: u64,
    /// Hash of the source bytes.
    hash: u64,
}

impl Key {
    fn new(kind: Kind, fonts: u64, bytes: &[u8]) -> Self {
        Self {
            kind,
            fonts: if kind.uses_fonts() { fonts } else { 0 },
            hash: content_hash(bytes),
        }
    }
}

struct Entry {
    source: Arc<Vec<u8>>,
    asset: Asset,
    cost: usize,
    used: u64,
}

impl AssetCache {
    /// A cache that holds assets of about `max_bytes` in total; `0`
    /// disables it.
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            state: Mutex::new(State::default()),
        }
    }

    /// Starts font generation `generation`: forgets the parsed SVGs of
    /// older generations, whose text was laid out with other fonts, and
    /// refuses to store them from now on.
    pub(crate) fn fonts_changed(&self, generation: u64) {
        let mut state = self.state();
        state.fonts = state.fonts.max(generation);
        let current = state.fonts;
        let mut freed = 0;
        state.entries.retain(|key, bucket| {
            if key.kind.uses_fonts() && key.fonts < current {
                freed += bucket.iter().map(|entry| entry.cost).sum::<usize>();
                false
            } else {
                true
            }
        });
        state.bytes = state.bytes.saturating_sub(freed);
    }

    /// The cached asset with the same kind and bytes (and, for kinds that
    /// depend on fonts, font generation `fonts`), or the result of `read`,
    /// which is then cached.
    ///
    /// # Errors
    ///
    /// The errors of `read`.
    pub(crate) fn load(
        &self,
        kind: Kind,
        fonts: u64,
        bytes: Vec<u8>,
        read: impl FnOnce(Arc<Vec<u8>>) -> Result<Asset, Error>,
    ) -> Result<Asset, Error> {
        if self.max_bytes == 0 {
            return read(Arc::new(bytes));
        }
        let key = Key::new(kind, fonts, &bytes);
        if let Some(asset) = self.state().find(key, &bytes) {
            return Ok(asset);
        }
        // Read without the lock, so other renders are not blocked.
        let source = Arc::new(bytes);
        let asset = read(Arc::clone(&source))?;
        Ok(self.insert(key, source, asset))
    }

    /// The cached bytes of all entries, approximately.
    pub(crate) fn bytes(&self) -> usize {
        self.state().bytes
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // The state stays consistent even if a holder panicked: every
        // update completes before the lock is released.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn insert(&self, key: Key, source: Arc<Vec<u8>>, asset: Asset) -> Asset {
        let cost = asset.cost();
        let mut state = self.state();
        // Another render may have read the same bytes meanwhile.
        if let Some(existing) = state.find(key, &source) {
            return existing;
        }
        // Parsed with fonts that a registration has replaced since.
        let stale = key.kind.uses_fonts() && key.fonts < state.fonts;
        if cost > self.max_bytes || stale {
            return asset;
        }
        state.clock += 1;
        let used = state.clock;
        state.bytes = state.bytes.saturating_add(cost);
        state.entries.entry(key).or_default().push(Entry {
            source,
            asset: asset.clone(),
            cost,
            used,
        });
        while state.bytes > self.max_bytes && state.evict_oldest() {}
        asset
    }
}

impl State {
    fn find(&mut self, key: Key, bytes: &[u8]) -> Option<Asset> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self
            .entries
            .get_mut(&key)?
            .iter_mut()
            .find(|entry| entry.source.as_slice() == bytes)?;
        entry.used = clock;
        Some(entry.asset.clone())
    }

    /// Removes the least recently used entry; `false` when there is none.
    fn evict_oldest(&mut self) -> bool {
        let Some((key, index)) = self
            .entries
            .iter()
            .flat_map(|(key, bucket)| {
                bucket
                    .iter()
                    .enumerate()
                    .map(move |(index, entry)| (entry.used, *key, index))
            })
            .min_by_key(|(used, _, _)| *used)
            .map(|(_, key, index)| (key, index))
        else {
            return false;
        };
        if let Some(bucket) = self.entries.get_mut(&key) {
            let entry = bucket.swap_remove(index);
            self.bytes = self.bytes.saturating_sub(entry.cost);
            if bucket.is_empty() {
                self.entries.remove(&key);
            }
        }
        true
    }
}

fn content_hash(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests;
