//! A colour transform with three or four 8-bit inputs, sampled on a regular grid and
//! interpolated multilinearly per pixel, like the 8-bit transforms of moxcms.

/// The interpolation position of one 8-bit input value: the lower grid node and the
/// fraction towards the next one.
#[derive(Debug, Clone, Copy, Default)]
struct Step {
    index: usize,
    fraction: f32,
}

#[derive(Debug, Clone)]
pub(super) struct Grid {
    inputs: usize,
    /// Node strides; the first input varies slowest.
    strides: [usize; 4],
    /// The sampled output per node, scaled to 0..=255.
    nodes: Box<[[f32; 3]]>,
    steps: [Step; 256],
}

impl Grid {
    /// Samples `transform` at `points` values per input, `0.0` to `1.0`. `transform`
    /// returns values in 0..=1. `inputs` is 3 or 4 and `points` at least 2.
    pub(super) fn sample(
        inputs: usize,
        points: usize,
        transform: impl Fn(&[f32]) -> [f32; 3],
    ) -> Self {
        let inputs = inputs.clamp(3, 4);
        let points = points.max(2);
        let mut strides = [0; 4];
        let mut node_count = 1;
        for stride in strides[..inputs].iter_mut().rev() {
            *stride = node_count;
            node_count *= points;
        }

        let last = (points - 1) as f32;
        let mut input = [0.0; 4];
        let nodes = (0..node_count)
            .map(|node| {
                for (value, stride) in input.iter_mut().zip(&strides).take(inputs) {
                    *value = ((node / stride) % points) as f32 / last;
                }
                transform(&input[..inputs]).map(|value| value * 255.0)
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
            inputs,
            strides,
            nodes,
            steps,
        }
    }

    /// Converts one pixel of `inputs` 8-bit values.
    #[inline]
    pub(super) fn eval(&self, pixel: &[u8]) -> [u8; 3] {
        let mut steps = [Step::default(); 4];
        let mut base = 0;
        for ((step, value), stride) in steps.iter_mut().zip(pixel).zip(&self.strides) {
            *step = self.steps[usize::from(*value)];
            base += step.index * stride;
        }

        let value = if self.inputs == 4 {
            // Trilinear in the last three inputs at both nodes of the first one.
            let inner = [self.strides[1], self.strides[2], self.strides[3]];
            let fractions = [steps[1].fraction, steps[2].fraction, steps[3].fraction];
            let low = self.trilinear(base, inner, fractions);
            let high = self.trilinear(base + self.strides[0], inner, fractions);
            lerp(low, high, steps[0].fraction)
        } else {
            let strides = [self.strides[0], self.strides[1], self.strides[2]];
            let fractions = [steps[0].fraction, steps[1].fraction, steps[2].fraction];
            self.trilinear(base, strides, fractions)
        };
        value.map(|channel| (channel + 0.5) as u8)
    }

    fn trilinear(&self, base: usize, [s0, s1, s2]: [usize; 3], [f0, f1, f2]: [f32; 3]) -> [f32; 3] {
        let node = |offset: usize| self.nodes[base + offset];
        let c00 = lerp(node(0), node(s2), f2);
        let c01 = lerp(node(s1), node(s1 + s2), f2);
        let c10 = lerp(node(s0), node(s0 + s2), f2);
        let c11 = lerp(node(s0 + s1), node(s0 + s1 + s2), f2);
        lerp(lerp(c00, c01, f1), lerp(c10, c11, f1), f0)
    }
}

#[inline]
fn lerp(low: [f32; 3], high: [f32; 3], fraction: f32) -> [f32; 3] {
    core::array::from_fn(|channel| low[channel] + (high[channel] - low[channel]) * fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproduces_multilinear_functions_exactly() {
        let grid = Grid::sample(3, 5, |input| [input[0], input[1] * 0.4, 1.0 - input[2]]);
        for pixel in [[0, 0, 0], [255, 255, 255], [17, 128, 200], [254, 1, 77]] {
            let [r, g, b] = pixel.map(f32::from);
            let expected = [r, g * 0.4, 255.0 - b].map(|value| (value + 0.5) as u8);
            assert_eq!(grid.eval(&pixel), expected, "{pixel:?}");
        }

        let grid = Grid::sample(4, 3, |input| {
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
            let actual = grid.eval(&pixel);
            for (actual, expected) in actual.iter().zip(expected) {
                assert!(
                    actual.abs_diff(expected) <= 1,
                    "{pixel:?}: {actual} vs {expected}"
                );
            }
        }
    }
}
