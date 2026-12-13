//! Password authentication for the Standard security handler (ISO 32000 §7.6).

use crate::pdf::syntax::object::{Dict, ObjRef, Object};

use super::super::{Error, wipe};
use super::aes::{Aes, xor as xor_block};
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
    aes256: Option<Aes>,
    filters: Option<Dict>,
    pub(super) strings: Cipher,
    pub(super) streams: Cipher,
    pub(super) embedded: Cipher,
    pub(super) metadata: bool,
}

impl Drop for Standard {
    fn drop(&mut self) {
        wipe(&mut self.key);
    }
}

/// Prepared per-object decryption state so key derivation and RC4 KSA run once
/// per indirect object instead of once per dictionary string.
pub(super) enum ObjectCipher<'a> {
    Identity,
    Aes256(&'a Aes),
    Aes128(Aes),
    Rc4([u8; 256]),
}

impl Drop for ObjectCipher<'_> {
    fn drop(&mut self) {
        if let Self::Rc4(state) = self {
            wipe(state);
        }
    }
}

/// Validated stream decryption plan so `/Length` is known upfront and payload
/// bytes decrypt directly into the output buffer without an intermediate `Vec`.
pub(super) enum StreamPlan<'a> {
    Identity {
        raw: &'a [u8],
    },
    Rc4 {
        raw: &'a [u8],
    },
    Aes {
        iv: [u8; 16],
        body: &'a [u8],
        tail: [u8; 16],
        tail_len: usize,
    },
}

impl Drop for StreamPlan<'_> {
    fn drop(&mut self) {
        if let Self::Aes { tail, .. } = self {
            wipe(tail);
        }
    }
}

impl StreamPlan<'_> {
    pub(super) fn plain_len(&self) -> usize {
        match self {
            Self::Identity { raw } | Self::Rc4 { raw } => raw.len(),
            Self::Aes { body, tail_len, .. } => body.len() + tail_len,
        }
    }
}

