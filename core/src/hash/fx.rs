//! FxHash: the fast, deterministic hasher of the reader's, the subsetter's and
//! the interpreter's hash maps.
//!
//! Adapted from `rustc-hash` 2.1.4 (Apache-2.0 OR MIT, The Rust Project
//! Developers), used under the MIT license (see `THIRD_PARTY_NOTICES.md`). The
//! hash of every value, and so the iteration order of every map, matches
//! `rustc-hash` on 64-bit and 32-bit targets.
//!
//! # Hash flooding
//!
//! The hash has no secret seed, so the iteration order is the same on every run
//! and the output stays deterministic where it follows a map. Anyone can
//! compute it, though, and craft keys that collide. Where a document controls
//! the keys, the exposure depends on the key space:
//!
//! - Integer keys are bounded by their range: object numbers and generations in
//!   the importer, CIDs (at most 65,536) in CID font widths, single-byte codes in
//!   encodings, and the interpreter's caches, keyed by 128-bit SipHash digests.
//! - Name and string keys are not: the interpreter's dictionary key offsets and
//!   Type 3 glyph procedures. A crafted dictionary with many colliding keys
//!   costs time quadratic in its size, bounded only by the letterhead parsing
//!   budget (`maxLetterheadParseBytes`).
//!
//! The choice keeps this hasher, as with `rustc-hash`, because a randomly
//! seeded hasher would change the iteration order between runs, and a keyed
//! but fixed seed would not stop an attacker who reads the source.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
#[cfg(any(feature = "viewer", feature = "live-preview"))]
use std::collections::HashSet;
use std::hash::{BuildHasher, Hasher};

/// A [`HashMap`] with the deterministic [`FxHasher`].
pub type FxHashMap<K, V> = HashMap<K, V, FxBuildHasher>;

/// A [`HashSet`] with the deterministic [`FxHasher`].
#[cfg(any(feature = "viewer", feature = "live-preview"))]
pub type FxHashSet<K> = HashSet<K, FxBuildHasher>;

#[cfg(target_pointer_width = "64")]
const K: usize = 0xf135_7aea_2e62_a9c5;
#[cfg(target_pointer_width = "32")]
const K: usize = 0x93d7_65dd;

/// Fast hasher for keys from the engine and the documents it reads. Not
/// resistant to hash flooding, see the module documentation.
#[derive(Clone, Default)]
pub struct FxHasher {
    hash: usize,
}

impl FxHasher {
    #[inline]
    fn add_to_hash(&mut self, i: usize) {
        self.hash = self.hash.wrapping_add(i).wrapping_mul(K);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.write_u64(hash_bytes(bytes));
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add_to_hash(usize::from(i));
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add_to_hash(usize::from(i));
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add_to_hash(i as usize);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add_to_hash(i as usize);
        #[cfg(target_pointer_width = "32")]
        self.add_to_hash((i >> 32) as usize);
    }

    #[inline]
    fn write_u128(&mut self, i: u128) {
        self.add_to_hash(i as usize);
        #[cfg(target_pointer_width = "32")]
        self.add_to_hash((i >> 32) as usize);
        self.add_to_hash((i >> 64) as usize);
        #[cfg(target_pointer_width = "32")]
        self.add_to_hash((i >> 96) as usize);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add_to_hash(i);
    }

    #[inline]
    fn finish(&self) -> u64 {
        // The rotation moves the well-mixed high bits to where hash tables
        // take their bucket index from.
        #[cfg(target_pointer_width = "64")]
        let hash = self.hash.rotate_left(26);
        #[cfg(target_pointer_width = "32")]
        let hash = self.hash.rotate_left(15) ^ self.hash;
        hash as u64
    }
}

/// Builds [`FxHasher`]s for [`FxHashMap`].
#[derive(Clone, Copy, Default)]
pub struct FxBuildHasher;

impl BuildHasher for FxBuildHasher {
    type Hasher = FxHasher;

    #[inline]
    fn build_hasher(&self) -> FxHasher {
        FxHasher::default()
    }
}

// Nothing-up-my-sleeve constants: the first digits of pi.
const SEED1: u64 = 0x243f_6a88_85a3_08d3;
const SEED2: u64 = 0x1319_8a2e_0370_7344;
// Keeps a zero chunk from zeroing the state.
const PREVENT_TRIVIAL_ZERO_COLLAPSE: u64 = 0xa409_3822_299f_31d0;

/// Whether a 64×64→128-bit multiplication is cheap on the target.
const FAST_WIDE_MUL: bool = cfg!(any(
    all(
        target_pointer_width = "64",
        not(any(target_arch = "sparc64", target_arch = "wasm64")),
    ),
    target_arch = "aarch64",
    target_arch = "x86_64",
    all(target_family = "wasm", target_feature = "wide-arithmetic"),
));

#[inline]
fn multiply_mix(x: u64, y: u64) -> u64 {
    if FAST_WIDE_MUL {
        let full = u128::from(x).wrapping_mul(u128::from(y));
        (full as u64) ^ ((full >> 64) as u64)
    } else {
        // Two 32×32→64-bit products, mixed the same way.
        let (low_x, high_x) = (x & 0xffff_ffff, x >> 32);
        let (low_y, high_y) = (y & 0xffff_ffff, y >> 32);
        let a = low_x.wrapping_mul(high_y);
        let b = high_x.wrapping_mul(low_y);
        a ^ b.rotate_right(32)
    }
}

#[inline]
fn read_u64(bytes: &[u8]) -> u64 {
    let mut word = [0; 8];
    word.copy_from_slice(&bytes[..8]);
    u64::from_le_bytes(word)
}

#[inline]
fn read_u32(bytes: &[u8]) -> u64 {
    let mut word = [0; 4];
    word.copy_from_slice(&bytes[..4]);
    u64::from(u32::from_le_bytes(word))
}

/// Hashes a byte string 16 bytes at a time, reading short ones in overlapping
/// words.
#[inline]
fn hash_bytes(bytes: &[u8]) -> u64 {
    let len = bytes.len();
    let mut s0 = SEED1;
    let mut s1 = SEED2;

    if len <= 16 {
        if len >= 8 {
            s0 ^= read_u64(bytes);
            s1 ^= read_u64(&bytes[len - 8..]);
        } else if len >= 4 {
            s0 ^= read_u32(bytes);
            s1 ^= read_u32(&bytes[len - 4..]);
        } else if len > 0 {
            let low = bytes[0];
            let mid = bytes[len / 2];
            let high = bytes[len - 1];
            s0 ^= u64::from(low);
            s1 ^= (u64::from(high) << 8) | u64::from(mid);
        }
    } else {
        // Leave the last byte for the suffix, so the bulk never covers it all.
        let mut bulk = &bytes[..len - 1];
        while let Some((chunk, rest)) = bulk.split_first_chunk::<16>() {
            let x = read_u64(chunk);
            let y = read_u64(&chunk[8..]);
            let t = multiply_mix(s0 ^ x, PREVENT_TRIVIAL_ZERO_COLLAPSE ^ y);
            s0 = s1;
            s1 = t;
            bulk = rest;
        }
        let suffix = &bytes[len - 16..];
        s0 ^= read_u64(suffix);
        s1 ^= read_u64(&suffix[8..]);
    }

    multiply_mix(s0, s1) ^ (len as u64)
}
