//! VP8 residual tokens, dequantization, and inverse transforms (§13–14).

use super::bool_decoder::BoolDecoder;
use super::tables::{AC_QUANT, COEFFICIENT_PROBS, DC_QUANT, UPDATE_PROBS};

const COEFFICIENT_TREE: [i8; 22] = [
    -11, 2, 0, 4, -1, 6, 8, 12, -2, 10, -3, -4, 14, 16, -5, -6, 18, 20, -7, -8, -9, -10,
];
const BAND: [usize; 16] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7];
const ZIGZAG: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
const CATEGORIES: [(i32, &[u8]); 6] = [
    (5, &[159]),
    (7, &[165, 145]),
    (11, &[173, 148, 140]),
    (19, &[176, 155, 140, 135]),
    (35, &[180, 157, 141, 134, 130]),
    (67, &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129]),
];

pub(super) struct Coefficients([[[[u8; 11]; 3]; 8]; 4]);

#[derive(Clone, Copy)]
pub(super) enum Kind {
    YWithWalsh = 0,
    Walsh = 1,
    Chroma = 2,
    Y = 3,
}

pub(super) type Block = [i32; 16];

#[derive(Default)]
pub(super) struct Context {
    pub(super) y: [bool; 4],
    pub(super) u: [bool; 2],
    pub(super) v: [bool; 2],
    pub(super) walsh: bool,
}

pub(super) struct Quantization {
    pub(super) y: [i32; 2],
    pub(super) walsh: [i32; 2],
    pub(super) chroma: [i32; 2],
}

impl Quantization {
    pub(super) fn new(index: i32, [y_dc, walsh_dc, walsh_ac, uv_dc, uv_ac]: [i32; 5]) -> Self {
        let dc = |delta: i32| DC_QUANT[(index + delta).clamp(0, 127) as usize];
        let ac = |delta: i32| AC_QUANT[(index + delta).clamp(0, 127) as usize];
        Self {
            y: [dc(y_dc), ac(0)],
            walsh: [2 * dc(walsh_dc), (ac(walsh_ac) * 155 / 100).max(8)],
            chroma: [dc(uv_dc).min(132), ac(uv_ac)],
        }
    }
}

impl Coefficients {
    pub(super) fn read(bits: &mut BoolDecoder<'_>) -> Self {
        let mut probabilities = COEFFICIENT_PROBS;
        for (prob, update) in probabilities
            .iter_mut()
            .flatten()
            .flatten()
            .flatten()
            .zip(UPDATE_PROBS.into_iter().flatten().flatten().flatten())
        {
            if bits.bit(update) {
                *prob = bits.literal(8);
            }
        }
        Self(probabilities)
    }

    pub(super) fn block(
        &self,
        bits: &mut BoolDecoder<'_>,
        kind: Kind,
        quantization: [i32; 2],
        above: &mut bool,
        left: &mut bool,
        block: &mut Block,
    ) {
        let first = usize::from(matches!(kind, Kind::YWithWalsh));
        let mut context = usize::from(*above) + usize::from(*left);
        let mut after_zero = false;
        let mut nonzero = false;
        for (position, &index) in ZIGZAG.iter().enumerate().skip(first) {
            let probabilities = &self.0[kind as usize][BAND[position]][context];
            let token = bits.symbol(
                &COEFFICIENT_TREE,
                probabilities,
                usize::from(after_zero) * 2,
            );
            if token == 11 {
                break;
            }
            after_zero = token == 0;
            context = token.min(2);
            if after_zero {
                continue;
            }

            let mut magnitude = token as i32;
            if let Some(&(base, extra)) = token.checked_sub(5).and_then(|cat| CATEGORIES.get(cat)) {
                magnitude = base
                    + extra
                        .iter()
                        .fold(0, |n, &prob| (n << 1) | i32::from(bits.bit(prob)));
            }
            if bits.flag() {
                magnitude = -magnitude;
            }
            block[index] = i32::from((magnitude * quantization[usize::from(position != 0)]) as i16);
            nonzero = true;
        }
        *above = nonzero;
        *left = nonzero;
    }
}

pub(super) fn inverse_walsh(block: &mut Block) {
    inverse(
        block,
        |[a, b, c, d]| [a + d + b + c, a - d + b - c, a + d - b - c, a - d - b + c],
        3,
    );
}

pub(super) fn inverse_dct(block: &mut Block) {
    if block[1..].iter().all(|&value| value == 0) {
        let dc = (block[0] + 4) >> 3;
        block.fill(dc);
        return;
    }
    inverse(
        block,
        |[a, b, c, d]| {
            let sine = |n: i32| ((i64::from(n) * 35_468) >> 16) as i32;
            let cosine = |n: i32| n + ((i64::from(n) * 20_091) >> 16) as i32;
            let diagonal = cosine(b) + sine(d);
            let antidiagonal = sine(b) - cosine(d);
            [
                a + c + diagonal,
                a - c + antidiagonal,
                a - c - antidiagonal,
                a + c - diagonal,
            ]
        },
        4,
    );
}

fn inverse(block: &mut Block, pass: impl Fn([i32; 4]) -> [i32; 4], rounding: i32) {
    for column in 0..4 {
        let transformed = pass(std::array::from_fn(|row| block[row * 4 + column]));
        for (row, value) in transformed.into_iter().enumerate() {
            block[row * 4 + column] = value;
        }
    }
    for row in block.as_chunks_mut::<4>().0 {
        *row = pass(*row).map(|value| (value + rounding) >> 3);
    }
}
