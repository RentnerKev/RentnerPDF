//! The engine-scoped cache of shaped runs (D-11, 06 – Performance): what
//! the shaper returns for a run of text, so a repeated label, a table value
//! that occurs on many rows or the column headers of every invoice in a
//! batch are shaped once per engine.
//!
//! A run's glyphs depend on the font, the direction, the script, the
//! language, the optional ligatures (off with letter spacing), the numeric
//! forms (`font-variant-numeric`), its text and
//! the shaping context: the shaper uses at most five characters before and
//! after the run ([`CONTEXT_CHARS`]). The key holds exactly these, so a
//! cached run is the run the shaper would return. Output never depends on the
//! cache. The glyphs are kept in font units; size and letter spacing are
//! applied by the caller.
//!
//! The cache is bounded by entries ([`CacheOptions::max_shaped_runs`](crate::CacheOptions::max_shaped_runs))
//! and split into shards behind their own locks, so parallel shaping does
//! not contend on one lock. Each shard keeps two generations: new runs go
//! into the young one; when it is full, it replaces the old one, and a run
//! found in the old generation moves back into the young one. Runs not used
//! during two generations are dropped, an approximation of least recently
//! used. An approximate doorkeeper of recently seen runs (as in TinyLFU)
//! normally admits a run on its second occurrence and keeps mostly distinct
//! values, such as account numbers in a large table, from churning the
//! cache. Only runs up to [`MAX_CACHED_RUN_BYTES`] are cached: labels,
//! cells and short lines repeat, whole paragraphs rarely do.

use std::collections::{HashMap, hash_map::Entry as MapEntry};
use std::hash::{BuildHasher, BuildHasherDefault, Hasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use super::shaper::Language;

use super::analysis::ScriptTag;
use super::fonts::{FontId, Variation};
use super::style::NumericVariants;

/// Default bound: about 4 MiB for typical runs of 20 characters.
pub(crate) const DEFAULT_MAX_RUNS: usize = 16_384;

/// Runs with more UTF-8 bytes are shaped every time.
pub(super) const MAX_CACHED_RUN_BYTES: usize = 256;

/// Characters of joining context on each side of a run
/// (`CONTEXT_LENGTH` in its buffer, as in HarfBuzz).
pub(super) const CONTEXT_CHARS: usize = 5;

/// Shards for caches of at least this many entries; smaller caches use fewer.
const SHARDS: usize = 64;
const SMALL_SHARDS: usize = 16;

const HASH_MULT: u64 = 0x9E37_79B9_7F4A_7C15;

#[inline]
fn hash_mix(state: u64, value: u64) -> u64 {
    let mixed = (state ^ value).wrapping_mul(HASH_MULT);
    mixed ^ (mixed >> 32)
}

#[inline]
fn hash_bytes(mut state: u64, bytes: &[u8]) -> u64 {
    let (chunks, rem) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_ne_bytes(chunk);
        state = (state ^ word).wrapping_mul(HASH_MULT);
    }
    if !rem.is_empty() {
        let mut tail = 0_u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= u64::from(b) << (i * 8);
        }
        state = (state ^ tail).wrapping_mul(HASH_MULT);
    }
    state
}

#[inline]
fn hash_finish(mut state: u64) -> u64 {
    state ^= state >> 30;
    state = state.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    state ^= state >> 27;
    state = state.wrapping_mul(0x94D0_49BB_1331_11EB);
    state ^ (state >> 31)
}

/// One glyph in the shaper's buffer order (visual order for
/// right-to-left runs), in font units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RawGlyph {
    pub(super) id: u32,
    /// Byte offset of the glyph's cluster in the run's text.
    pub(super) cluster: u32,
    pub(super) advance: i32,
    pub(super) x_offset: i32,
    pub(super) y_offset: i32,
}

/// The shaping inputs borrowed from the paragraph.
#[derive(Clone, Copy)]
pub(super) struct RunKey<'a> {
    pub(super) font: FontId,
    /// The variable font instance; empty for a static font.
    pub(super) variation: &'a Variation,
    pub(super) rtl: bool,
    pub(super) vertical: bool,
    pub(super) script: ScriptTag,
    pub(super) language: Option<&'a Language>,
    pub(super) ligatures: bool,
    pub(super) numeric: NumericVariants,
    pub(super) text: &'a str,
    /// At most [`CONTEXT_CHARS`] characters before the run.
    pub(super) pre: &'a str,
    /// At most [`CONTEXT_CHARS`] characters after the run.
    pub(super) post: &'a str,
}

