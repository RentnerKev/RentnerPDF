//! The Standard security handler of ISO 32000-2, revision 6: the keys of a
//! file and the entries of its encryption dictionary (§7.6.4).

use crate::crypto::aes::Aes;
use crate::crypto::keystream::Keystream;
use crate::crypto::password::{MAX_PASSWORD_BYTES, password_hash};
use crate::crypto::wipe;

const HEX: &[u8; 16] = b"0123456789ABCDEF";

pub(super) struct Handler {
    /// Encrypts with the key of the file.
    aes: Aes,
    random: Keystream,
    permissions: u32,
    user: [u8; 48],
    user_key: [u8; 32],
    owner: [u8; 48],
    owner_key: [u8; 32],
    proof: [u8; 16],
}

impl Handler {
    pub(super) fn new(user: &[u8], owner: &[u8], permissions: u32, seed: &[u8]) -> Self {
        let user = &user[..user.len().min(MAX_PASSWORD_BYTES)];
        let owner = &owner[..owner.len().min(MAX_PASSWORD_BYTES)];
        let mut key = [0; 32];
        // The seed has 32 bytes.
        for (byte, random) in key.iter_mut().zip(seed) {
            *byte = *random;
        }
        let mut random = Keystream::new(&key);
        key = random.bytes();
        let (user, user_key) = entries(user, &[], &key, &mut random);
        let (owner, owner_key) = entries(owner, &user, &key, &mut random);
        let aes = Aes::aes256(&key);
        wipe(&mut key);
        // Algorithm 10: the permissions once more, so that a change of the
        // entry P without the key shows.
        let mut proof = random.block();
        proof[..4].copy_from_slice(&permissions.to_le_bytes());
        proof[4..8].fill(0xff);
        // T stands for encrypted metadata.
        proof[8..12].copy_from_slice(b"Tadb");
        let proof = aes.encrypt_block(proof);
        Self {
            aes,
            random,
            permissions,
            user,
            user_key,
            owner,
            owner_key,
            proof,
        }
    }

    /// The size of `len` bytes once they are encrypted.
    pub(super) fn sealed_len(len: usize) -> usize {
        16 + (len / 16 + 1) * 16
    }

    /// Appends a new initialization vector and the encrypted `plain`: AES in
    /// CBC mode, padded to whole blocks (Algorithm 1.A).
    pub(super) fn seal(&mut self, plain: &[u8], out: &mut Vec<u8>) {
        let iv = self.random.block();
        out.reserve(Self::sealed_len(plain.len()));
        out.extend_from_slice(&iv);
        let start = out.len();
        out.extend_from_slice(plain);
        let padding = 16 - plain.len() % 16;
        out.resize(out.len() + padding, padding as u8);
        self.aes.encrypt_cbc(&mut out[start..], iv);
    }

    /// The encryption dictionary.
    pub(super) fn write_dictionary(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(
            b"<<\n/Filter /Standard\n/V 5\n/R 6\n/Length 256\n/CF <<\n/StdCF <<\n/Type /CryptFilter\n/CFM /AESV3\n/AuthEvent /DocOpen\n/Length 32\n>>\n>>\n/StmF /StdCF\n/StrF /StdCF\n/EncryptMetadata true\n/P ",
        );
        // Readers expect the 32 bits as a signed number.
        out.extend_from_slice((self.permissions as i32).to_string().as_bytes());
        let entries: [(&[u8], &[u8]); 5] = [
            (b"U", &self.user),
            (b"UE", &self.user_key),
            (b"O", &self.owner),
            (b"OE", &self.owner_key),
            (b"Perms", &self.proof),
        ];
        for (name, value) in entries {
            out.extend_from_slice(b"\n/");
            out.extend_from_slice(name);
            out.push(b' ');
            write_hex(value, out);
        }
        out.extend_from_slice(b"\n>>");
    }

    /// A new file identifier. The old one is a hash of the content, which
    /// would confirm a guess of what the file contains.
    pub(super) fn write_file_id(&mut self, out: &mut Vec<u8>) {
        let id = self.random.block();
        out.push(b'[');
        write_hex(&id, out);
        out.push(b' ');
        write_hex(&id, out);
        out.push(b']');
    }
}

/// Algorithms 8 and 9: how a password is recognized, and the key of the file
/// encrypted with it. `user` is empty for the user password.
fn entries(
    password: &[u8],
    user: &[u8],
    key: &[u8; 32],
    random: &mut Keystream,
) -> ([u8; 48], [u8; 32]) {
    let salts: [u8; 16] = random.bytes();
    let (validation, wrapping) = salts.split_at(8);
    let mut entry = [0; 48];
    entry[..32].copy_from_slice(&password_hash(password, validation, user));
    entry[32..].copy_from_slice(&salts);
    let mut intermediate = password_hash(password, wrapping, user);
    let mut wrapped = *key;
    Aes::aes256(&intermediate).encrypt_cbc(&mut wrapped, [0; 16]);
    wipe(&mut intermediate);
    (entry, wrapped)
}

fn write_hex(bytes: &[u8], out: &mut Vec<u8>) {
    out.push(b'<');
    for &byte in bytes {
        out.push(HEX[usize::from(byte >> 4)]);
        out.push(HEX[usize::from(byte & 15)]);
    }
    out.push(b'>');
}
