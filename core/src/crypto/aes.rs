//! AES block operations and CBC as specified in FIPS 197 and SP 800-38A.

const fn multiply(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0;
    let mut bits = 8;
    while bits != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = (a << 1) ^ if a & 0x80 == 0 { 0 } else { 0x1b };
        b >>= 1;
        bits -= 1;
    }
    product
}

const fn substitution() -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut inverse = if i == 0 { 0 } else { 1 };
        let mut power = i as u8;
        let mut exponent = 254;
        while exponent > 0 {
            if exponent & 1 != 0 {
                inverse = multiply(inverse, power);
            }
            power = multiply(power, power);
            exponent >>= 1;
        }
        table[i] = inverse
            ^ inverse.rotate_left(1)
            ^ inverse.rotate_left(2)
            ^ inverse.rotate_left(3)
            ^ inverse.rotate_left(4)
            ^ 0x63;
        i += 1;
    }
    table
}

#[cfg(any(test, feature = "viewer"))]
const fn invert(table: [u8; 256]) -> [u8; 256] {
    let mut inverse = [0; 256];
    let mut i = 0;
    while i < 256 {
        inverse[table[i] as usize] = i as u8;
        i += 1;
    }
    inverse
}

const SBOX: [u8; 256] = substitution();
#[cfg(any(test, feature = "viewer"))]
const INVERSE_SBOX: [u8; 256] = invert(SBOX);

pub(crate) struct Aes {
    keys: [[u8; 16]; 15],
    rounds: usize,
}

impl Drop for Aes {
    fn drop(&mut self) {
        for round in &mut self.keys {
            super::wipe(round);
        }
    }
}

impl Aes {
    /// AES-128 or AES-256, whichever the length of the key asks for.
    #[cfg(any(test, feature = "viewer"))]
    pub(crate) fn new(key: &[u8]) -> Option<Self> {
        if let Ok(key) = key.try_into() {
            return Some(Self::aes128(key));
        }
        key.try_into().ok().map(Self::aes256)
    }

    pub(crate) fn aes128(key: &[u8; 16]) -> Self {
        Self::expand(key, 10, 4)
    }

    pub(crate) fn aes256(key: &[u8; 32]) -> Self {
        Self::expand(key, 14, 8)
    }

    /// The keys of all rounds for a key of `nk` words.
    fn expand(key: &[u8], rounds: usize, nk: usize) -> Self {
        let mut keys = [[0u8; 16]; 15];
        keys[0].copy_from_slice(&key[..16]);
        if nk == 8 {
            keys[1].copy_from_slice(&key[16..32]);
        }
        let mut rcon = 1u8;
        for w in nk..4 * (rounds + 1) {
            let mut word = word_at(&keys, w - 1);
            if w % nk == 0 {
                word.rotate_left(1);
                word = word.map(|byte| SBOX[usize::from(byte)]);
                word[0] ^= rcon;
                rcon = xtime(rcon);
            } else if nk == 8 && w % 8 == 4 {
                word = word.map(|byte| SBOX[usize::from(byte)]);
            }
            let prev = word_at(&keys, w - nk);
            let slot = &mut keys[w / 4][(w % 4) * 4..(w % 4) * 4 + 4];
            for j in 0..4 {
                slot[j] = word[j] ^ prev[j];
            }
        }
        Self { keys, rounds }
    }

    pub(crate) fn encrypt_block(&self, mut state: [u8; 16]) -> [u8; 16] {
        xor(&mut state, &self.keys[0]);
        for round in 1..=self.rounds {
            state = sub_shift(state);
            if round < self.rounds {
                for col in state.as_chunks_mut::<4>().0 {
                    *col = mix_column_word(u32::from_le_bytes(*col)).to_le_bytes();
                }
            }
            xor(&mut state, &self.keys[round]);
        }
        state
    }