impl RunKey<'_> {
    fn cacheable(&self) -> bool {
        self.text.len() <= MAX_CACHED_RUN_BYTES
    }

    fn hash(&self, seed: (u64, u64)) -> u64 {
        let flags = u64::from(self.rtl)
            | (u64::from(self.ligatures) << 1)
            | (u64::from(self.vertical) << 2)
            | (u64::from(self.numeric.bits()) << 3);
        let font_and_script =
            ((self.font.index() as u64) << 32) | u64::from(u32::from_ne_bytes(self.script));
        let mut h = hash_mix(seed.0, font_and_script);
        let lengths = (self.pre.len() as u64)
            | ((self.text.len() as u64) << 16)
            | ((self.post.len() as u64) << 32)
            | (flags << 48);
        h = hash_mix(h ^ seed.1, lengths);
        if !self.variation.values().is_empty() {
            for value in self.variation.values() {
                let axis = (u64::from(u32::from_ne_bytes(value.tag)) << 32)
                    | u64::from(value.value.to_bits());
                h = hash_mix(h, axis);
            }
        }
        if let Some(language) = self.language {
            let lang = language.as_str().as_bytes();
            h = hash_mix(h, lang.len() as u64);
            h = hash_bytes(h, lang);
        }
        if !self.pre.is_empty() {
            h = hash_bytes(h, self.pre.as_bytes());
        }
        h = hash_bytes(h, self.text.as_bytes());
        if !self.post.is_empty() {
            h = hash_bytes(h, self.post.as_bytes());
        }
        hash_finish(h)
    }

    fn matches(&self, stored: &StoredKey) -> bool {
        if self.font != stored.font
            || self.rtl != stored.rtl
            || self.vertical != stored.vertical
            || self.ligatures != stored.ligatures
            || self.numeric != stored.numeric
            || self.script != stored.script
            || self.pre.len() != stored.pre_len
            || self.post.len() != stored.post_len
            || *self.variation != stored.variation
            || self.language != stored.language.as_ref()
        {
            return false;
        }
        let stored_bytes = stored.text.as_bytes();
        if self.pre.is_empty() && self.post.is_empty() {
            return stored_bytes == self.text.as_bytes();
        }
        let pre_len = self.pre.len();
        let text_end = pre_len + self.text.len();
        stored_bytes.len() == text_end + self.post.len()
            && &stored_bytes[..pre_len] == self.pre.as_bytes()
            && &stored_bytes[pre_len..text_end] == self.text.as_bytes()
            && &stored_bytes[text_end..] == self.post.as_bytes()
    }

    fn to_stored(self) -> StoredKey {
        let mut text = String::with_capacity(self.pre.len() + self.text.len() + self.post.len());
        text.push_str(self.pre);
        text.push_str(self.text);
        text.push_str(self.post);
        StoredKey {
            font: self.font,
            variation: self.variation.clone(),
            rtl: self.rtl,
            vertical: self.vertical,
            ligatures: self.ligatures,
            numeric: self.numeric,
            script: self.script,
            language: self.language.cloned(),
            pre_len: self.pre.len(),
            post_len: self.post.len(),
            text: text.into_boxed_str(),
        }
    }
}

/// An owned [`RunKey`]; the context and the run share one allocation.
struct StoredKey {
    font: FontId,
    variation: Variation,
    rtl: bool,
    vertical: bool,
    ligatures: bool,
    numeric: NumericVariants,
    script: ScriptTag,
    language: Option<Language>,
    pre_len: usize,
    post_len: usize,
    /// Context before, run, context after.
    text: Box<str>,
}

struct Entry {
    key: StoredKey,
    glyphs: Arc<[RawGlyph]>,
}

/// The map key is already a hash.
#[derive(Default)]
struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

enum Bucket {
    One(Entry),
    Many(Vec<Entry>),
}

type Buckets = HashMap<u64, Bucket, BuildHasherDefault<IdentityHasher>>;

#[derive(Default)]
struct Generation {
    buckets: Buckets,
    len: usize,
}

impl Generation {
    fn find(&self, hash: u64, key: &RunKey<'_>) -> Option<&Entry> {
        match self.buckets.get(&hash)? {
            Bucket::One(entry) => key.matches(&entry.key).then_some(entry),
            Bucket::Many(entries) => entries.iter().find(|entry| key.matches(&entry.key)),
        }
    }

