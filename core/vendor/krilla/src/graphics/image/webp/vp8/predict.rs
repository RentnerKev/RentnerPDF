//! VP8 luma and chroma intra prediction (§11–12).

use super::bool_decoder::BoolDecoder;
use super::coefficients::Block;
use super::tables::SUBBLOCK_PROBS;
use super::{clamp, Plane};

const LUMA_TREE: [i8; 8] = [-4, 2, 4, 6, 0, -1, -2, -3];
const CHROMA_TREE: [i8; 6] = [0, 2, -1, 4, -2, -3];
const SUBBLOCK_TREE: [i8; 18] = [
    0, 2, -1, 4, -2, 6, 8, 12, -3, 10, -5, -6, -4, 14, -7, 16, -8, -9,
];
const SUBBLOCK_EQUIVALENT: [usize; 4] = [0, 2, 3, 1];

pub(super) struct Modes {
    luma: usize,
    chroma: usize,
    subblocks: [usize; 16],
}

impl Modes {
    pub(super) fn read(
        bits: &mut BoolDecoder<'_>,
        above: &mut [usize; 4],
        left: &mut [usize; 4],
    ) -> Self {
        let luma = bits.symbol(&LUMA_TREE, &[145, 156, 163, 128], 0);
        let mut subblocks = [0; 16];
        if luma == 4 {
            for (row, left_mode) in subblocks.as_chunks_mut::<4>().0.iter_mut().zip(left) {
                for (mode, top_mode) in row.iter_mut().zip(above.iter_mut()) {
                    *mode = bits.symbol(&SUBBLOCK_TREE, &SUBBLOCK_PROBS[*top_mode][*left_mode], 0);
                    *top_mode = *mode;
                    *left_mode = *mode;
                }
            }
        } else {
            above.fill(SUBBLOCK_EQUIVALENT[luma]);
            left.fill(SUBBLOCK_EQUIVALENT[luma]);
        }
        let chroma = bits.symbol(&CHROMA_TREE, &[142, 114, 183], 0);
        Self {
            luma,
            chroma,
            subblocks,
        }
    }

    pub(super) fn uses_subblocks(&self) -> bool {
        self.luma == 4
    }

    pub(super) fn reconstruct(
        &self,
        x: usize,
        y: usize,
        planes: [&mut Plane; 3],
        residual: &[Block; 24],
    ) {
        let [luma, u, v] = planes;
        if self.uses_subblocks() {
            for (i, &mode) in self.subblocks.iter().enumerate() {
                let x = 16 * x + 4 * (i % 4);
                let y = 16 * y + 4 * (i / 4);
                predict4(luma, x, y, mode);
                add(luma, x, y, &residual[i]);
            }
        } else {
            predict::<16>(luma, 16 * x, 16 * y, self.luma);
            for (i, block) in residual[..16].iter().enumerate() {
                add(luma, 16 * x + 4 * (i % 4), 16 * y + 4 * (i / 4), block);
            }
        }
        for (plane, blocks) in [(u, &residual[16..20]), (v, &residual[20..24])] {
            predict::<8>(plane, 8 * x, 8 * y, self.chroma);
            for (i, block) in blocks.iter().enumerate() {
                add(plane, 8 * x + 4 * (i % 2), 8 * y + 4 * (i / 2), block);
            }
        }
    }
}

fn add(plane: &mut Plane, x: usize, y: usize, block: &Block) {
    for (row, diffs) in block.as_chunks::<4>().0.iter().enumerate() {
        let dest = (y + row) * plane.stride + x;
        for (pixel, &diff) in plane.pixels[dest..dest + 4].iter_mut().zip(diffs) {
            *pixel = clamp(i32::from(*pixel) + diff);
        }
    }
}

fn corner(plane: &Plane, x: usize, y: usize) -> i32 {
    if y == 0 {
        127
    } else if x == 0 {
        129
    } else {
        i32::from(plane.get(x - 1, y - 1))
    }
}

