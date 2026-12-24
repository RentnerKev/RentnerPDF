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
use crate::buffers::Buffers;
use crate::error::Error;

/// Default budget: decoded images of about 64 MiB.
pub(crate) const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

const SHARDS: usize = 32;

type Shard = RwLock<HashMap<Key, Arc<Entry>>>;

#[repr(align(64))]
#[derive(Default)]
struct PaddedShard(Shard);

#[repr(align(64))]
struct PaddedClock(AtomicU64);

pub(crate) struct AssetCache {
    max_bytes: usize,
    seed: (u64, u64),
    shards: Box<[PaddedShard]>,
    shard_mask: usize,
    clock: PaddedClock,
    // Only writers acquire this lock. Hits update their own entry's recency.
    budget: Mutex<Budget>,
}

/// The bytes of an asset to keep, without the spare room of a reused buffer.
pub(super) fn source(bytes: Cow<'_, [u8]>) -> Arc<Vec<u8>> {
    let mut bytes = bytes.into_owned();
    bytes.shrink_to_fit();
    Arc::new(bytes)
}

/// Fast seeded 64-bit hash over asset bytes; `find()` always verifies exact bytes.
fn hash_asset_bytes(seed: (u64, u64), bytes: &[u8]) -> u64 {
    const M1: u64 = 0x9E37_79B9_7F4A_7C15;
    const M2: u64 = 0xBF58_476D_1CE4_E5B9;
    let mut h0 = seed.0 ^ (bytes.len() as u64).wrapping_mul(M1);
    let mut h1 = seed.1;
    let (chunks, mut rem) = bytes.as_chunks::<16>();
    for chunk in chunks {
        let w0 = u64::from_ne_bytes([
            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
        ]);
        let w1 = u64::from_ne_bytes([
            chunk[8], chunk[9], chunk[10], chunk[11], chunk[12], chunk[13], chunk[14], chunk[15],
        ]);
        h0 = (h0 ^ w0).wrapping_mul(M1);
        h1 = (h1 ^ w1).wrapping_mul(M2);
    }
    if rem.len() >= 8 {
        let w = u64::from_ne_bytes([
            rem[0], rem[1], rem[2], rem[3], rem[4], rem[5], rem[6], rem[7],
        ]);
        h0 = (h0 ^ w).wrapping_mul(M1);
        rem = &rem[8..];
    }
    if !rem.is_empty() {
        let mut tail = 0_u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= u64::from(b) << (i * 8);
        }
        h1 = (h1 ^ tail).wrapping_mul(M2);
    }
    let mut h = h0 ^ h1.rotate_left(27);
    h ^= h >> 30;
    h = h.wrapping_mul(M2);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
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
        let shard_count = if max_bytes >= 64 * 1024 { SHARDS } else { 1 };
        let hashes = RandomState::new();
        let seed = (
            hashes.hash_one(0x9E37_79B9_7F4A_7C15_u64),
            hashes.hash_one(0xBF58_476D_1CE4_E5B9_u64),
        );
        Self {
            max_bytes,
            seed,
            shards: (0..shard_count).map(|_| PaddedShard::default()).collect(),
            shard_mask: shard_count - 1,
            clock: PaddedClock(AtomicU64::new(0)),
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
            let mut entries = shard.0.write().unwrap_or_else(PoisonError::into_inner);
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
    /// which is then cached. A copy that is not needed returns to `buffers`.
    ///
    /// # Errors
    ///
    /// The errors of `read`.
    pub(crate) fn load<'a>(
        &self,
        kind: Kind,
        fonts: u64,
        bytes: impl Into<Cow<'a, [u8]>>,
        buffers: &Buffers,
        read: impl FnOnce(Arc<Vec<u8>>) -> Result<Asset, Error>,
    ) -> Result<Asset, Error> {
        let bytes = bytes.into();
        let Some(key) = self.key(kind, fonts, &bytes) else {
            return read(source(bytes));
        };
        if let Some(asset) = self.find(key, &bytes) {
            buffers.give_back(bytes);
            return Ok(asset);
        }
        // Read without the lock, so other renders are not blocked.
        let source = source(bytes);
        let asset = read(Arc::clone(&source))?;
        Ok(self.insert(key, source, asset))
    }

    pub(super) fn key(&self, kind: Kind, fonts: u64, bytes: &[u8]) -> Option<Key> {
        (self.max_bytes != 0)
            .then(|| Key::new(kind, fonts, hash_asset_bytes(self.seed, bytes), bytes.len()))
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
        &self.shards[((key.hash >> 56) as usize) & self.shard_mask].0
    }

    fn entry(&self, key: Key) -> Option<Arc<Entry>> {
        self.shard(key)
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned()
    }

    fn use_entry(&self, entry: &Entry) -> Asset {
        // Skip atomic writes when this entry already carries the latest timestamp:
        // exact LRU order is preserved without cache-line bouncing on hot assets.
        let now = self.clock.0.load(Ordering::Relaxed);
        if entry.last_used.load(Ordering::Relaxed) < now {
            let next = self.clock.0.fetch_add(1, Ordering::Relaxed) + 1;
            entry.last_used.fetch_max(next, Ordering::Relaxed);
        }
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
        let timestamp = self.clock.0.fetch_add(1, Ordering::Relaxed) + 1;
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
        let cutoff = self.clock.0.load(Ordering::Relaxed);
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
