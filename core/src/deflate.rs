//! The zlib writer and bounded DEFLATE reader shared by the engine and its PDF writers.
#![deny(
    unused_must_use,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

mod encode;
mod inflate;

pub(crate) use inflate::huffman::Huffman;
pub(crate) use inflate::{Bits, Invalid};

pub use encode::ZlibEncoder;
pub use encode::zlib as encode_zlib;
pub use inflate::{InflateError, raw as inflate_raw};
pub use inflate::{pdf as inflate_pdf, pdf_compat as inflate_pdf_compat, zlib as inflate_zlib};

const WINDOW: usize = 32 * 1024;

// Base length and extra bits for symbols 257 through 285.
#[rustfmt::skip]
const LENGTHS: [(u16, u8); 29] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0),
    (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2),
    (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4),
    (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
];

// Base distance and extra bits for symbols 0 through 29.
#[rustfmt::skip]
const DISTANCES: [(u16, u8); 30] = [
    (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2),
    (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6),
    (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9),
    (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11),
    (8193, 12), (12289, 12), (16385, 13), (24577, 13),
];

const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

// The longest literal/length or distance code.
const MAX_CODE_BITS: u8 = 15;

// Code lengths of the fixed Huffman codes for symbols 0 through 287.
const FIXED_LITERAL_LENGTHS: [u8; 288] = {
    let mut lengths = [8; 288];
    let mut symbol = 144;
    while symbol < 256 {
        lengths[symbol] = 9;
        symbol += 1;
    }
    while symbol < 280 {
        lengths[symbol] = 7;
        symbol += 1;
    }
    lengths
};

// Code lengths of the fixed Huffman codes for distance symbols 0 through 31.
const FIXED_DISTANCE_LENGTHS: [u8; 32] = [5; 32];

struct Adler32 {
    a: u32,
    b: u32,
}

impl Adler32 {
    fn new() -> Self {
        Self { a: 1, b: 0 }
    }

    fn update(&mut self, bytes: &[u8]) {
        const MODULUS: u32 = 65_521;
        const WEIGHTS: [u16; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
        // The worst-case sum for 5,552 bytes fits in u32 before reduction.
        for chunk in bytes.chunks(5_552) {
            let (groups, tail) = chunk.as_chunks::<16>();
            for group in groups {
                let values = group.map(u16::from);
                // Both sums fit in 16 bits, including 255 * (16 + ... + 1).
                let sum: u16 = values.iter().sum();
                let weighted: u16 = values
                    .iter()
                    .zip(WEIGHTS)
                    .map(|(&byte, weight)| byte * weight)
                    .sum();
                self.b += 16 * self.a + u32::from(weighted);
                self.a += u32::from(sum);
            }
            for &byte in tail {
                self.a += u32::from(byte);
                self.b += self.a;
            }
            self.a %= MODULUS;
            self.b %= MODULUS;
        }
    }

    fn checksum(&self) -> u32 {
        self.b << 16 | self.a
    }
}
