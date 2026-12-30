//! Random bytes from one seed of the host: AES-256 in counter mode (SP
//! 800-38A). The engine itself has no source of randomness.

use super::aes::Aes;
use super::wipe;

pub(crate) struct Keystream {
    aes: Aes,
    counter: u128,
}

impl Keystream {
    /// The stream of `seed`, which must be random and used for one file only.
    pub(crate) fn new(seed: &[u8; 32]) -> Self {
        Self {
            aes: Aes::aes256(seed),
            counter: 0,
        }
    }

    pub(crate) fn block(&mut self) -> [u8; 16] {
        let block = self.aes.encrypt_block(self.counter.to_be_bytes());
        self.counter = self.counter.wrapping_add(1);
        block
    }

    /// The next bytes. The rest of the last block is dropped.
    pub(crate) fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut bytes = [0; N];
        for chunk in bytes.chunks_mut(16) {
            let mut block = self.block();
            chunk.copy_from_slice(&block[..chunk.len()]);
            wipe(&mut block);
        }
        bytes
    }
}
