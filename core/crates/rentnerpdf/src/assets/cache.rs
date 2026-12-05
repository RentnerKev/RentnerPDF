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
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{Asset, Kind};
use crate::error::Error;

/// Default budget: decoded images of about 64 MiB.
pub(crate) const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct AssetCache {
    max_bytes: usize,
    hashes: RandomState,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    entries: HashMap<Key, Entry>,
    oldest: Option<Key>,
    newest: Option<Key>,
    /// Sum of the entries' costs.
    bytes: usize,
    /// The newest font generation; SVGs of older ones are not stored.
    fonts: u64,
}

/// What an entry is found by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Key {
    kind: Kind,
    /// The font generation for kinds that depend on fonts, else 0.
    fonts: u64,
    /// Hash of the source bytes.
    hash: u64,
}

impl Key {
    fn new(kind: Kind, fonts: u64, hash: u64) -> Self {
        Self {
            kind,
            fonts: if kind.uses_fonts() { fonts } else { 0 },
            hash,
        }
    }
}

struct Entry {
    source: Arc<Vec<u8>>,
    asset: Asset,
    cost: usize,
    older: Option<Key>,
    newer: Option<Key>,
}

// Include map capacity, the shared source allocation and the LRU links even
// for empty files. The decoded asset already accounts for its source bytes.
const ENTRY_OVERHEAD: usize = 2 * (size_of::<Key>() + size_of::<Entry>()) + 64;

impl AssetCache {
    /// A cache that holds assets of about `max_bytes` in total; `0`
    /// disables it.
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            hashes: RandomState::new(),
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
        let stale: Vec<Key> = state
            .entries
            .keys()
            .copied()
            .filter(|key| key.kind.uses_fonts() && key.fonts < current)
            .collect();
        for key in stale {
            state.remove(key);
        }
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
        let Some(key) = self.key(kind, fonts, &bytes) else {
            return read(Arc::new(bytes));
        };
        if let Some(asset) = self.find(key, &bytes) {
            return Ok(asset);
        }
        // Read without the lock, so other renders are not blocked.
        let source = Arc::new(bytes);
        let asset = read(Arc::clone(&source))?;
        Ok(self.insert(key, source, asset))
    }

    pub(super) fn key(&self, kind: Kind, fonts: u64, bytes: &[u8]) -> Option<Key> {
        (self.max_bytes != 0).then(|| Key::new(kind, fonts, self.hashes.hash_one(bytes)))
    }

    pub(super) fn find(&self, key: Key, bytes: &[u8]) -> Option<Asset> {
        self.state().find(key, bytes)
    }

    /// Checks for a batching barrier without changing the order of cache accesses.
    pub(super) fn contains(&self, key: Key, bytes: &[u8]) -> bool {
        self.state()
            .entries
            .get(&key)
            .is_some_and(|entry| entry.source.as_slice() == bytes)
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

    pub(super) fn insert(&self, key: Key, source: Arc<Vec<u8>>, asset: Asset) -> Asset {
        let cost = asset
            .cost()
            .saturating_add(source.capacity() - source.len())
            .saturating_add(ENTRY_OVERHEAD);
        let mut state = self.state();
        // Another render may have read the same bytes meanwhile.
        if let Some(existing) = state.find(key, &source) {
            return existing;
        }
        // Parsed with fonts that a registration has replaced since.
        let stale = key.kind.uses_fonts() && key.fonts < state.fonts;
        // A different source with the same hash is decoded independently.
        if cost > self.max_bytes || stale || state.entries.contains_key(&key) {
            return asset;
        }
        while state.bytes > self.max_bytes - cost {
            let Some(oldest) = state.oldest else { break };
            state.remove(oldest);
        }
        state.entries.insert(
            key,
            Entry {
                source,
                asset: asset.clone(),
                cost,
                older: None,
                newer: None,
            },
        );
        state.bytes += cost;
        state.append(key);
        asset
    }
}

impl State {
    fn find(&mut self, key: Key, bytes: &[u8]) -> Option<Asset> {
        let entry = self.entries.get(&key)?;
        if entry.source.as_slice() != bytes {
            return None;
        }
        let asset = entry.asset.clone();
        if self.newest != Some(key) {
            let (older, newer) = (entry.older, entry.newer);
            self.unlink(older, newer);
            self.append(key);
        }
        Some(asset)
    }

    fn remove(&mut self, key: Key) {
        if let Some(entry) = self.entries.remove(&key) {
            self.unlink(entry.older, entry.newer);
            self.bytes -= entry.cost;
        }
    }

    fn unlink(&mut self, older: Option<Key>, newer: Option<Key>) {
        if let Some(entry) = older.and_then(|key| self.entries.get_mut(&key)) {
            entry.newer = newer;
        } else {
            self.oldest = newer;
        }
        if let Some(entry) = newer.and_then(|key| self.entries.get_mut(&key)) {
            entry.older = older;
        } else {
            self.newest = older;
        }
    }

    fn append(&mut self, key: Key) {
        if let Some(entry) = self.newest.and_then(|last| self.entries.get_mut(&last)) {
            entry.newer = Some(key);
        } else {
            self.oldest = Some(key);
        }
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.older = self.newest;
            entry.newer = None;
        }
        self.newest = Some(key);
    }
}

#[cfg(test)]
mod tests;
