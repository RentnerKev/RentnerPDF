//! The published algorithms of password-protected PDFs: AES (FIPS 197), SHA-2
//! (FIPS 180-4) and the password hash of ISO 32000-2. The viewer decrypts with
//! them, `crate::encryption` encrypts.
//!
//! The tables of AES are read at places that depend on the key, so this code
//! does not run in constant time. The security model says what that means.

pub(crate) mod aes;
pub(crate) mod keystream;
pub(crate) mod password;
pub(crate) mod sha2;

/// Overwrites a key or a password in a way that LLVM does not remove as a
/// dead store.
pub(crate) fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    std::hint::black_box(bytes);
}

/// Bytes that are overwritten when they are dropped.
pub(crate) struct Secret(pub(crate) Vec<u8>);

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

#[cfg(test)]
mod tests;
