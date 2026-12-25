//! One-dimensional ICC curves: `curv` and `para` elements (ICC.1 10.6, 10.18) and the
//! sampled tables of `mft1`/`mft2`.

use super::colorimetry::clamp_unit;
use super::profile::{read_s15_fixed16, read_u16, read_u32};

/// The largest `curv` table accepted.
const MAX_CURVE_ENTRIES: usize = 1 << 16;

/// A curve that maps 0..=1 to 0..=1.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Curve {
    Identity,
    /// `y = x^gamma`
    Gamma(f32),
    /// Equally spaced samples over 0..=1, interpolated linearly.
    Table(Box<[f32]>),
    Parametric(Parametric),
}

/// The parametric function `y = (a·x + b)^g + e` for `x >= d`, else `y = c·x + f`, the
/// common form of the five `para` function types.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Parametric {
    g: f32,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Curve {
    /// Parses the `curv` or `para` element at the start of `data`. Returns the curve and
    /// the number of bytes it occupies (without padding).
    pub(super) fn parse(data: &[u8]) -> Option<(Self, usize)> {
        match data.get(0..4)? {
            b"curv" => parse_curv(data),
            b"para" => parse_para(data),
            _ => None,
        }
    }

    /// A curve from normalised table samples; needs at least two.
    pub(super) fn from_samples(samples: Box<[f32]>) -> Option<Self> {
        (samples.len() >= 2).then_some(Self::Table(samples))
    }

    /// Evaluates the curve at `x`, clamping input and output to 0..=1.
    pub(super) fn eval(&self, x: f32) -> f32 {
        let x = clamp_unit(x);
        clamp_unit(match self {
            Self::Identity => x,
            Self::Gamma(gamma) => x.powf(*gamma),
            Self::Table(samples) => interpolate(samples, x),
            Self::Parametric(parametric) => parametric.eval(x),
        })
    }
}

impl Parametric {
    fn eval(&self, x: f32) -> f32 {
        if x >= self.d {
            (self.a * x + self.b).max(0.0).powf(self.g) + self.e
        } else {
            self.c * x + self.f
        }
    }
}

fn parse_curv(data: &[u8]) -> Option<(Curve, usize)> {
    let count = usize::try_from(read_u32(data, 8)?).ok()?;
    match count {
        0 => Some((Curve::Identity, 12)),
        // u8Fixed8Number
        1 => Some((Curve::Gamma(f32::from(read_u16(data, 12)?) / 256.0), 14)),
        _ if count > MAX_CURVE_ENTRIES => None,
        _ => {
            // The data must hold all entries before anything is allocated.
            let len = 12 + 2 * count;
            let samples = data
                .get(12..len)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| f32::from(u16::from_be_bytes(*pair)) / 65535.0)
                .collect();
            Some((Curve::Table(samples), len))
        }
    }
}

fn parse_para(data: &[u8]) -> Option<(Curve, usize)> {
    let function_type = read_u16(data, 8)?;
    let count = match function_type {
        0 => 1,
        1 => 3,
        2 => 4,
        3 => 5,
        4 => 7,
        _ => return None,
    };
    let mut params = [0.0; 7];
    for (index, param) in params.iter_mut().take(count).enumerate() {
        *param = read_s15_fixed16(data, 12 + 4 * index)? as f32;
    }
    let [g, a, b, c, d, e, f] = params;
    let parametric = match function_type {
        0 => Parametric {
            g,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
            e: 0.0,
            f: 0.0,
        },
        // `-b / a` is the threshold of types 1 and 2.
        1 | 2 if a == 0.0 => return None,
        1 => Parametric {
            g,
            a,
            b,
            c: 0.0,
            d: -b / a,
            e: 0.0,
            f: 0.0,
        },
        // The third parameter of type 2 is added in both branches.
        2 => Parametric {
            g,
            a,
            b,
            c: 0.0,
            d: -b / a,
            e: c,
            f: c,
        },
        3 => Parametric {
            g,
            a,
            b,
            c,
            d,
            e: 0.0,
            f: 0.0,
        },
        _ => Parametric {
            g,
            a,
            b,
            c,
            d,
            e,
            f,
        },
    };
    Some((Curve::Parametric(parametric), 12 + 4 * count))
}

fn interpolate(samples: &[f32], x: f32) -> f32 {
    match samples {
        [] => x,
        [only] => *only,
        _ => {
            let last_index = samples.len() - 1;
            let position = x * last_index as f32;
            let index = (position as usize).min(last_index - 1);
            let fraction = position - index as f32;
            let low = samples[index];
            low + (samples[index + 1] - low) * fraction
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
pub(super) mod tests;
