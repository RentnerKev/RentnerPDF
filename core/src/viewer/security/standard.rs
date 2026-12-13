//! Password authentication for the Standard security handler (ISO 32000 §7.6).

use crate::pdf::syntax::object::{Dict, ObjRef, Object};

use super::super::Error;
use super::aes::Aes;
use super::hash::{md5, sha256, sha512};

const PAD: [u8; 32] = [
    0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08,
    0x2e, 0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Cipher {
    Identity,
    Rc4,
    Aes128,
    Aes256,
}

pub(super) struct Standard {
    key: Vec<u8>,
    filters: Option<Dict>,
    pub(super) strings: Cipher,
    pub(super) streams: Cipher,
    pub(super) embedded: Cipher,
    pub(super) metadata: bool,
}

impl Standard {
    pub(super) fn authenticate(
        dictionary: &Dict,
        id: Option<&[u8]>,
        password: &str,
    ) -> Result<Self, Error> {
        if dictionary.data().len() > 64 * 1024 {
            return Err(Error::Limit);
        }
        if dictionary.get::<Vec<u8>>(b"Filter").as_deref() != Some(b"Standard") {
            return Err(Error::UnsupportedContent);
        }
        let revision = dictionary.get::<u8>(b"R").ok_or(Error::InvalidPdf)?;
        let version = dictionary.get::<u8>(b"V").ok_or(Error::InvalidPdf)?;
        let permissions = dictionary.get::<i32>(b"P").ok_or(Error::InvalidPdf)?;
        let metadata = !matches!(
            dictionary.get::<Object>(b"EncryptMetadata"),
            Some(Object::Boolean(false))
        );
        let key = match (revision, version) {
            (2, 1) | (3, 1 | 2) | (4, 4) => legacy(
                dictionary,
                id.ok_or(Error::InvalidPdf)?,
                password,
                revision,
                version,
                permissions,
                metadata,
            )?,
            (5 | 6, 5) => modern(dictionary, password, revision, permissions, metadata)?,
            _ => return Err(Error::UnsupportedContent),
        };
        let filters = dictionary.get::<Dict>(b"CF");
        let methods = if version < 4 {
            [Cipher::Rc4; 3]
        } else {
            let select = |name| cipher(filters.as_ref(), name);
            let strings = dictionary.get::<Vec<u8>>(b"StrF");
            let streams = dictionary.get::<Vec<u8>>(b"StmF");
            let embedded = dictionary.get::<Vec<u8>>(b"EFF");
            [
                select(strings.as_deref().unwrap_or(b"Identity"))?,
                select(streams.as_deref().unwrap_or(b"Identity"))?,
                select(
                    embedded
                        .as_deref()
                        .or(streams.as_deref())
                        .unwrap_or(b"Identity"),
                )?,
            ]
        };
        let [strings, streams, embedded] = methods;
        Ok(Self {
            key,
            filters,
            strings,
            streams,
            embedded,
            metadata,
        })
    }

    pub(super) fn named(&self, name: &[u8]) -> Result<Cipher, Error> {
        cipher(self.filters.as_ref(), name)
    }

    pub(super) fn decode(
        &self,
        method: Cipher,
        id: ObjRef,
        input: &[u8],
    ) -> Result<Vec<u8>, Error> {
        if method == Cipher::Identity {
            return Ok(input.to_vec());
        }
        if method == Cipher::Aes256 {
            if self.key.len() != 32 {
                return Err(Error::InvalidPdf);
            }
            return decrypt_aes(&self.key, input);
        }
        let number = id.obj_number.to_le_bytes();
        let generation = id.generation.to_le_bytes();
        let mut key_parts = [0; 25];
        let n = self.key.len();
        if n > 16 {
            return Err(Error::InvalidPdf);
        }
        key_parts[..n].copy_from_slice(&self.key);
        key_parts[n..n + 3].copy_from_slice(&number[..3]);
        key_parts[n + 3..n + 5].copy_from_slice(&generation[..2]);
        if method == Cipher::Aes128 {
            if n != 16 {
                return Err(Error::InvalidPdf);
            }
            key_parts[n + 5..n + 9].copy_from_slice(b"sAlT");
            let key = md5(&key_parts[..n + 9]);
            return decrypt_aes(&key, input);
        }
        let key = md5(&key_parts[..n + 5]);
        let mut output = input.to_vec();
        rc4(&key[..(n + 5).min(16)], &mut output);
        Ok(output)
    }
}

fn cipher(filters: Option<&Dict>, name: &[u8]) -> Result<Cipher, Error> {
    if name == b"Identity" {
        return Ok(Cipher::Identity);
    }
    let filter = filters
        .and_then(|table| table.get::<Dict>(name))
        .ok_or(Error::InvalidPdf)?;
    match filter.get::<Vec<u8>>(b"CFM").as_deref() {
        None | Some(b"None") => Ok(Cipher::Identity),
        Some(b"V2") => Ok(Cipher::Rc4),
        Some(b"AESV2") => Ok(Cipher::Aes128),
        Some(b"AESV3") => Ok(Cipher::Aes256),
        Some(_) => Err(Error::UnsupportedContent),
    }
}

fn required_string(dict: &Dict, key: &[u8], length: usize) -> Result<Vec<u8>, Error> {
    match dict.get::<Object>(key) {
        Some(Object::String(bytes)) if bytes.len() == length => Ok(bytes),
        _ => Err(Error::InvalidPdf),
    }
}

fn legacy(
    dict: &Dict,
    id: &[u8],
    password: &str,
    revision: u8,
    version: u8,
    permissions: i32,
    metadata: bool,
) -> Result<Vec<u8>, Error> {
    let bits = if version == 1 {
        40
    } else {
        dict.get::<usize>(b"Length")
            .unwrap_or(if version == 4 { 128 } else { 40 })
    };
    if !(40..=128).contains(&bits) || !bits.is_multiple_of(8) || id.len() > 1024 {
        return Err(Error::InvalidPdf);
    }
    let len = bits / 8;
    let owner = required_string(dict, b"O", 32)?;
    let user = required_string(dict, b"U", 32)?;
    let test = |padded: &[u8; 32]| {
        let mut input = Vec::with_capacity(72 + id.len());
        input.extend_from_slice(padded);
        input.extend_from_slice(&owner);
        input.extend_from_slice(&permissions.to_le_bytes());
        input.extend_from_slice(id);
        if revision >= 4 && !metadata {
            input.extend_from_slice(&[0xff; 4]);
        }
        let mut hash = md5(&input);
        if revision > 2 {
            for _ in 0..50 {
                hash = md5(&hash[..len]);
            }
        }
        let key = &hash[..len];
        let matches = if revision == 2 {
            let mut proof = PAD;
            rc4(key, &mut proof);
            equal(&proof, &user)
        } else {
            let mut input = PAD.to_vec();
            input.extend_from_slice(id);
            let mut proof = md5(&input);
            for mask in 0..20 {
                masked_rc4(key, mask, &mut proof);
            }
            equal(&proof, &user[..16])
        };
        matches.then(|| key.to_vec())
    };
    let padded = legacy_password(password).ok_or(Error::EncryptedPdf)?;
    if let Some(key) = test(&padded) {
        return Ok(key);
    }

    // The owner password authenticates through the stored encrypted user value.
    let mut hash = md5(&padded);
    if revision > 2 {
        for _ in 0..50 {
            hash = md5(&hash);
        }
    }
    let mut recovered: [u8; 32] = owner.as_slice().try_into().map_err(|_| Error::InvalidPdf)?;
    for mask in (0..if revision == 2 { 1 } else { 20 }).rev() {
        masked_rc4(&hash[..len], mask, &mut recovered);
    }
    test(&recovered).ok_or(Error::EncryptedPdf)
}

fn legacy_password(password: &str) -> Option<[u8; 32]> {
    const ACCENTS: &str = "˘ˇˆ˙˝˛˚˜";
    const SYMBOLS: &str = "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž";
    let mut output = [0; 32];
    let mut len = 0;
    for (offset, ch) in password.chars().take(32).enumerate() {
        let byte = match ch {
            '\u{0}'..='\u{17}' | ' '..='~' | '\u{a1}'..='\u{ac}' | '\u{ae}'..='\u{ff}' => ch as u8,
            '€' => 0xa0,
            other => ACCENTS
                .chars()
                .position(|c| c == other)
                .map(|index| 0x18 + index as u8)
                .or_else(|| {
                    SYMBOLS
                        .chars()
                        .position(|c| c == other)
                        .map(|index| 0x80 + index as u8)
                })?,
        };
        output[offset] = byte;
        len = offset + 1;
    }
    output[len..].copy_from_slice(&PAD[..32 - len]);
    Some(output)
}

fn modern(
    dict: &Dict,
    password: &str,
    revision: u8,
    permissions: i32,
    metadata: bool,
) -> Result<Vec<u8>, Error> {
    let owner = required_string(dict, b"O", 48)?;
    let user = required_string(dict, b"U", 48)?;
    // Modern handlers store UTF-8. Passwords that require SASLprep normalization
    // must be supplied in their prepared form.
    let password = &password.as_bytes()[..password.len().min(127)];
    let hash = |salt, suffix| password_hash(password, salt, suffix, revision);
    let (entry, parameters, suffix) = if equal(&hash(&owner[32..40], &user)?, &owner[..32]) {
        (b"OE", &owner, user.as_slice())
    } else if equal(&hash(&user[32..40], &[])?, &user[..32]) {
        (b"UE", &user, &[][..])
    } else {
        return Err(Error::EncryptedPdf);
    };
    let mut key = required_string(dict, entry, 32)?;
    let intermediate = hash(&parameters[40..48], suffix)?;
    // ISO 32000-2, Algorithm 2.A. UE and OE contain two blocks without
    // an IV prefix. The first decrypts directly (zero initial chaining
    // value). Only the second is chained, using the original first block.
    let aes = Aes::new(&intermediate).ok_or(Error::InvalidPdf)?;
    let (first, second) = key.split_first_chunk_mut::<16>().ok_or(Error::InvalidPdf)?;
    let previous = *first;
    *first = aes.decrypt_block(previous);
    aes.decrypt_cbc(second, previous);

    let proof = required_string(dict, b"Perms", 16)?;
    let proof = Aes::new(&key)
        .ok_or(Error::InvalidPdf)?
        .decrypt_block(proof.try_into().map_err(|_| Error::InvalidPdf)?);
    if proof[..4] != permissions.to_le_bytes()
        || proof[4..8] != [0xff; 4]
        || proof[8] != if metadata { b'T' } else { b'F' }
        || &proof[9..12] != b"adb"
    {
        return Err(Error::InvalidPdf);
    }
    Ok(key)
}

fn password_hash(
    password: &[u8],
    salt: &[u8],
    suffix: &[u8],
    revision: u8,
) -> Result<[u8; 32], Error> {
    let mut input = Vec::new();
    input.extend_from_slice(password);
    input.extend_from_slice(salt);
    input.extend_from_slice(suffix);
    let initial = sha256(&input);
    if revision == 5 {
        return Ok(initial);
    }

    // Algorithm 2.B: the largest input is 64 × (127 + 64 + 48) bytes.
    // The byte termination condition cannot require more than 287 rounds.
    let mut round_data = Vec::with_capacity(64 * (password.len() + 64 + suffix.len()));
    let mut digest = [0; 64];
    digest[..32].copy_from_slice(&initial);
    let mut length = 32;
    for round in 1..=287 {
        round_data.clear();
        for _ in 0..64 {
            round_data.extend_from_slice(password);
            round_data.extend_from_slice(&digest[..length]);
            round_data.extend_from_slice(suffix);
        }
        let iv = digest[16..32].try_into().map_err(|_| Error::InvalidPdf)?;
        Aes::new(&digest[..16])
            .ok_or(Error::InvalidPdf)?
            .encrypt_cbc(&mut round_data, iv);
        let selector: u16 = round_data[..16].iter().map(|&byte| u16::from(byte)).sum();
        length = match selector % 3 {
            0 => {
                digest[..32].copy_from_slice(&sha256(&round_data));
                32
            }
            1 => {
                digest = sha512(&round_data, true);
                48
            }
            _ => {
                digest = sha512(&round_data, false);
                64
            }
        };
        let last = round_data.last().copied().ok_or(Error::InvalidPdf)?;
        if round >= 64 && round >= u16::from(last) + 32 {
            return digest[..32].try_into().map_err(|_| Error::InvalidPdf);
        }
    }
    Err(Error::Limit)
}

fn decrypt_aes(key: &[u8], input: &[u8]) -> Result<Vec<u8>, Error> {
    if input.len() < 32 || !input.len().is_multiple_of(16) {
        return Err(Error::InvalidPdf);
    }
    let iv = input[..16].try_into().map_err(|_| Error::InvalidPdf)?;
    let mut output = input[16..].to_vec();
    Aes::new(key)
        .ok_or(Error::InvalidPdf)?
        .decrypt_cbc(&mut output, iv);
    let pad = output.last().copied().ok_or(Error::InvalidPdf)?;
    if !(1..=16).contains(&pad)
        || !output[output.len() - usize::from(pad)..]
            .iter()
            .all(|byte| *byte == pad)
    {
        return Err(Error::InvalidPdf);
    }
    output.truncate(output.len() - usize::from(pad));
    Ok(output)
}

fn equal(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0, |diff, (a, b)| diff | (a ^ b))
            == 0
}

fn masked_rc4(key: &[u8], mask: u8, value: &mut [u8]) {
    let mut masked = [0; 16];
    for (byte, original) in masked.iter_mut().zip(key) {
        *byte = original ^ mask;
    }
    rc4(&masked[..key.len()], value);
}

fn rc4(key: &[u8], bytes: &mut [u8]) {
    let mut state: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(state[i]).wrapping_add(key[i % key.len()]);
        state.swap(i, usize::from(j));
    }
    j = 0;
    let mut i = 0u8;
    for byte in bytes {
        i = i.wrapping_add(1);
        j = j.wrapping_add(state[usize::from(i)]);
        state.swap(usize::from(i), usize::from(j));
        *byte ^= state[usize::from(state[usize::from(i)].wrapping_add(state[usize::from(j)]))];
    }
}