    fn take(&mut self, hash: u64, key: &RunKey<'_>) -> Option<Entry> {
        let MapEntry::Occupied(mut bucket) = self.buckets.entry(hash) else {
            return None;
        };
        let entry = match bucket.get_mut() {
            Bucket::One(entry) if key.matches(&entry.key) => match bucket.remove() {
                Bucket::One(entry) => entry,
                Bucket::Many(_) => return None,
            },
            Bucket::One(_) => return None,
            Bucket::Many(entries) => {
                let index = entries.iter().position(|entry| key.matches(&entry.key))?;
                let entry = entries.swap_remove(index);
                if entries.len() == 1
                    && let Some(first) = entries.pop()
                {
                    bucket.insert(Bucket::One(first));
                }
                entry
            }
        };
        self.len -= 1;
        Some(entry)
    }

    fn push(&mut self, hash: u64, entry: Entry) {
        match self.buckets.entry(hash) {
            MapEntry::Vacant(slot) => {
                slot.insert(Bucket::One(entry));
            }
            MapEntry::Occupied(mut slot) => {
                let bucket = slot.get_mut();
                if let Bucket::Many(entries) = bucket {
                    entries.push(entry);
                } else if let Bucket::One(first) =
                    std::mem::replace(bucket, Bucket::Many(Vec::new()))
                {
                    *bucket = Bucket::Many(vec![first, entry]);
                }
            }
        }
        self.len += 1;
    }
}

/// A bounded admission filter. A false positive only admits a run early;
/// actual hits are always confirmed against the full key in the bucket.
#[derive(Default)]
struct Doorkeeper {
    bits: Vec<u64>,
    marked: usize,
}

impl Doorkeeper {
    fn seen(&mut self, hash: u64, limit: usize) -> bool {
        let capacity = limit.saturating_mul(2).min(65_536);
        if self.bits.is_empty() {
            let words = (capacity * 8).div_ceil(64).next_power_of_two();
            self.bits.resize(words, 0);
        }
        let mask = self.bits.len() * 64 - 1;
        let first = (hash as usize) & mask;
        let second = ((hash >> 24) as usize) & mask;
        let positions = [first, second];
        if positions
            .iter()
            .all(|&bit| self.bits[bit / 64] & (1_u64 << (bit % 64)) != 0)
        {
            return true;
        }
        if self.marked >= capacity {
            self.bits.fill(0);
            self.marked = 0;
        }
        for bit in positions {
            self.bits[bit / 64] |= 1_u64 << (bit % 64);
        }
        self.marked += 1;
        false
    }
}

#[derive(Default)]
struct Shard {
    young: Generation,
    old: Generation,
    doorkeeper: Doorkeeper,
}

#[repr(align(64))]
#[derive(Default)]
struct PaddedShard {
    lock: RwLock<Shard>,
    hits: AtomicU64,
    misses: AtomicU64,
}

/// The result of [`RunCache::lookup`].
pub(super) enum Lookup {
    Hit(Arc<[RawGlyph]>),
    /// Not cached; the hash for [`RunCache::insert`], `None` when the run
    /// is not cacheable.
    Miss(Option<u64>),
}

/// Numbers for `Engine::stats`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RunCacheStats {
    pub(crate) entries: usize,
    pub(crate) hits: u64,
    pub(crate) misses: u64,
}

/// Clones share the runs.
#[derive(Clone)]
pub(crate) struct RunCache {
    shards: Arc<[PaddedShard]>,
    shard_mask: usize,
    /// Entries of a shard's young generation; the old one has as many.
    young_limit: usize,
    /// Whether a full young generation becomes the old one (or is dropped,
    /// for caches of one entry per shard).
    keeps_old: bool,
    seed: (u64, u64),
}

impl RunCache {
    /// A cache of at most `max_runs` runs; `0` disables it.
    pub(crate) fn new(max_runs: usize) -> Self {
        let shards = if max_runs >= SHARDS * 2 {
            SHARDS
        } else if max_runs >= SMALL_SHARDS * 2 {
            SMALL_SHARDS
        } else {
            1
        };
        let per_shard = max_runs / shards;
        let (young_limit, keeps_old) = if per_shard >= 2 {
            (per_shard / 2, true)
        } else {
            (per_shard, false)
        };
        let state = RandomState::new();
        let seed = (
            state.hash_one(0x9E37_79B9_7F4A_7C15_u64),
            state.hash_one(0xBF58_476D_1CE4_E5B9_u64),
        );
        Self {
            shards: (0..shards).map(|_| PaddedShard::default()).collect(),
            shard_mask: shards - 1,
            young_limit,
            keeps_old,
            seed,
        }
    }

