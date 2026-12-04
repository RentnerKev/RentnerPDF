//! The engine-scoped cache of shaped runs (D-11, 06 – Performance): what
//! harfrust returns for a run of text, so a repeated label, a table value
//! that occurs on many rows or the column headers of every invoice in a
//! batch are shaped once per engine.
//!
//! A run's glyphs depend on the font, the direction, the script, the
//! language, the optional ligatures (off with letter spacing), the numeric
//! forms (`font-variant-numeric`), its text and
//! the shaping context: harfrust keeps at most five characters before and
//! after the run ([`CONTEXT_CHARS`]). The key holds exactly these, so a
//! cached run is the run harfrust would return: output never depends on the
//! cache. The glyphs are kept in font units; size and letter spacing are
//! applied by the caller.
//!
//! The cache is bounded by entries ([`CacheOptions::max_shaped_runs`](crate::CacheOptions::max_shaped_runs))
//! and split into shards behind their own locks, so parallel shaping does
//! not contend on one lock. Each shard keeps two generations: new runs go
//! into the young one; when it is full, it replaces the old one, and a run
//! found in the old generation moves back into the young one. Runs not used
//! during two generations are dropped, an approximation of least recently
//! used. A run is cached from its second occurrence: a doorkeeper of
//! recently seen runs (as in TinyLFU) keeps documents of mostly distinct
//! values, such as account numbers in a large table, from churning the
//! cache. Only runs up to [`MAX_CACHED_RUN_BYTES`] are cached: labels,
//! cells and short lines repeat, whole paragraphs rarely do.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, Hasher, RandomState};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use harfrust::Language;

use super::analysis::ScriptTag;
use super::fonts::{FontId, Variation};
use super::style::NumericVariants;

/// Default bound: about 4 MiB for typical runs of 20 characters.
pub(crate) const DEFAULT_MAX_RUNS: usize = 16_384;

/// Runs with more UTF-8 bytes are shaped every time.
pub(super) const MAX_CACHED_RUN_BYTES: usize = 256;

/// Characters of context harfrust keeps on each side of a run
/// (`CONTEXT_LENGTH` in its buffer, as in HarfBuzz).
pub(super) const CONTEXT_CHARS: usize = 5;

/// Shards for caches of at least this many entries; smaller caches use one.
const SHARDS: usize = 16;

/// One glyph as harfrust returns it, in its buffer order (visual order for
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

