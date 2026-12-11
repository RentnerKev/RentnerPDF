use super::{Block, Component, Quantization, grow};

#[derive(Default)]
pub(super) struct Plane {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) data: Vec<u8>,
}

impl Plane {
    pub(super) fn write_block(
        &mut self,
        block_x: usize,
        block_y: usize,
        block: &Block,
        quant: &Quantization,
    ) -> Option<()> {
        let x = block_x * 8;
        let y = block_y * 8;
        let columns = self.width.saturating_sub(x).min(8);
        let rows = self.height.saturating_sub(y).min(8);
        if columns == 0 || rows == 0 {
            return Some(());
        }
        let limit = self.width.checked_mul(self.height)?;
        let end = (y + rows - 1) * self.width + x + columns;
        grow(&mut self.data, end, limit, 0)?;

        let output = inverse_dct(block, quant);
        for (dy, samples) in output.iter().take(rows).enumerate() {
            let at = (y + dy) * self.width + x;
            self.data[at..at + columns].copy_from_slice(&samples[..columns]);
        }
        Some(())
    }
}

fn inverse_dct(block: &Block, quant: &Quantization) -> [[u8; 8]; 8] {
    if block[1..].iter().all(|&coefficient| coefficient == 0) {
        let level = f32::from(block[0]) * f32::from(quant[0]) * 0.125;
        return [[sample(level); 8]; 8];
    }
    let mut frequency = [[0.0; 8]; 8];
    let flat = frequency.as_flattened_mut();
    for (out, (&coefficient, &scale)) in flat.iter_mut().zip(block.iter().zip(quant)) {
        *out = f32::from(coefficient) * f32::from(scale);
    }
    let vertical = inverse_axis(&frequency);
    let transposed = core::array::from_fn(|x| core::array::from_fn(|y| vertical[y][x]));
    let horizontal = inverse_axis(&transposed);
    core::array::from_fn(|y| core::array::from_fn(|x| sample(horizontal[x][y])))
}

// One axis of Annex A's inverse DCT. Each output pair shares its even
// frequencies and has opposite odd-frequency contributions. Processing the
// eight columns together also keeps the arithmetic contiguous for SIMD.
fn inverse_axis(input: &[[f32; 8]; 8]) -> [[f32; 8]; 8] {
    const C1: f32 = 0.490_392_63;
    const C2: f32 = 0.461_939_75;
    const C3: f32 = 0.415_734_8;
    const C4: f32 = core::f32::consts::FRAC_1_SQRT_2 * 0.5;
    const C5: f32 = 0.277_785_12;
    const C6: f32 = 0.191_341_71;
    const C7: f32 = 0.097_545_16;
    let [a, b, c, d, e, f, g, h] = input;
    let mut output = [[0.0; 8]; 8];
    for column in 0..8 {
        let even_sum = (a[column] + e[column]) * C4;
        let even_difference = (a[column] - e[column]) * C4;
        let cos_sum = c[column] * C2 + g[column] * C6;
        let cos_difference = c[column] * C6 - g[column] * C2;
        let e0 = even_sum + cos_sum;
        let e1 = even_difference + cos_difference;
        let e2 = even_difference - cos_difference;
        let e3 = even_sum - cos_sum;

        let o0 = b[column] * C1 + d[column] * C3 + f[column] * C5 + h[column] * C7;
        let o1 = b[column] * C3 - d[column] * C7 - f[column] * C1 - h[column] * C5;
        let o2 = b[column] * C5 - d[column] * C1 + f[column] * C7 + h[column] * C3;
        let o3 = b[column] * C7 - d[column] * C5 + f[column] * C3 - h[column] * C1;
        output[0][column] = e0 + o0;
        output[1][column] = e1 + o1;
        output[2][column] = e2 + o2;
        output[3][column] = e3 + o3;
        output[4][column] = e3 - o3;
        output[5][column] = e2 - o2;
        output[6][column] = e1 - o1;
        output[7][column] = e0 - o0;
    }
    output
}

fn sample(value: f32) -> u8 {
    // Restore the 128-level shift and round, then saturate to sample range.
    (value + 128.5) as u8
}

#[derive(Clone, Copy)]
pub(super) enum Transform {
    None,
    YCbCr,
    Ycck,
}

fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let y = (i32::from(y) << 16) + (1 << 15);
    let cb = i32::from(cb) - 128;
    let cr = i32::from(cr) - 128;
    let clamp = |value: i32| (value >> 16).clamp(0, 255) as u8;
    [
        clamp(y + 91_881 * cr),
        clamp(y - 22_554 * cb - 46_802 * cr),
        clamp(y + 116_130 * cb),
    ]
}

#[derive(Clone, Copy)]
struct Position {
    lo: usize,
    hi: usize,
    fraction: u32,
}

impl Position {
    fn centered(index: usize, factor: usize, maximum: usize, length: usize) -> Self {
        // Component and output samples are aligned at their pixel centers.
        let numerator = ((2 * index + 1) * factor) as isize - maximum as isize;
        let divisor = (2 * maximum) as isize;
        let clamp = |index: isize| (index.max(0) as usize).min(length - 1);
        let base = numerator.div_euclid(divisor);
        Self {
            lo: clamp(base),
            hi: clamp(base + 1),
            fraction: (numerator.rem_euclid(divisor) * 256 / divisor) as u32,
        }
    }
}

enum Horizontal {
    Unchanged,
    Double,
    Fractional(Vec<Position>),
}