    fn enabled(&self) -> bool {
        self.young_limit > 0
    }

    #[inline]
    fn padded_shard(&self, hash: u64) -> &PaddedShard {
        // The top bits pick the shard (power-of-two count); the map uses the full hash.
        let index = ((hash >> 56) as usize) & self.shard_mask;
        &self.shards[index]
    }

    /// The cached glyphs of the run, or the hash to insert it with.
    pub(super) fn lookup(&self, key: &RunKey<'_>) -> Lookup {
        if !self.enabled() || !key.cacheable() {
            return Lookup::Miss(None);
        }
        let hash = key.hash(self.seed);
        let padded = self.padded_shard(hash);
        // Fast path: shared read lock covers both young hits and complete misses.
        {
            let shard = padded.lock.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(entry) = shard.young.find(hash, key) {
                let glyphs = Arc::clone(&entry.glyphs);
                drop(shard);
                padded.hits.fetch_add(1, Ordering::Relaxed);
                return Lookup::Hit(glyphs);
            }
            if shard.old.find(hash, key).is_none() {
                drop(shard);
                padded.misses.fetch_add(1, Ordering::Relaxed);
                return Lookup::Miss(Some(hash));
            }
        }
        // Slow path: promote a run from the old generation to the young one.
        let mut shard = padded.lock.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = shard.young.find(hash, key) {
            let glyphs = Arc::clone(&entry.glyphs);
            drop(shard);
            padded.hits.fetch_add(1, Ordering::Relaxed);
            return Lookup::Hit(glyphs);
        }
        let Some(entry) = shard.old.take(hash, key) else {
            drop(shard);
            padded.misses.fetch_add(1, Ordering::Relaxed);
            return Lookup::Miss(Some(hash));
        };
        let glyphs = Arc::clone(&entry.glyphs);
        self.push(&mut shard, hash, entry);
        drop(shard);
        padded.hits.fetch_add(1, Ordering::Relaxed);
        Lookup::Hit(glyphs)
    }

    /// Offers the glyphs the shaper returned for a run that
    /// [`RunCache::lookup`] missed with `hash`. The doorkeeper normally
    /// marks a run on the first offer and admits it on the next.
    pub(super) fn insert(&self, hash: u64, key: &RunKey<'_>, glyphs: &[RawGlyph]) {
        let mut shard = self
            .padded_shard(hash)
            .lock
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if !shard.doorkeeper.seen(hash, self.young_limit) {
            return;
        }
        // Another thread may have shaped the same run meanwhile.
        if shard.young.find(hash, key).is_some() || shard.old.find(hash, key).is_some() {
            return;
        }
        let entry = Entry {
            key: key.to_stored(),
            glyphs: Arc::from(glyphs),
        };
        self.push(&mut shard, hash, entry);
    }

    fn push(&self, shard: &mut Shard, hash: u64, entry: Entry) {
        if shard.young.len >= self.young_limit {
            let young = std::mem::take(&mut shard.young);
            if self.keeps_old {
                shard.old = young;
            }
        }
        shard.young.push(hash, entry);
    }

    pub(crate) fn stats(&self) -> RunCacheStats {
        let mut stats = RunCacheStats::default();
        for padded in self.shards.iter() {
            let shard = padded.lock.read().unwrap_or_else(PoisonError::into_inner);
            stats.entries += shard.young.len + shard.old.len;
            stats.hits += padded.hits.load(Ordering::Relaxed);
            stats.misses += padded.misses.load(Ordering::Relaxed);
        }
        stats
    }
}

/// The last [`CONTEXT_CHARS`] characters of `text`.
pub(super) fn context_before(text: &str) -> &str {
    let start = text
        .char_indices()
        .rev()
        .nth(CONTEXT_CHARS - 1)
        .map_or(0, |(index, _)| index);
    text.get(start..).unwrap_or(text)
}

/// The first [`CONTEXT_CHARS`] characters of `text`.
pub(super) fn context_after(text: &str) -> &str {
    let end = text
        .char_indices()
        .nth(CONTEXT_CHARS)
        .map_or(text.len(), |(index, _)| index);
    text.get(..end).unwrap_or(text)
}

#[cfg(test)]
mod tests;
