//! Content hashes that identify objects the output writes once.

use std::any::Any;
use std::fmt::{self, Debug};
use std::hash::{Hash, Hasher};
use std::ops::Deref;

mod fx;
mod siphash;

pub use fx::FxHashMap;
#[cfg(any(feature = "viewer", feature = "live-preview"))]
pub use fx::FxHashSet;
pub(crate) use fx::FxHasher;
pub use siphash::SipHasher13;

/// A 128-bit SipHash of a value and its type.
pub(crate) trait SipHashable {
    fn sip_hash(&self) -> u128;
}

impl<T> SipHashable for T
where
    T: Hash + ?Sized + 'static,
{
    fn sip_hash(&self) -> u128 {
        let mut state = SipHasher13::new();
        self.type_id().hash(&mut state);
        self.hash(&mut state);
        state.finish128()
    }
}

/// A value together with its hash, which stands in for the value in comparisons.
pub(crate) struct Prehashed<T: ?Sized> {
    hash: u128,
    value: T,
}

impl<T: Hash + 'static> Prehashed<T> {
    pub(crate) fn new(value: T) -> Self {
        let hash = value.sip_hash();
        Self { hash, value }
    }
}

impl<T: Hash + ?Sized + 'static> Eq for Prehashed<T> {}

impl<T: Hash + ?Sized + 'static> PartialEq for Prehashed<T> {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}

impl<T: ?Sized> Deref for Prehashed<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T: Hash + Clone + 'static> Clone for Prehashed<T> {
    fn clone(&self) -> Self {
        Self {
            hash: self.hash,
            value: self.value.clone(),
        }
    }
}

impl<T: Debug> Debug for Prehashed<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.value.fmt(f)
    }
}

impl<T: Hash + ?Sized + 'static> Hash for Prehashed<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.hash);
    }
}

/// A SipHash that does not depend on the platform's pointer width.
pub(crate) fn stable_hash128<T: Hash + ?Sized>(value: &T) -> u128 {
    struct StableHasher(SipHasher13);

    impl Hasher for StableHasher {
        fn finish(&self) -> u64 {
            self.0.finish()
        }

        fn write(&mut self, bytes: &[u8]) {
            self.0.write(bytes);
        }

        fn write_usize(&mut self, i: usize) {
            self.0.write_u64(i as u64);
        }
    }

    let mut state = StableHasher(SipHasher13::new());
    value.hash(&mut state);
    state.0.finish128()
}

/// The stable hash as 24 base64 characters, the form of the two halves of the file ID.
pub fn stable_hash_base64<T: Hash + ?Sized>(value: &T) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = stable_hash128(value).to_be_bytes();
    let mut encoded = String::with_capacity(24);
    for &[a, b, c] in bytes.as_chunks::<3>().0 {
        encoded.push(char::from(ALPHABET[(a >> 2) as usize]));
        encoded.push(char::from(ALPHABET[((a & 3) << 4 | b >> 4) as usize]));
        encoded.push(char::from(ALPHABET[((b & 15) << 2 | c >> 6) as usize]));
        encoded.push(char::from(ALPHABET[(c & 63) as usize]));
    }
    let last = bytes[15];
    encoded.push(char::from(ALPHABET[(last >> 2) as usize]));
    encoded.push(char::from(ALPHABET[((last & 3) << 4) as usize]));
    encoded.push_str("==");
    encoded
}