/// Everything harfrust's output depends on, borrowed from the paragraph.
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

    fn hash(&self, state: &RandomState) -> u64 {
        let mut hasher = state.build_hasher();
        hasher.write_usize(self.font.index());
        for value in self.variation.values() {
            hasher.write(&value.tag);
            hasher.write_u32(value.value.to_bits());
        }
        hasher.write_u8(
            u8::from(self.rtl) | (u8::from(self.ligatures) << 1) | (u8::from(self.vertical) << 2),
        );
        hasher.write_u8(self.numeric.bits());
        hasher.write(&self.script);
        hasher.write(self.language.map_or("", Language::as_str).as_bytes());
        hasher.write_u8(0xFF);
        for part in [self.pre, self.text, self.post] {
            hasher.write(part.as_bytes());
            hasher.write_u8(0xFF);
        }
        hasher.finish()
    }

    fn matches(&self, stored: &StoredKey) -> bool {
        self.font == stored.font
            && *self.variation == stored.variation
            && self.rtl == stored.rtl
            && self.vertical == stored.vertical
            && self.ligatures == stored.ligatures
            && self.numeric == stored.numeric
            && self.script == stored.script
            && self.language == stored.language.as_ref()
            && self.pre.len() == stored.pre_len
            && self.post.len() == stored.post_len
            && stored.text.len() == self.pre.len() + self.text.len() + self.post.len()
            && stored.text.get(..self.pre.len()) == Some(self.pre)
            && stored
                .text
                .get(self.pre.len()..self.pre.len() + self.text.len())
                == Some(self.text)
            && stored.text.get(self.pre.len() + self.text.len()..) == Some(self.post)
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

type Buckets = HashMap<u64, Vec<Entry>, BuildHasherDefault<IdentityHasher>>;

type Seen = HashSet<u64, BuildHasherDefault<IdentityHasher>>;

#[derive(Default)]
struct Generation {
    buckets: Buckets,
    len: usize,
}

impl Generation {
    fn find(&self, hash: u64, key: &RunKey<'_>) -> Option<&Entry> {
        self.buckets
            .get(&hash)?
            .iter()
            .find(|entry| key.matches(&entry.key))
    }

    fn take(&mut self, hash: u64, key: &RunKey<'_>) -> Option<Entry> {
        let bucket = self.buckets.get_mut(&hash)?;
        let index = bucket.iter().position(|entry| key.matches(&entry.key))?;
        let entry = bucket.swap_remove(index);
        if bucket.is_empty() {
            self.buckets.remove(&hash);
        }
        self.len -= 1;
        Some(entry)
    }

    fn push(&mut self, hash: u64, entry: Entry) {
        self.buckets.entry(hash).or_default().push(entry);
        self.len += 1;
    }
}

#[derive(Default)]
struct Shard {
    young: Generation,
    old: Generation,
    /// Hashes of runs shaped once and not cached yet (the doorkeeper).
    seen: Seen,
    hits: u64,
    misses: u64,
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

pub(crate) struct RunCache {
    shards: Box<[Mutex<Shard>]>,
    /// Entries of a shard's young generation; the old one has as many.
    young_limit: usize,
    /// Whether a full young generation becomes the old one (or is dropped,
    /// for caches of one entry per shard).
    keeps_old: bool,
    state: RandomState,
}

impl RunCache {
    /// A cache of at most `max_runs` runs; `0` disables it.
    pub(crate) fn new(max_runs: usize) -> Self {
        let shards = if max_runs >= SHARDS * 2 { SHARDS } else { 1 };
        let per_shard = max_runs / shards;
        let (young_limit, keeps_old) = if per_shard >= 2 {
            (per_shard / 2, true)
        } else {
            (per_shard, false)
        };
        Self {
            shards: (0..shards).map(|_| Mutex::default()).collect(),
            young_limit,
            keeps_old,
            state: RandomState::new(),
        }
    }

    fn enabled(&self) -> bool {
        self.young_limit > 0
    }

    fn shard(&self, hash: u64) -> MutexGuard<'_, Shard> {
        // The high bits pick the shard (there is at least one); the map
        // uses all of them. A shard stays consistent if a holder panicked:
        // every update completes before the lock is released.
        let index = (hash >> 32) as usize % self.shards.len();
        self.shards[index]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The cached glyphs of the run, or the hash to insert it with.
    pub(super) fn lookup(&self, key: &RunKey<'_>) -> Lookup {
        if !self.enabled() || !key.cacheable() {
            return Lookup::Miss(None);
        }
        let hash = key.hash(&self.state);
        let mut shard = self.shard(hash);
        if let Some(entry) = shard.young.find(hash, key) {
            let glyphs = Arc::clone(&entry.glyphs);
            shard.hits += 1;
            return Lookup::Hit(glyphs);
        }
        let Some(entry) = shard.old.take(hash, key) else {
            shard.misses += 1;
            return Lookup::Miss(Some(hash));
        };
        shard.hits += 1;
        let glyphs = Arc::clone(&entry.glyphs);
        self.push(&mut shard, hash, entry);
        Lookup::Hit(glyphs)
    }

    /// Offers the glyphs harfrust returned for a run that
    /// [`RunCache::lookup`] missed with `hash`: the first offer only marks
    /// the run as seen, the second caches it.
    pub(super) fn insert(&self, hash: u64, key: &RunKey<'_>, glyphs: &[RawGlyph]) {
        let mut shard = self.shard(hash);
        if !shard.seen.remove(&hash) {
            // The doorkeeper holds as many hashes as a shard holds runs.
            if shard.seen.len() >= self.young_limit * 2 {
                shard.seen.clear();
            }
            shard.seen.insert(hash);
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
        for shard in &self.shards {
            let shard = shard.lock().unwrap_or_else(PoisonError::into_inner);
            stats.entries += shard.young.len + shard.old.len;
            stats.hits += shard.hits;
            stats.misses += shard.misses;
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
