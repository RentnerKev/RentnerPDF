use std::hash::Hasher;

#[cfg(test)]
mod tests;

/// Streaming SipHash-1-3 with a 128-bit result for PDF objects and cache keys.
pub struct SipHasher13 {
    state: State,
    // The pending bytes occupy the lowest bits in little-endian order.
    tail: u64,
    // The final word carries the input length modulo 256.
    length: u8,
}

impl SipHasher13 {
    /// Creates a hasher with the fixed zero keys used for document identity.
    #[inline]
    pub fn new() -> Self {
        Self::with_keys(0, 0)
    }

    fn with_keys(key0: u64, key1: u64) -> Self {
        Self {
            state: State {
                v0: 0x736f_6d65_7073_6575 ^ key0,
                v1: 0x646f_7261_6e64_6f6d ^ key1 ^ 0xee,
                v2: 0x6c79_6765_6e65_7261 ^ key0,
                v3: 0x7465_6462_7974_6573 ^ key1,
            },
            tail: 0,
            length: 0,
        }
    }

    /// Returns both result words packed in the existing SipHash-128 word order.
    #[inline]
    pub fn finish128(&self) -> u128 {
        let (low, high) = self.finish_words();
        u128::from(low.to_le()) | (u128::from(high.to_le()) << 64)
    }

    #[inline]
    fn write_word(&mut self, word: u64, bytes: u8) {
        let pending = self.length % 8;
        self.length = self.length.wrapping_add(bytes);
        self.tail |= word << (pending * 8);

        let free = 8 - pending;
        if bytes >= free {
            self.state.compress(self.tail);
            self.tail = if bytes == free {
                0
            } else {
                word >> (free * 8)
            };
        }
    }

    #[inline]
    fn finish_words(&self) -> (u64, u64) {
        let mut state = self.state;
        state.compress(self.tail | (u64::from(self.length) << 56));

        state.v2 ^= 0xee;
        let low = state.finalize_word();
        state.v1 ^= 0xdd;
        let high = state.finalize_word();
        (low, high)
    }
}

impl Default for SipHasher13 {
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher for SipHasher13 {
    #[inline]
    fn finish(&self) -> u64 {
        self.finish_words().1
    }

    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        let pending = usize::from(self.length % 8);
        self.length = self.length.wrapping_add(bytes.len() as u8);

        if pending != 0 {
            let count = bytes.len().min(8 - pending);
            self.tail |= tail_word(&bytes[..count]) << (pending * 8);
            if pending + count < 8 {
                return;
            }
            self.state.compress(self.tail);
            bytes = &bytes[count..];
        }

        let (words, tail) = bytes.as_chunks::<8>();
        for &word in words {
            self.state.compress(u64::from_le_bytes(word));
        }
        self.tail = tail_word(tail);
    }

    // Hash integer inputs as native-endian bytes, like the standard Hasher methods.
    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.write_word(u64::from(value), 1);
    }

    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.write_word(u64::from(value.to_le()), 2);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.write_word(u64::from(value.to_le()), 4);
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.write_word(value.to_le(), 8);
    }

    #[inline]
    fn write_u128(&mut self, value: u128) {
        let bytes = value.to_ne_bytes();
        let (words, _) = bytes.as_chunks::<8>();
        for &word in words {
            self.write_word(u64::from_le_bytes(word), 8);
        }
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.write_word(value.to_le() as u64, std::mem::size_of::<usize>() as u8);
    }
}

#[inline]
fn tail_word(mut bytes: &[u8]) -> u64 {
    let mut word = 0;
    let mut shift = 0;
    if let Some((head, rest)) = bytes.split_first_chunk::<4>() {
        word = u64::from(u32::from_le_bytes(*head));
        bytes = rest;
        shift = 32;
    }
    if let Some((head, rest)) = bytes.split_first_chunk::<2>() {
        word |= u64::from(u16::from_le_bytes(*head)) << shift;
        bytes = rest;
        shift += 16;
    }
    if let Some(&byte) = bytes.first() {
        word |= u64::from(byte) << shift;
    }
    word
}

#[derive(Clone, Copy)]
struct State {
    v0: u64,
    v1: u64,
    v2: u64,
    v3: u64,
}

impl State {
    #[inline]
    fn compress(&mut self, word: u64) {
        self.v3 ^= word;
        self.round();
        self.v0 ^= word;
    }

    #[inline]
    fn finalize_word(&mut self) -> u64 {
        for _ in 0..3 {
            self.round();
        }
        self.v0 ^ self.v1 ^ self.v2 ^ self.v3
    }

    #[inline]
    fn round(&mut self) {
        self.v0 = self.v0.wrapping_add(self.v1);
        self.v2 = self.v2.wrapping_add(self.v3);
        self.v1 = self.v1.rotate_left(13) ^ self.v0;
        self.v3 = self.v3.rotate_left(16) ^ self.v2;
        self.v0 = self.v0.rotate_left(32);
        self.v2 = self.v2.wrapping_add(self.v1);
        self.v0 = self.v0.wrapping_add(self.v3);
        self.v1 = self.v1.rotate_left(17) ^ self.v2;
        self.v3 = self.v3.rotate_left(21) ^ self.v0;
        self.v2 = self.v2.rotate_left(32);
    }
}
