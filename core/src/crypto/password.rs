//! The hash of a password in PDFs with AES-256: ISO 32000-2, Algorithm 2.B.

use super::aes::Aes;
use super::sha2::{sha256, sha512};
use super::wipe;

/// The bytes of a password that count.
pub(crate) const MAX_PASSWORD_BYTES: usize = 127;

/// Hashes the password with an eight-byte salt. `user` is the entry U with
/// its 48 bytes for the owner password, and empty for the user password.
pub(crate) fn password_hash(password: &[u8], salt: &[u8], user: &[u8]) -> [u8; 32] {
    let mut digest = [0u8; 64];
    let mut initial = initial_hash(password, salt, user);
    digest[..32].copy_from_slice(&initial);
    wipe(&mut initial);
    let mut length = 32;
    // The largest input is 64 × (127 + 64 + 48) bytes.
    let mut data = Vec::with_capacity(64 * (password.len() + 64 + user.len()));
    // The last byte ends the loop after 287 rounds at the latest.
    let mut round = 0_u16;
    loop {
        round += 1;
        data.clear();
        data.extend_from_slice(password);
        data.extend_from_slice(&digest[..length]);
        data.extend_from_slice(user);
        let total = data.len() * 64;
        while data.len() < total {
            data.extend_from_within(..data.len().min(total - data.len()));
        }
        let mut key = [0; 16];
        let mut iv = [0; 16];
        key.copy_from_slice(&digest[..16]);
        iv.copy_from_slice(&digest[16..32]);
        Aes::aes128(&key).encrypt_cbc(&mut data, iv);
        wipe(&mut key);
        wipe(&mut iv);
        // The first 16 bytes as a number modulo 3, which their sum has too.
        let selector: u16 = data[..16].iter().map(|&byte| u16::from(byte)).sum();
        length = match selector % 3 {
            0 => {
                digest[..32].copy_from_slice(&sha256(&data));
                32
            }
            1 => {
                digest = sha512(&data, true);
                48
            }
            _ => {
                digest = sha512(&data, false);
                64
            }
        };
        let last = data.last().copied().unwrap_or_default();
        if round >= 64 && round >= u16::from(last) + 32 {
            break;
        }
    }
    let mut result = [0; 32];
    result.copy_from_slice(&digest[..32]);
    wipe(&mut data);
    wipe(&mut digest);
    result
}

/// How the hash starts, and all of it in files of Acrobat 9 (revision 5).
pub(crate) fn initial_hash(password: &[u8], salt: &[u8], user: &[u8]) -> [u8; 32] {
    let mut input = [password, salt, user].concat();
    let hash = sha256(&input);
    wipe(&mut input);
    hash
}
