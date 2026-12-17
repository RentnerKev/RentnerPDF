//! The MQ encoder of T.88 Annex E, for tests that code their own data.

use super::{ArithmeticDecoderContext, QE_TABLE};

/// Encodes bits that an [`ArithmeticDecoder`](super::ArithmeticDecoder) reads back with the
/// same contexts.
pub(crate) struct ArithmeticEncoder {
    /// The coded bytes after a placeholder for the byte before the first one.
    bytes: Vec<u8>,
    c: u32,
    a: u32,
    shift_count: u32,
}

impl ArithmeticEncoder {
    // INITENC.
    pub(crate) fn new() -> Self {
        Self {
            bytes: vec![0],
            c: 0,
            a: 0x8000,
            shift_count: 12,
        }
    }

    // ENCODE.
    pub(crate) fn encode(&mut self, context: &mut ArithmeticDecoderContext, bit: bool) {
        let entry = &QE_TABLE[context.index() as usize];
        let more_probable = u32::from(bit) == context.mps();
        self.a -= entry.qe;

        if more_probable && self.a & 0x8000 != 0 {
            self.c += entry.qe;
            return;
        }
        // The smaller interval always belongs to the less probable symbol.
        if more_probable == (self.a < entry.qe) {
            self.a = entry.qe;
        } else {
            self.c += entry.qe;
        }
        if more_probable {
            context.set_index(entry.nmps);
        } else {
            context.xor_mps(u32::from(entry.switch));
            context.set_index(entry.nlps);
        }

        while self.a & 0x8000 == 0 {
            self.a <<= 1;
            self.c <<= 1;
            self.shift_count -= 1;
            if self.shift_count == 0 {
                self.write_byte();
            }
        }
    }

    // BYTEOUT.
    fn write_byte(&mut self) {
        let end = self.bytes.len() - 1;
        let last = &mut self.bytes[end];
        if *last != 0xFF && self.c >= 0x800_0000 {
            *last += 1;
            self.c &= 0x7FF_FFFF;
        }
        if *last == 0xFF {
            self.bytes.push((self.c >> 20) as u8);
            self.c &= 0xF_FFFF;
            self.shift_count = 7;
        } else {
            self.bytes.push((self.c >> 19) as u8);
            self.c &= 0x7_FFFF;
            self.shift_count = 8;
        }
    }

    // FLUSH, with the end marker.
    pub(crate) fn finish(mut self) -> Vec<u8> {
        let limit = self.c + self.a;
        self.c |= 0xFFFF;
        if self.c >= limit {
            self.c -= 0x8000;
        }
        for _ in 0..2 {
            self.c <<= self.shift_count;
            self.write_byte();
        }
        if self.bytes.last() != Some(&0xFF) {
            self.bytes.push(0xFF);
        }
        self.bytes.push(0xAC);
        self.bytes.split_off(1)
    }
}
