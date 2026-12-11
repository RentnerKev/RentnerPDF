//! A colour transform with `N` = 3 or 4 8-bit inputs, sampled on a regular grid and
//! interpolated multilinearly per pixel, like the 8-bit transforms of moxcms. The input
//! count is a type parameter, so the per-pixel code has no loops or branches over it.

/// The interpolation position of one 8-bit input value: the lower grid node and the
/// fraction towards the next one.
#[derive(Debug, Clone, Copy, Default)]
struct Step {
    index: usize,
    fraction: f32,
}

#[derive(Debug, Clone)]
pub(super) struct Grid<const N: usize> {
    /// Node strides; the first input varies slowest.
    strides: [usize; N],
    /// The sampled output per node, scaled to 0..=255.
    nodes: Box<[[f32; 3]]>,
    steps: [Step; 256],
}

impl<const N: usize> Grid<N> {
    /// Samples `transform` at `points` values per input, `0.0` to `1.0`. `transform`
    /// returns values in 0..=1. `points` is at least 2.
    pub(super) fn sample(points: usize, transform: impl Fn(&[f32]) -> [f32; 3]) -> Self {
        let points = points.max(2);
        let mut strides = [0; N];
        let mut node_count = 1;
        for stride in strides.iter_mut().rev() {
            *stride = node_count;
            node_count *= points;
        }

        let last = (points - 1) as f32;
        let mut input = [0.0; N];
        let nodes = (0..node_count)
            .map(|node| {
                for (value, stride) in input.iter_mut().zip(&strides) {
                    *value = ((node / stride) % points) as f32 / last;
                }
                transform(&input).map(|value| value * 255.0)
            })
            .collect();

        let steps = core::array::from_fn(|value| {
            let position = value as f32 * last / 255.0;
            let index = (position as usize).min(points - 2);
            Step {
                index,
                fraction: position - index as f32,
            }
        });

        Self {
            strides,
            nodes,
            steps,
        }
    }

    /// The node below `pixel` and the fractions towards the next nodes.
    #[inline]
    fn locate(&self, pixel: [u8; N]) -> (usize, [f32; N]) {
        let mut base = 0;
        let mut fractions = [0.0; N];
        for ((fraction, value), stride) in fractions.iter_mut().zip(pixel).zip(self.strides) {
            let step = self.steps[usize::from(value)];
            base += step.index * stride;
            *fraction = step.fraction;
        }
        (base, fractions)
    }

    #[inline]
    fn trilinear(&self, base: usize, [s0, s1, s2]: [usize; 3], [f0, f1, f2]: [f32; 3]) -> [f32; 3] {
        let node = |offset: usize| self.nodes[base + offset];
        let c00 = lerp(node(0), node(s2), f2);
        let c01 = lerp(node(s1), node(s1 + s2), f2);
        let c10 = lerp(node(s0), node(s0 + s2), f2);
        let c11 = lerp(node(s0 + s1), node(s0 + s1 + s2), f2);
        lerp(lerp(c00, c01, f1), lerp(c10, c11, f1), f0)
    }
}

impl Grid<3> {
    /// Converts one pixel of three 8-bit values.
    #[inline]
    pub(super) fn eval(&self, pixel: [u8; 3]) -> [u8; 3] {
        let (base, fractions) = self.locate(pixel);
        to_u8(self.trilinear(base, self.strides, fractions))
    }
}

impl Grid<4> {
    /// Converts one pixel of four 8-bit values: trilinear in the last three inputs at both
    /// nodes of the first one.
    #[inline]
    pub(super) fn eval(&self, pixel: [u8; 4]) -> [u8; 3] {
        let (base, [f0, f1, f2, f3]) = self.locate(pixel);
        let [s0, s1, s2, s3] = self.strides;
        let low = self.trilinear(base, [s1, s2, s3], [f1, f2, f3]);
        let high = self.trilinear(base + s0, [s1, s2, s3], [f1, f2, f3]);
        to_u8(lerp(low, high, f0))
    }
}

#[inline]
fn lerp(low: [f32; 3], high: [f32; 3], fraction: f32) -> [f32; 3] {
    core::array::from_fn(|channel| low[channel] + (high[channel] - low[channel]) * fraction)
}

#[inline]
fn to_u8(value: [f32; 3]) -> [u8; 3] {
    value.map(|channel| (channel + 0.5) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproduces_multilinear_functions_exactly() {
        let grid = Grid::<3>::sample(5, |input| [input[0], input[1] * 0.4, 1.0 - input[2]]);
        for pixel in [[0, 0, 0], [255, 255, 255], [17, 128, 200], [254, 1, 77]] {
            let [r, g, b] = pixel.map(f32::from);
            let expected = [r, g * 0.4, 255.0 - b].map(|value| (value + 0.5) as u8);
            assert_eq!(grid.eval(pixel), expected, "{pixel:?}");
        }

        let grid = Grid::<4>::sample(3, |input| {
            [input[0] * input[3], input[1], (input[2] + input[3]) / 2.0]
        });
        for pixel in [
            [0, 0, 0, 0],
            [255, 255, 255, 255],
            [10, 20, 30, 40],
            [200, 3, 128, 255],
        ] {
            let [c, m, y, k] = pixel.map(|value| f32::from(value) / 255.0);
            let expected = [c * k, m, (y + k) / 2.0].map(|value| (value * 255.0 + 0.5) as u8);
            let actual = grid.eval(pixel);
            for (actual, expected) in actual.iter().zip(expected) {
                assert!(
                    actual.abs_diff(expected) <= 1,
                    "{pixel:?}: {actual} vs {expected}"
                );
            }
        }
    }
}
