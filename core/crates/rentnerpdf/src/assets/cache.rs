//! The engine-scoped asset cache (D-11): decoded images by content, so
//! repeated renders and repeated assets (the same logo in every invoice, or
//! the same bytes in two buffers) reuse them instead of decoding again.
//!
//! Entries are found by a hash of the asset bytes and confirmed by comparing
//! the bytes, so a hash collision can never return another asset. The cache
//! is bounded by an approximate memory budget and evicts the least recently
//! used entries first. Failed reads are not cached.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use super::{Asset, Kind, SvgFonts};
use crate::error::Error;
use crate::text::FontRegistry;

/// Default budget: decoded images of about 64 MiB.
pub(crate) const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct AssetCache {
    max_bytes: usize,
    state: Mutex<State>,
    /// The engine's fonts for SVG text, built for the first SVG.
    svg_fonts: OnceLock<SvgFonts>,
}

#[derive(Default)]
struct State {
    /// Entries by kind and content hash; a bucket holds hash collisions.
    entries: HashMap<(Kind, u64), Vec<Entry>>,
    /// Sum of the entries' costs.
    bytes: usize,
    /// Increases with every use, for least-recently-used eviction.
    clock: u64,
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
            svg_fonts: OnceLock::new(),
        }
    }

    /// The engine's fonts as SVG text sees them.
    pub(crate) fn svg_fonts(&self, fonts: &FontRegistry) -> &SvgFonts {
        self.svg_fonts.get_or_init(|| SvgFonts::new(fonts))
    }

    /// Forgets everything that depends on the registered fonts: the SVG
    /// font database and parsed SVGs, whose text was laid out with it.
    pub(crate) fn fonts_changed(&mut self) {
        self.svg_fonts = OnceLock::new();
        let state = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        let mut freed = 0;
        state.entries.retain(|(kind, _), bucket| {
            if *kind == Kind::Svg {
                freed += bucket.iter().map(|entry| entry.cost).sum::<usize>();
                false
            } else {
                true
            }
        });
        state.bytes = state.bytes.saturating_sub(freed);
    }

    /// The cached asset with the same kind and bytes, or the result of
    /// `read`, which is then cached.
    ///
    /// # Errors
    ///
    /// The errors of `read`.
    pub(crate) fn load(
        &self,
        kind: Kind,
        bytes: Vec<u8>,
        read: impl FnOnce(Arc<Vec<u8>>) -> Result<Asset, Error>,
    ) -> Result<Asset, Error> {
        if self.max_bytes == 0 {
            return read(Arc::new(bytes));
        }
        let hash = content_hash(&bytes);
        if let Some(asset) = self.state().find(kind, hash, &bytes) {
            return Ok(asset);
        }
        // Read without the lock, so other renders are not blocked.
        let source = Arc::new(bytes);
        let asset = read(Arc::clone(&source))?;
        Ok(self.insert(kind, hash, source, asset))
    }

    /// The cached bytes of all entries, approximately.
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.state().bytes
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // The state stays consistent even if a holder panicked: every
        // update completes before the lock is released.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn insert(&self, kind: Kind, hash: u64, source: Arc<Vec<u8>>, asset: Asset) -> Asset {
        let cost = asset.cost();
        let mut state = self.state();
        // Another render may have read the same bytes meanwhile.
        if let Some(existing) = state.find(kind, hash, &source) {
            return existing;
        }
        if cost > self.max_bytes {
            return asset;
        }
        state.clock += 1;
        let used = state.clock;
        state.bytes = state.bytes.saturating_add(cost);
        state.entries.entry((kind, hash)).or_default().push(Entry {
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
    fn find(&mut self, kind: Kind, hash: u64, bytes: &[u8]) -> Option<Asset> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self
            .entries
            .get_mut(&(kind, hash))?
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