impl ObjectCipher<'_> {
    fn as_aes(&self) -> Option<&Aes> {
        match self {
            Self::Aes256(aes) => Some(aes),
            Self::Aes128(aes) => Some(aes),
            Self::Identity | Self::Rc4(_) => None,
        }
    }

    pub(super) fn plan_stream<'s>(&self, raw: &'s [u8]) -> Result<StreamPlan<'s>, Error> {
        match self {
            Self::Identity => Ok(StreamPlan::Identity { raw }),
            Self::Rc4(_) => Ok(StreamPlan::Rc4 { raw }),
            Self::Aes256(_) | Self::Aes128(_) => {
                let aes = self.as_aes().ok_or(Error::InvalidPdf)?;
                if raw.is_empty() || raw.len() == 16 {
                    return Ok(StreamPlan::Identity { raw: &[] });
                }
                if raw.len() < 32 || !raw.len().is_multiple_of(16) {
                    return Err(Error::InvalidPdf);
                }
                let iv: [u8; 16] = raw[..16].try_into().map_err(|_| Error::InvalidPdf)?;
                let last_offset = raw.len() - 16;
                let prev_block: [u8; 16] = raw[last_offset - 16..last_offset]
                    .try_into()
                    .map_err(|_| Error::InvalidPdf)?;
                let last_block: [u8; 16] = raw[last_offset..]
                    .try_into()
                    .map_err(|_| Error::InvalidPdf)?;
                let mut tail = aes.decrypt_block(last_block);
                xor_block(&mut tail, &prev_block);
                let pad = tail[15];
                if !(1..=16).contains(&pad)
                    || !tail[16 - usize::from(pad)..]
                        .iter()
                        .all(|&byte| byte == pad)
                {
                    wipe(&mut tail);
                    return Err(Error::InvalidPdf);
                }
                Ok(StreamPlan::Aes {
                    iv,
                    body: &raw[16..last_offset],
                    tail,
                    tail_len: 16 - usize::from(pad),
                })
            }
        }
    }

    pub(super) fn write_stream(&self, plan: &StreamPlan<'_>, dest: &mut Vec<u8>) {
        match (self, plan) {
            (_, StreamPlan::Identity { raw }) => dest.extend_from_slice(raw),
            (Self::Rc4(initial), StreamPlan::Rc4 { raw }) => {
                let start = dest.len();
                dest.extend_from_slice(raw);
                let mut state = *initial;
                rc4_apply(&mut state, &mut dest[start..]);
                wipe(&mut state);
            }
            (
                Self::Aes256(_) | Self::Aes128(_),
                StreamPlan::Aes {
                    iv,
                    body,
                    tail,
                    tail_len,
                },
            ) => {
                if let Some(aes) = self.as_aes() {
                    if !body.is_empty() {
                        let start = dest.len();
                        dest.extend_from_slice(body);
                        aes.decrypt_cbc(&mut dest[start..], *iv);
                    }
                    dest.extend_from_slice(&tail[..*tail_len]);
                }
            }
            _ => {}
        }
    }

    pub(super) fn decode_into(&self, input: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        out.clear();
        let plan = self.plan_stream(input)?;
        out.try_reserve(plan.plain_len())
            .map_err(|_| Error::Limit)?;
        self.write_stream(&plan, out);
        Ok(())
    }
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
        if !dictionary.name_eq(b"Filter", b"Standard") {
            return Err(Error::UnsupportedContent);
        }
        let revision = dictionary.get::<u8>(b"R").ok_or(Error::InvalidPdf)?;
        let version = dictionary.get::<u8>(b"V").ok_or(Error::InvalidPdf)?;
        let permissions = dictionary
            .get::<i64>(b"P")
            .filter(|&value| (i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&value))
            .map(|value| value as u32)
            .ok_or(Error::InvalidPdf)?;
        let metadata = !matches!(
            dictionary.get::<Object>(b"EncryptMetadata"),
            Some(Object::Boolean(false))
        );
        let (key, aes256) = match (revision, version) {
            (2, 1) | (3, 1 | 2) | (4, 4) => (
                legacy(
                    dictionary,
                    id.ok_or(Error::InvalidPdf)?,
                    password,
                    revision,
                    version,
                    permissions,
                    metadata,
                )?,
                None,
            ),
            (5 | 6, 5) => {
                let (key, aes) = modern(dictionary, password, revision, permissions, metadata)?;
                (key, Some(aes))
            }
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
            aes256,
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

    pub(super) fn object_cipher(
        &self,
        method: Cipher,
        id: ObjRef,
    ) -> Result<ObjectCipher<'_>, Error> {
        if method == Cipher::Identity {
            return Ok(ObjectCipher::Identity);
        }
        if method == Cipher::Aes256 {
            let aes = self.aes256.as_ref().ok_or(Error::InvalidPdf)?;
            return Ok(ObjectCipher::Aes256(aes));
        }
        let number = id.obj_number.to_le_bytes();
        let generation = id.generation.to_le_bytes();
        let mut key_parts = [0u8; 25];
        let n = self.key.len();
        if n == 0 || n > 16 {
            return Err(Error::InvalidPdf);
        }
        key_parts[..n].copy_from_slice(&self.key);
        key_parts[n..n + 3].copy_from_slice(&number[..3]);
        key_parts[n + 3..n + 5].copy_from_slice(&generation[..2]);
        let result = if method == Cipher::Aes128 {
            if n != 16 {
                wipe(&mut key_parts);
                return Err(Error::InvalidPdf);
            }
            key_parts[n + 5..n + 9].copy_from_slice(b"sAlT");
            let mut key = md5(&key_parts[..n + 9]);
            let aes = Aes::new(&key).ok_or(Error::InvalidPdf);
            wipe(&mut key);
            aes.map(ObjectCipher::Aes128)
        } else {
            let mut key = md5(&key_parts[..n + 5]);
            let state = rc4_ksa(&key[..(n + 5).min(16)]);
            wipe(&mut key);
            Ok(ObjectCipher::Rc4(state))
        };
        wipe(&mut key_parts);
        result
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

fn required_string_at_least(dict: &Dict, key: &[u8], min_length: usize) -> Result<Vec<u8>, Error> {
    match dict.get::<Object>(key) {
        Some(Object::String(bytes)) if bytes.len() >= min_length => Ok(bytes),
        _ => Err(Error::InvalidPdf),
    }
}

fn cf_length_bits(dict: &Dict) -> Option<usize> {
    let cf = dict.get::<Dict>(b"CF")?;
    let name = dict
        .get::<Vec<u8>>(b"StmF")
        .or_else(|| dict.get::<Vec<u8>>(b"StrF"));
    let filter = name
        .as_deref()
        .and_then(|key| cf.get::<Dict>(key))
        .or_else(|| cf.get::<Dict>(b"StdCF"))?;
    let raw = filter.get::<usize>(b"Length")?;
    if (5..=16).contains(&raw) {
        Some(raw * 8)
    } else if (40..=128).contains(&raw) {
        Some(raw)
    } else {
        None
    }
}

fn legacy(
    dict: &Dict,
    id: &[u8],
    password: &str,
    revision: u8,
    version: u8,
    permissions: u32,
    metadata: bool,
) -> Result<Vec<u8>, Error> {
    let bits = if version == 1 {
        40
    } else if let Some(bits) = dict.get::<usize>(b"Length") {
        bits
    } else if version == 4 {
        cf_length_bits(dict).unwrap_or(128)
    } else {
        40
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
        wipe(&mut input);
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
            let mut proof_input = Vec::with_capacity(PAD.len() + id.len());
            proof_input.extend_from_slice(&PAD);
            proof_input.extend_from_slice(id);
            let mut proof = md5(&proof_input);
            for mask in 0..20 {
                masked_rc4(key, mask, &mut proof);
            }
            equal(&proof, &user[..16])
        };
        let result = matches.then(|| key.to_vec());
        wipe(&mut hash);
        result
    };
    let mut padded = legacy_password(password).ok_or(Error::EncryptedPdf)?;
    if let Some(key) = test(&padded) {
        wipe(&mut padded);
        return Ok(key);
    }

    // The owner password authenticates through the stored encrypted user value.
    let mut hash = md5(&padded);
    wipe(&mut padded);
    if revision > 2 {
        for _ in 0..50 {
            hash = md5(&hash);
        }
    }
    let mut recovered: [u8; 32] = owner.as_slice().try_into().map_err(|_| Error::InvalidPdf)?;
    for mask in (0..if revision == 2 { 1 } else { 20 }).rev() {
        masked_rc4(&hash[..len], mask, &mut recovered);
    }
    wipe(&mut hash);
    let result = test(&recovered).ok_or(Error::EncryptedPdf);
    wipe(&mut recovered);
    result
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
    permissions: u32,
    metadata: bool,
) -> Result<(Vec<u8>, Aes), Error> {
    let owner_bytes = required_string_at_least(dict, b"O", 48)?;
    let user_bytes = required_string_at_least(dict, b"U", 48)?;
    let owner = &owner_bytes[..48];
    let user = &user_bytes[..48];
    // Modern handlers store UTF-8. Passwords that require SASLprep normalization
    // must be supplied in their prepared form.
    let password = &password.as_bytes()[..password.len().min(127)];
    let hash = |salt, suffix| password_hash(password, salt, suffix, revision);
    // Test user password first: almost all opens authenticate with the user
    // password, avoiding an unnecessary second ~200-round R6 derivation.
    let (entry, parameters, suffix) = if equal(&hash(&user[32..40], &[])?, &user[..32]) {
        (b"UE", user, &[][..])
    } else if equal(&hash(&owner[32..40], user)?, &owner[..32]) {
        (b"OE", owner, user)
    } else {
        return Err(Error::EncryptedPdf);
    };
    let mut key = required_string(dict, entry, 32)?;
    let mut intermediate = hash(&parameters[40..48], suffix)?;
    // ISO 32000-2, Algorithm 2.A. UE and OE contain two blocks without
    // an IV prefix. The first decrypts directly (zero initial chaining
    // value). Only the second is chained, using the original first block.
    let aes = Aes::new(&intermediate).ok_or(Error::InvalidPdf);
    wipe(&mut intermediate);
    let aes = aes?;
    let (first, second) = key.split_first_chunk_mut::<16>().ok_or(Error::InvalidPdf)?;
    let previous = *first;
    *first = aes.decrypt_block(previous);
    aes.decrypt_cbc(second, previous);
    drop(aes);

    let proof = required_string(dict, b"Perms", 16)?;
    let file_aes = Aes::new(&key).ok_or(Error::InvalidPdf)?;
    let mut proof = file_aes.decrypt_block(proof.try_into().map_err(|_| Error::InvalidPdf)?);
    let valid = proof[..4] == permissions.to_le_bytes()
        && proof[4..8] == [0xff; 4]
        && proof[8] == if metadata { b'T' } else { b'F' }
        && &proof[9..12] == b"adb";
    wipe(&mut proof);
    if !valid {
        wipe(&mut key);
        return Err(Error::InvalidPdf);
    }
    Ok((key, file_aes))
}

