//! Dictionaries that the host hands over at run time.
//!
//! The modules for browsers are built without the dictionaries, because few
//! documents need one. A text that does stops its render, the host asks for
//! the missing scripts, loads their files and renders again.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Dictionary, Script};
use crate::error::{Error, ErrorCode};

/// Above every dictionary, so that a wrong file cannot claim more memory.
#[cfg(any(test, rentnerpdf_wasm, rentnerpdf_layout_viewer))]
const MAX_BYTES: usize = 1024 * 1024;

/// The dictionaries of this module, for all of its engines.
pub(super) static SUPPLIED: Supplied = Supplied::new();

pub(super) struct Supplied {
    /// In the order of [`Script`].
    files: [OnceLock<Vec<u8>>; Script::WITH_DICTIONARY],
    /// One bit per script whose dictionary a text needed in vain.
    missing: AtomicU32,
}

impl Supplied {
    const fn new() -> Self {
        Self {
            files: [const { OnceLock::new() }; Script::WITH_DICTIONARY],
            missing: AtomicU32::new(0),
        }
    }

    /// The dictionary of `script`, which counts as missing without one.
    pub(super) fn get(&self, script: Script) -> Option<Dictionary<'_>> {
        let slot = script as usize;
        let dictionary = self.files.get(slot)?.get();
        if dictionary.is_none() {
            self.missing.fetch_or(1 << slot, Ordering::Relaxed);
        }
        Dictionary::parse(dictionary?)
    }

    /// Takes the file of the script at `slot`: the length of the dictionary
    /// in four bytes, then the dictionary as a Brotli stream. `None` for
    /// another file.
    #[cfg(any(test, rentnerpdf_wasm, rentnerpdf_layout_viewer))]
    fn supply(&self, slot: u32, file: &[u8]) -> Option<()> {
        let slot = self.files.get(slot as usize)?;
        let (length, packed) = file.split_first_chunk()?;
        let length = u32::from_le_bytes(*length) as usize;
        if length > MAX_BYTES {
            return None;
        }
        let dictionary = crate::brotli::decompress(packed, length)?;
        let Dictionary { alphabet, .. } = Dictionary::parse(&dictionary)?;
        // The place of a character in the ranges is its key, one byte.
        let mut keys = 0;
        for &[start_lo, start_hi, end_lo, end_hi] in alphabet.as_chunks::<4>().0 {
            let start = u16::from_le_bytes([start_lo, start_hi]);
            let end = u16::from_le_bytes([end_lo, end_hi]);
            keys += u32::from(end.checked_sub(start)?);
        }
        if keys > 256 {
            return None;
        }
        // Two documents can wait for the same file.
        let _ = slot.set(dictionary);
        Some(())
    }

    fn check(&self) -> Result<(), Error> {
        if self.missing.load(Ordering::Relaxed) == 0 {
            return Ok(());
        }
        Err(Error::new(
            ErrorCode::Internal,
            "Thai, Lao, Khmer and Myanmar text needs a dictionary for its line breaks, which is not loaded",
        ))
    }
}

/// Stops a render whose text needed a missing dictionary.
#[cfg(not(feature = "line-break-dictionaries"))]
pub(in crate::text) fn check() -> Result<(), Error> {
    SUPPLIED.check()
}

/// Forgets what the last render missed, for hosts that did not ask.
#[cfg(any(test, rentnerpdf_wasm, rentnerpdf_layout_viewer))]
pub(crate) fn begin() {
    let _ = take_missing();
}

/// The scripts whose dictionaries a text needed in vain, one bit per slot:
/// Thai, Lao, Khmer and Myanmar. They count once, so a later call that fails
/// before it gets here is not taken for one that misses them.
#[cfg(any(test, rentnerpdf_wasm, rentnerpdf_layout_viewer))]
pub(crate) fn take_missing() -> u32 {
    SUPPLIED.missing.swap(0, Ordering::Relaxed)
}

/// Takes the file of the script at `slot`; `None` if it holds no dictionary.
#[cfg(any(test, rentnerpdf_wasm, rentnerpdf_layout_viewer))]
pub(crate) fn supply(slot: u32, file: &[u8]) -> Option<()> {
    SUPPLIED.supply(slot, file)
}

#[cfg(test)]
mod tests;