fn resample_row<'a>(
    plane: &'a Plane,
    y: Position,
    columns: &Horizontal,
    buffer: &'a mut [u8],
) -> &'a [u8] {
    let row = |index| &plane.data[index * plane.width..(index + 1) * plane.width];
    let top = row(y.lo);
    if y.fraction == 0 && matches!(columns, Horizontal::Unchanged) {
        return top;
    }
    let bottom = row(y.hi);
    let high = y.fraction;
    let low = 256 - high;
    match columns {
        Horizontal::Unchanged => {
            for (out, (&a, &b)) in buffer.iter_mut().zip(top.iter().zip(bottom)) {
                *out = ((u32::from(a) * low + u32::from(b) * high + 128) >> 8) as u8;
            }
        }
        Horizontal::Double => {
            let vertical = |a, b| u32::from(a) * low + u32::from(b) * high;
            // Samples between source centers have weights 3/4 and 1/4.
            // Repeat the edge samples beyond the first and last centers.
            buffer[0] = ((vertical(top[0], bottom[0]) + 128) >> 8) as u8;
            let (pairs, edge) = buffer[1..].as_chunks_mut::<2>();
            for (out, (top, bottom)) in pairs.iter_mut().zip(top.windows(2).zip(bottom.windows(2)))
            {
                let a = vertical(top[0], bottom[0]);
                let b = vertical(top[1], bottom[1]);
                *out = [
                    ((3 * a + b + 512) >> 10) as u8,
                    ((a + 3 * b + 512) >> 10) as u8,
                ];
            }
            if let Some(last) = edge.first_mut() {
                let end = plane.width - 1;
                *last = ((vertical(top[end], bottom[end]) + 128) >> 8) as u8;
            }
        }
        Horizontal::Fractional(positions) => {
            for (out, x) in buffer.iter_mut().zip(positions) {
                let a = u32::from(top[x.lo]) * low + u32::from(bottom[x.lo]) * high;
                let b = u32::from(top[x.hi]) * low + u32::from(bottom[x.hi]) * high;
                *out = ((a * (256 - x.fraction) + b * x.fraction + (1 << 15)) >> 16) as u8;
            }
        }
    }
    buffer
}

pub(super) fn interleave(
    width: usize,
    height: usize,
    max_h: usize,
    max_v: usize,
    mut components: Vec<Component>,
    transform: Transform,
) -> Option<Vec<u8>> {
    let count = components.len();
    if count == 1 {
        return Some(components.pop()?.pixels.data);
    }

    let mut column_positions: Vec<Horizontal> = Vec::new();
    for component in &components {
        let columns = if component.h == max_h {
            Horizontal::Unchanged
        } else if component.h * 2 == max_h {
            Horizontal::Double
        } else {
            let mut positions = Vec::new();
            positions.try_reserve_exact(width).ok()?;
            positions.extend(
                (0..width)
                    .map(|x| Position::centered(x, component.h, max_h, component.pixels.width)),
            );
            Horizontal::Fractional(positions)
        };
        column_positions.push(columns);
    }

    let size = width.checked_mul(height)?.checked_mul(count)?;
    let mut output = Vec::new();
    output.try_reserve_exact(size).ok()?;
    output.resize(size, 0);
    let mut buffers: [Vec<u8>; 4] = core::array::from_fn(|_| Vec::new());
    for (buffer, component) in buffers.iter_mut().zip(&components) {
        if component.h != max_h || component.v != max_v {
            buffer.try_reserve_exact(width).ok()?;
            buffer.resize(width, 0);
        }
    }

    for (y, output_row) in output.chunks_exact_mut(width * count).enumerate() {
        // Frames have at most 4 components, so the rows fit on the stack.
        let mut sources: [&[u8]; 4] = [&[]; 4];
        for (source, ((component, columns), buffer)) in sources
            .iter_mut()
            .zip(components.iter().zip(&column_positions).zip(&mut buffers))
        {
            let plane = &component.pixels;
            let position = Position::centered(y, component.v, max_v, plane.height);
            *source = resample_row(plane, position, columns, buffer);
        }
        write_row(output_row, sources.get(..count)?, transform)?;
    }
    Some(output)
}

fn write_row(output: &mut [u8], sources: &[&[u8]], transform: Transform) -> Option<()> {
    match (sources, transform) {
        ([a, b], _) => {
            for (out, (&a, &b)) in output
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(a.iter().zip(*b))
            {
                *out = [a, b];
            }
        }
        ([a, b, c], Transform::None) => {
            for (out, ((&a, &b), &c)) in output
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(a.iter().zip(*b).zip(*c))
            {
                *out = [a, b, c];
            }
        }
        ([y, cb, cr], Transform::YCbCr) => {
            for (out, ((&y, &cb), &cr)) in output
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(y.iter().zip(*cb).zip(*cr))
            {
                *out = ycbcr_to_rgb(y, cb, cr);
            }
        }
        ([c, m, y, k], Transform::None) => {
            for (out, (((&c, &m), &y), &k)) in output
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(c.iter().zip(*m).zip(*y).zip(*k))
            {
                *out = [c, m, y, k];
            }
        }
        ([y, cb, cr, k], Transform::Ycck) => {
            for (out, (((&y, &cb), &cr), &k)) in output
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(y.iter().zip(*cb).zip(*cr).zip(*k))
            {
                let [r, g, b] = ycbcr_to_rgb(y, cb, cr);
                // The Decode array applies to the encoded black sample.
                *out = [255 - r, 255 - g, 255 - b, k];
            }
        }
        _ => return None,
    }
    Some(())
}