fn predict<const SIZE: usize>(plane: &mut Plane, x: usize, y: usize, mode: usize) {
    let above: [i32; SIZE] = if y != 0 {
        std::array::from_fn(|i| i32::from(plane.get(x + i, y - 1)))
    } else {
        [127; SIZE]
    };
    let left: [i32; SIZE] = if x != 0 {
        std::array::from_fn(|i| i32::from(plane.get(x - 1, y + i)))
    } else {
        [129; SIZE]
    };
    let corner = corner(plane, x, y);
    let count = (usize::from(x != 0) + usize::from(y != 0)) * SIZE;
    let dc = if count == 0 {
        128
    } else {
        let sums = i32::from(x != 0) * left.iter().sum::<i32>()
            + i32::from(y != 0) * above.iter().sum::<i32>();
        (sums + count as i32 / 2) / count as i32
    };
    for (row, &left) in left.iter().enumerate() {
        let start = (y + row) * plane.stride + x;
        for (pixel, &top) in plane.pixels[start..start + SIZE].iter_mut().zip(&above) {
            *pixel = clamp(match mode {
                0 => dc,
                1 => top,
                2 => left,
                _ => left + top - corner,
            });
        }
    }
}

fn predict4(plane: &mut Plane, x: usize, y: usize, mode: usize) {
    let upper_left = corner(plane, x, y);
    let mut above = [upper_left, 127, 127, 127, 127, 127, 127, 127, 127, 127];
    if y != 0 {
        for (col, value) in above[1..5].iter_mut().enumerate() {
            *value = i32::from(plane.get(x + col, y - 1));
        }
    }
    // A subblock at the right edge of a macroblock borrows its extra
    // above-right pixels from the row above the entire macroblock.
    let top = if x % 16 == 12 { y / 16 * 16 } else { y };
    if top != 0 {
        for (col, value) in above[5..9].iter_mut().enumerate() {
            *value = i32::from(plane.get((x + 4 + col).min(plane.stride - 1), top - 1));
        }
    }
    above[9] = above[8];
    let mut left = [upper_left, 129, 129, 129, 129, 129];
    if x != 0 {
        for (row, value) in left[1..5].iter_mut().enumerate() {
            *value = i32::from(plane.get(x - 1, y + row));
        }
    }
    left[5] = left[4];
    let dc = (above[1..5].iter().sum::<i32>() + left[1..5].iter().sum::<i32>() + 4) >> 3;
    let around = [
        left[4], left[3], left[2], left[1], upper_left, above[1], above[2], above[3], above[4],
    ];
    for row in 0..4 {
        let start = (y + row) * plane.stride + x;
        for (col, pixel) in plane.pixels[start..start + 4].iter_mut().enumerate() {
            let prediction = match mode {
                0 => dc,
                1 => left[row + 1] + above[col + 1] - upper_left,
                2 => smooth(&above, col + 1),
                3 => smooth(&left, row + 1),
                4 => smooth(&above, row + col + 2),
                5 => smooth(&around, 4 + col - row),
                6 => diagonal(&around, 2 * col as i32 - row as i32),
                7 if col == 3 && row >= 2 => smooth(&above, row + 4),
                7 if row % 2 == 0 => average(&above, 1 + col + row / 2),
                7 => smooth(&above, 2 + col + row / 2),
                8 => {
                    let step = col as i32 - 2 * row as i32;
                    if step <= 0 && step % 2 == 0 {
                        average(&around, (3 + step / 2) as usize)
                    } else if step <= 1 {
                        smooth(&around, (4 + (step - 1) / 2) as usize)
                    } else {
                        smooth(&around, (3 + step) as usize)
                    }
                }
                _ => {
                    let step = 2 * row + col;
                    match step {
                        0 | 2 | 4 => average(&left, 1 + step / 2),
                        1 | 3 | 5 => smooth(&left, 2 + step / 2),
                        _ => left[4],
                    }
                }
            };
            *pixel = clamp(prediction);
        }
    }
}

/// Half-pixel and whole-pixel locations around the top-left corner.
fn diagonal(edge: &[i32], coordinate: i32) -> i32 {
    if coordinate >= 0 && coordinate % 2 == 0 {
        average(edge, 4 + coordinate as usize / 2)
    } else if coordinate >= -1 {
        smooth(edge, (4 + (coordinate + 1) / 2) as usize)
    } else {
        smooth(edge, (5 + coordinate) as usize)
    }
}

fn average(edge: &[i32], start: usize) -> i32 {
    (edge[start] + edge[start + 1] + 1) >> 1
}

fn smooth(edge: &[i32], center: usize) -> i32 {
    (edge[center - 1] + 2 * edge[center] + edge[center + 1] + 2) >> 2
}
