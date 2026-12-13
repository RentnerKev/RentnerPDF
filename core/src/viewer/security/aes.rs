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

const fn invert(table: [u8; 256]) -> [u8; 256] {
    let mut inverse = [0; 256];
    let mut i = 0;
    while i < 256 {
        inverse[table[i] as usize] = i as u8;
        i += 1;
    }
    inverse
}

const fn products(factor: u8) -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = multiply(i as u8, factor);
        i += 1;
    }
    table
}

const SBOX: [u8; 256] = substitution();
const INVERSE_SBOX: [u8; 256] = invert(SBOX);
const DOUBLE: [u8; 256] = products(2);
const BY_9: [u8; 256] = products(9);
const BY_11: [u8; 256] = products(11);
const BY_13: [u8; 256] = products(13);
const BY_14: [u8; 256] = products(14);

pub(super) struct Aes {
    keys: [[u8; 16]; 15],
    rounds: usize,
}

impl Aes {
    pub(super) fn new(key: &[u8]) -> Option<Self> {
        let rounds = match key.len() {
            16 => 10,
            32 => 14,
            _ => return None,
        };
        let mut schedule = [0; 240];
        schedule[..key.len()].copy_from_slice(key);
        let mut rcon = 1u8;
        for i in (key.len()..16 * (rounds + 1)).step_by(4) {
            let mut word: [u8; 4] = schedule[i - 4..i].try_into().ok()?;
            if i.is_multiple_of(key.len()) {
                word.rotate_left(1);
                word = word.map(|byte| SBOX[usize::from(byte)]);
                word[0] ^= rcon;
                rcon = DOUBLE[usize::from(rcon)];
            } else if key.len() == 32 && i % 32 == 16 {
                word = word.map(|byte| SBOX[usize::from(byte)]);
            }
            for (j, byte) in word.into_iter().enumerate() {
                schedule[i + j] = byte ^ schedule[i + j - key.len()];
            }
        }
        let mut keys = [[0; 16]; 15];
        for (round, bytes) in keys.iter_mut().zip(schedule.as_chunks::<16>().0) {
            *round = *bytes;
        }
        Some(Self { keys, rounds })
    }

    fn encrypt_block(&self, mut state: [u8; 16]) -> [u8; 16] {
        xor(&mut state, &self.keys[0]);
        for round in 1..=self.rounds {
            state = substitute_and_shift(state, false);
            if round < self.rounds {
                for col in state.as_chunks_mut::<4>().0 {
                    let [a, b, c, d] = *col;
                    let total = a ^ b ^ c ^ d;
                    *col = [
                        a ^ total ^ DOUBLE[usize::from(a ^ b)],
                        b ^ total ^ DOUBLE[usize::from(b ^ c)],
                        c ^ total ^ DOUBLE[usize::from(c ^ d)],
                        d ^ total ^ DOUBLE[usize::from(d ^ a)],
                    ];
                }
            }
            xor(&mut state, &self.keys[round]);
        }
        state
    }

    pub(super) fn decrypt_block(&self, mut state: [u8; 16]) -> [u8; 16] {
        xor(&mut state, &self.keys[self.rounds]);
        for round in (0..self.rounds).rev() {
            state = substitute_and_shift(state, true);
            xor(&mut state, &self.keys[round]);
            if round > 0 {
                for col in state.as_chunks_mut::<4>().0 {
                    let [a, b, c, d] = col.map(usize::from);
                    *col = [
                        BY_14[a] ^ BY_11[b] ^ BY_13[c] ^ BY_9[d],
                        BY_9[a] ^ BY_14[b] ^ BY_11[c] ^ BY_13[d],
                        BY_13[a] ^ BY_9[b] ^ BY_14[c] ^ BY_11[d],
                        BY_11[a] ^ BY_13[b] ^ BY_9[c] ^ BY_14[d],
                    ];
                }
            }
        }
        state
    }

    pub(super) fn encrypt_cbc(&self, bytes: &mut [u8], mut iv: [u8; 16]) {
        for block in bytes.as_chunks_mut::<16>().0 {
            xor(block, &iv);
            *block = self.encrypt_block(*block);
            iv = *block;
        }
    }

    pub(super) fn decrypt_cbc(&self, bytes: &mut [u8], mut iv: [u8; 16]) {
        for block in bytes.as_chunks_mut::<16>().0 {
            let previous = *block;
            *block = self.decrypt_block(*block);
            xor(block, &iv);
            iv = previous;
        }
    }
}

fn xor(bytes: &mut [u8; 16], mask: &[u8; 16]) {
    for (byte, key) in bytes.iter_mut().zip(mask) {
        *byte ^= key;
    }
}

fn substitute_and_shift(input: [u8; 16], inverse: bool) -> [u8; 16] {
    let table = if inverse { &INVERSE_SBOX } else { &SBOX };
    std::array::from_fn(|i| {
        let row = i % 4;
        let col = i / 4;
        let shift = if inverse { 4 - row } else { row };
        table[usize::from(input[4 * ((col + shift) % 4) + row])]
    })
}