fn password_hash(
    password: &[u8],
    salt: &[u8],
    suffix: &[u8],
    revision: u8,
) -> Result<[u8; 32], Error> {
    let mut input = Vec::with_capacity(password.len() + salt.len() + suffix.len());
    input.extend_from_slice(password);
    input.extend_from_slice(salt);
    input.extend_from_slice(suffix);
    let initial = sha256(&input);
    wipe(&mut input);
    if revision == 5 {
        return Ok(initial);
    }

    // Algorithm 2.B: the largest input is 64 × (127 + 64 + 48) bytes.
    // The byte termination condition cannot require more than 287 rounds.
    let mut round_data = Vec::with_capacity(64 * (password.len() + 64 + suffix.len()));
    let mut digest = [0u8; 64];
    digest[..32].copy_from_slice(&initial);
    let mut length = 32;
    let mut result = Err(Error::Limit);
    for round in 1..=287 {
        round_data.clear();
        round_data.extend_from_slice(password);
        round_data.extend_from_slice(&digest[..length]);
        round_data.extend_from_slice(suffix);
        let unit = round_data.len();
        let total = unit * 64;
        round_data.resize(total, 0);
        let mut filled = unit;
        while filled < total {
            round_data.copy_within(0..filled, filled);
            filled *= 2;
        }
        let Ok(iv) = digest[16..32].try_into() else {
            result = Err(Error::InvalidPdf);
            break;
        };
        let Some(aes) = Aes::new(&digest[..16]) else {
            result = Err(Error::InvalidPdf);
            break;
        };
        aes.encrypt_cbc(&mut round_data, iv);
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
        let Some(last) = round_data.last().copied() else {
            result = Err(Error::InvalidPdf);
            break;
        };
        if round >= 64 && round >= u16::from(last) + 32 {
            result = digest[..32].try_into().map_err(|_| Error::InvalidPdf);
            break;
        }
    }
    wipe(&mut round_data);
    wipe(&mut digest);
    result
}