    #[cfg(any(test, feature = "viewer"))]
    pub(crate) fn decrypt_block(&self, mut state: [u8; 16]) -> [u8; 16] {
        xor(&mut state, &self.keys[self.rounds]);
        for round in (0..self.rounds).rev() {
            state = inv_sub_shift(state);
            xor(&mut state, &self.keys[round]);
            if round > 0 {
                for col in state.as_chunks_mut::<4>().0 {
                    let word = u32::from_le_bytes(*col);
                    let pre = word ^ xtime4(xtime4(word ^ word.rotate_right(16)));
                    *col = mix_column_word(pre).to_le_bytes();
                }
            }
        }
        state
    }

    pub(crate) fn encrypt_cbc(&self, bytes: &mut [u8], mut iv: [u8; 16]) {
        for block in bytes.as_chunks_mut::<16>().0 {
            xor(block, &iv);
            *block = self.encrypt_block(*block);
            iv = *block;
        }
    }

    #[cfg(any(test, feature = "viewer"))]
    pub(crate) fn decrypt_cbc(&self, bytes: &mut [u8], mut iv: [u8; 16]) {
        for block in bytes.as_chunks_mut::<16>().0 {
            let previous = *block;
            *block = self.decrypt_block(*block);
            xor(block, &iv);
            iv = previous;
        }
    }
}

#[inline]
fn word_at(keys: &[[u8; 16]; 15], index: usize) -> [u8; 4] {
    let base = (index % 4) * 4;
    let round = &keys[index / 4];
    [
        round[base],
        round[base + 1],
        round[base + 2],
        round[base + 3],
    ]
}

#[inline]
fn xtime(byte: u8) -> u8 {
    (byte << 1) ^ ((byte >> 7) * 0x1b)
}

#[inline]
fn xtime4(word: u32) -> u32 {
    ((word & 0x7f7f_7f7f) << 1) ^ (((word & 0x8080_8080) >> 7) * 0x1b)
}

#[inline]
fn mix_column_word(word: u32) -> u32 {
    let r1 = word.rotate_right(8);
    let r2 = word.rotate_right(16);
    let r3 = word.rotate_right(24);
    xtime4(word ^ r1) ^ r1 ^ r2 ^ r3
}

pub(crate) fn xor(bytes: &mut [u8; 16], mask: &[u8; 16]) {
    for (byte, key) in bytes.iter_mut().zip(mask) {
        *byte ^= key;
    }
}

#[inline]
fn sub_shift(s: [u8; 16]) -> [u8; 16] {
    [
        SBOX[usize::from(s[0])],
        SBOX[usize::from(s[5])],
        SBOX[usize::from(s[10])],
        SBOX[usize::from(s[15])],
        SBOX[usize::from(s[4])],
        SBOX[usize::from(s[9])],
        SBOX[usize::from(s[14])],
        SBOX[usize::from(s[3])],
        SBOX[usize::from(s[8])],
        SBOX[usize::from(s[13])],
        SBOX[usize::from(s[2])],
        SBOX[usize::from(s[7])],
        SBOX[usize::from(s[12])],
        SBOX[usize::from(s[1])],
        SBOX[usize::from(s[6])],
        SBOX[usize::from(s[11])],
    ]
}

#[cfg(any(test, feature = "viewer"))]
#[inline]
fn inv_sub_shift(s: [u8; 16]) -> [u8; 16] {
    [
        INVERSE_SBOX[usize::from(s[0])],
        INVERSE_SBOX[usize::from(s[13])],
        INVERSE_SBOX[usize::from(s[10])],
        INVERSE_SBOX[usize::from(s[7])],
        INVERSE_SBOX[usize::from(s[4])],
        INVERSE_SBOX[usize::from(s[1])],
        INVERSE_SBOX[usize::from(s[14])],
        INVERSE_SBOX[usize::from(s[11])],
        INVERSE_SBOX[usize::from(s[8])],
        INVERSE_SBOX[usize::from(s[5])],
        INVERSE_SBOX[usize::from(s[2])],
        INVERSE_SBOX[usize::from(s[15])],
        INVERSE_SBOX[usize::from(s[12])],
        INVERSE_SBOX[usize::from(s[9])],
        INVERSE_SBOX[usize::from(s[6])],
        INVERSE_SBOX[usize::from(s[3])],
    ]
}
