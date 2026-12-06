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

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use super::{Asset, Kind};
use crate::error::Error;

/// Default budget: decoded images of about 64 MiB.
pub(crate) const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

const SHARDS: usize = 16;

type Shard = RwLock<HashMap<Key, Arc<Entry>>>;

pub(crate) struct AssetCache {
    max_bytes: usize,
    hashes: RandomState,
    shards: Box<[Shard]>,
    clock: AtomicU64,
    // Only writers acquire this lock. Hits update their own entry's recency.
    budget: Mutex<Budget>,
}

#[derive(Default)]
struct Budget {
    // Each entry has one heap position. Its timestamp is a lower bound;
    // eviction refreshes positions whose entries have been used since.
    oldest: BinaryHeap<Reverse<(u64, Key)>>,
    /// Sum of the entries' costs.
    bytes: usize,
    /// The newest font generation; SVGs of older ones are not stored.
    fonts: u64,
}

/// What an entry is found by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Key {
    kind: Kind,
    /// The font generation for kinds that depend on fonts, else 0.
    fonts: u64,
    /// Hash of the source bytes.
    hash: u64,
    len: usize,
}

impl Key {
    fn new(kind: Kind, fonts: u64, hash: u64, len: usize) -> Self {
        Self {
            kind,
            fonts: if kind.uses_fonts() { fonts } else { 0 },
            hash,
            len,
        }
    }
}

struct Entry {
    source: Arc<Vec<u8>>,
    asset: Asset,
    cost: usize,
    last_used: AtomicU64,
}

// Include map and heap capacity and the shared source allocation even
// for empty files. The decoded asset already accounts for its source bytes.
const ENTRY_OVERHEAD: usize = 2
    * (size_of::<Key>() + size_of::<Arc<Entry>>() + size_of::<(u64, Key)>())
    + size_of::<Entry>()
    + 64;

impl AssetCache {
    /// A cache that holds assets of about `max_bytes` in total; `0`
    /// disables it.
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            hashes: RandomState::new(),
            shards: (0..if max_bytes >= 64 * 1024 { SHARDS } else { 1 })
                .map(|_| RwLock::default())
                .collect(),
            clock: AtomicU64::new(0),
            budget: Mutex::default(),
        }
    }

    /// Starts font generation `generation`: forgets the parsed SVGs of
    /// older generations, whose text was laid out with other fonts, and
    /// refuses to store them from now on.
    pub(crate) fn fonts_changed(&self, generation: u64) {
        let mut budget = self.budget.lock().unwrap_or_else(PoisonError::into_inner);
        let current = budget.fonts.max(generation);
        budget.fonts = current;
        let stale = |key: Key| key.kind.uses_fonts() && key.fonts < current;
        for shard in &self.shards {
            let mut entries = shard.write().unwrap_or_else(PoisonError::into_inner);
            entries.retain(|key, entry| {
                if stale(*key) {
                    budget.bytes -= entry.cost;
                    false
                } else {
                    true
                }
            });
        }
        budget.oldest.retain(|Reverse((_, key))| !stale(*key));
    }

    /// The cached asset with the same kind and bytes (and, for kinds that
    /// depend on fonts, font generation `fonts`), or the result of `read`,
    /// which is then cached.
    ///
    /// # Errors
    ///
    /// The errors of `read`.
    pub(crate) fn load<'a>(
        &self,
        kind: Kind,
        fonts: u64,
        bytes: impl Into<Cow<'a, [u8]>>,
        read: impl FnOnce(Arc<Vec<u8>>) -> Result<Asset, Error>,
    ) -> Result<Asset, Error> {
        let bytes = bytes.into();
        let Some(key) = self.key(kind, fonts, &bytes) else {
            return read(Arc::new(bytes.into_owned()));
        };
        if let Some(asset) = self.find(key, &bytes) {
            return Ok(asset);
        }
        // Read without the lock, so other renders are not blocked.
        let source = Arc::new(bytes.into_owned());
        let asset = read(Arc::clone(&source))?;
        Ok(self.insert(key, source, asset))
    }

    pub(super) fn key(&self, kind: Kind, fonts: u64, bytes: &[u8]) -> Option<Key> {
        (self.max_bytes != 0)
            .then(|| Key::new(kind, fonts, self.hashes.hash_one(bytes), bytes.len()))
    }

    pub(super) fn find(&self, key: Key, bytes: &[u8]) -> Option<Asset> {
        let entry = self.entry(key)?;
        (entry.source.as_slice() == bytes).then(|| self.use_entry(&entry))
    }

    /// Checks for a batching barrier without changing the order of cache accesses.
    pub(super) fn contains(&self, key: Key, bytes: &[u8]) -> bool {
        self.entry(key)
            .is_some_and(|entry| entry.source.as_slice() == bytes)
    }

    /// The cached bytes of all entries, approximately.
    pub(crate) fn bytes(&self) -> usize {
        self.budget
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .bytes
    }

    fn shard(&self, key: Key) -> &Shard {
        &self.shards[(key.hash >> 32) as usize % self.shards.len()]
    }

    fn entry(&self, key: Key) -> Option<Arc<Entry>> {
        self.shard(key)
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned()
    }

    fn use_entry(&self, entry: &Entry) -> Asset {
        // A hit can race with eviction. Its Arc pins these bytes and only
        // this entry's timestamp is changed, even if the key was reused.
        entry.last_used.fetch_max(
            self.clock.fetch_add(1, Ordering::Relaxed),
            Ordering::Relaxed,
        );
        entry.asset.clone()
    }

    pub(super) fn insert(&self, key: Key, source: Arc<Vec<u8>>, asset: Asset) -> Asset {
        let cost = asset
            .cost()
            .saturating_add(source.capacity() - source.len())
            .saturating_add(ENTRY_OVERHEAD);
        let mut budget = self.budget.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = self.entry(key) {
            // Another render may have decoded the bytes. A different
            // source with the same key is decoded independently.
            drop(budget);
            return if existing.source.as_slice() == source.as_slice() {
                self.use_entry(&existing)
            } else {
                asset
            };
        }
        // Parsed with fonts that a registration has replaced since.
        let stale = key.kind.uses_fonts() && key.fonts < budget.fonts;
        if cost > self.max_bytes || stale {
            return asset;
        }
        while budget.bytes > self.max_bytes - cost {
            if !self.evict(&mut budget) {
                return asset;
            }
        }
        let timestamp = self.clock.fetch_add(1, Ordering::Relaxed);
        #[cfg(feature = "letterhead-redraw")]
        if let Asset::Pdf(pdf) = &asset {
            pdf.enable_replay();
        }
        let entry = Arc::new(Entry {
            source,
            asset: asset.clone(),
            cost,
            last_used: AtomicU64::new(timestamp),
        });
        self.shard(key)
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, entry);
        budget.bytes += cost;
        budget.oldest.push(Reverse((timestamp, key)));
        asset
    }

    fn evict(&self, budget: &mut Budget) -> bool {
        // Treat hits during this eviction as equally recent. Busy readers
        // cannot keep moving the oldest entry away from the heap root.
        let cutoff = self.clock.load(Ordering::Relaxed);
        while let Some(Reverse((timestamp, key))) = budget.oldest.pop() {
            let mut shard = self
                .shard(key)
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(entry) = shard.get(&key) else {
                continue;
            };
            let last_used = entry.last_used.load(Ordering::Relaxed).min(cutoff);
            if last_used > timestamp {
                budget.oldest.push(Reverse((last_used, key)));
            } else if let Some(entry) = shard.remove(&key) {
                budget.bytes -= entry.cost;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