fn equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let diff = left
        .iter()
        .zip(right)
        .fold(0u8, |acc, (&a, &b)| acc | (a ^ b));
    std::hint::black_box(diff) == 0
}

fn masked_rc4(key: &[u8], mask: u8, value: &mut [u8]) {
    let mut masked = [0u8; 16];
    for (byte, original) in masked.iter_mut().zip(key) {
        *byte = original ^ mask;
    }
    rc4(&masked[..key.len()], value);
    wipe(&mut masked);
}

fn rc4_ksa(key: &[u8]) -> [u8; 256] {
    let mut state: [u8; 256] = std::array::from_fn(|i| i as u8);
    if key.is_empty() {
        return state;
    }
    let mut j = 0u8;
    let mut k = 0usize;
    for i in 0..256 {
        j = j.wrapping_add(state[i]).wrapping_add(key[k]);
        state.swap(i, usize::from(j));
        k += 1;
        if k == key.len() {
            k = 0;
        }
    }
    state
}

fn rc4_apply(state: &mut [u8; 256], bytes: &mut [u8]) {
    let mut i = 0u8;
    let mut j = 0u8;
    for byte in bytes {
        i = i.wrapping_add(1);
        let si = state[usize::from(i)];
        j = j.wrapping_add(si);
        let sj = state[usize::from(j)];
        state[usize::from(i)] = sj;
        state[usize::from(j)] = si;
        *byte ^= state[usize::from(si.wrapping_add(sj))];
    }
}

fn rc4(key: &[u8], bytes: &mut [u8]) {
    let mut state = rc4_ksa(key);
    rc4_apply(&mut state, bytes);
    wipe(&mut state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::expect_used, reason = "fixed 16-byte AES test key")]
    fn aes_decodes_empty_and_iv_only_inputs_and_rejects_malformed() {
        let key = [0x42u8; 16];
        let aes = Aes::new(&key).expect("16-byte AES key");
        let cipher = ObjectCipher::Aes128(aes);
        let mut out = Vec::new();
        assert!(cipher.decode_into(&[], &mut out).is_ok());
        assert!(out.is_empty());
        assert!(cipher.decode_into(&[0u8; 16], &mut out).is_ok());
        assert!(out.is_empty());
        assert!(matches!(
            cipher.decode_into(&[0u8; 15], &mut out),
            Err(Error::InvalidPdf)
        ));
        assert!(matches!(
            cipher.decode_into(&[0u8; 31], &mut out),
            Err(Error::InvalidPdf)
        ));
    }
}
