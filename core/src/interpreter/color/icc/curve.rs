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
pub(super) mod tests {
    use super::*;

    /// Encodes a `curv` element.
    pub(in crate::interpreter::color::icc) fn curv(samples: &[u16]) -> Vec<u8> {
        let mut data = b"curv\0\0\0\0".to_vec();
        data.extend_from_slice(&(samples.len() as u32).to_be_bytes());
        for sample in samples {
            data.extend_from_slice(&sample.to_be_bytes());
        }
        data
    }

    /// Encodes a `para` element.
    pub(in crate::interpreter::color::icc) fn para(function_type: u16, params: &[f64]) -> Vec<u8> {
        let mut data = b"para\0\0\0\0".to_vec();
        data.extend_from_slice(&function_type.to_be_bytes());
        data.extend_from_slice(&[0, 0]);
        for param in params {
            data.extend_from_slice(&((param * 65536.0).round() as i32).to_be_bytes());
        }
        data
    }

    fn parse(data: &[u8]) -> Curve {
        let (curve, len) = Curve::parse(data).expect("curve parses");
        assert_eq!(len, data.len());
        curve
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 1e-4, "{actual} vs {expected}");
    }

    #[test]
    fn curv_identity_gamma_and_table() {
        let identity = parse(&curv(&[]));
        assert_eq!(identity, Curve::Identity);
        assert_close(identity.eval(0.3), 0.3);

        let gamma = parse(&curv(&[0x0233])); // 2.2 in u8Fixed8Number
        assert_close(gamma.eval(0.5), 0.5f32.powf(563.0 / 256.0));

        let table = parse(&curv(&[0, 0x8000, 0xffff]));
        assert_close(table.eval(0.0), 0.0);
        assert_close(table.eval(0.25), 0.5 * 32768.0 / 65535.0);
        assert_close(table.eval(1.0), 1.0);
        assert_close(table.eval(2.0), 1.0);
        assert_close(table.eval(-1.0), 0.0);
    }

    #[test]
    fn para_function_types() {
        let type0 = parse(&para(0, &[2.0]));
        assert_close(type0.eval(0.5), 0.25);

        // Type 1: (a·x + b)^g for x >= -b/a, else 0.
        let type1 = parse(&para(1, &[2.0, 2.0, -0.5]));
        assert_close(type1.eval(0.2), 0.0);
        assert_close(type1.eval(0.5), 0.25);

        // Type 2: (a·x + b)^g + c for x >= -b/a, else c.
        let type2 = parse(&para(2, &[1.0, 1.0, -0.5, 0.25]));
        assert_close(type2.eval(0.25), 0.25);
        assert_close(type2.eval(0.75), 0.5);

        // Type 3 with the sRGB parameters.
        let srgb = parse(&para(
            3,
            &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045],
        ));
        assert_close(srgb.eval(0.02), 0.02 / 12.92);
        assert_close(srgb.eval(0.5), ((0.5 + 0.055) / 1.055f32).powf(2.4));

        // Type 4: (a·x + b)^g + e for x >= d, else c·x + f.
        let type4 = parse(&para(4, &[1.0, 0.5, 0.0, 0.5, 0.5, 0.25, 0.1]));
        assert_close(type4.eval(0.4), 0.3);
        assert_close(type4.eval(0.6), 0.55);
    }

    #[test]
    fn malformed_curves_are_rejected() {
        assert!(Curve::parse(b"curv").is_none());
        assert!(Curve::parse(&curv(&[1, 2, 3])[..15]).is_none());
        assert!(Curve::parse(&para(5, &[1.0])).is_none());
        assert!(Curve::parse(&para(4, &[1.0, 1.0])).is_none());
        // Division by zero in the threshold of type 1.
        assert!(Curve::parse(&para(1, &[1.0, 0.0, 0.5])).is_none());
        assert!(Curve::parse(b"text\0\0\0\0\0\0\0\0").is_none());
        let mut huge = b"curv\0\0\0\0".to_vec();
        huge.extend_from_slice(&u32::MAX.to_be_bytes());
        assert!(Curve::parse(&huge).is_none());
        // The largest accepted count without the data to back it.
        let mut unbacked = b"curv\0\0\0\0".to_vec();
        unbacked.extend_from_slice(&(MAX_CURVE_ENTRIES as u32).to_be_bytes());
        unbacked.extend_from_slice(&[0; 6]);
        assert!(Curve::parse(&unbacked).is_none());
    }

    #[test]
    fn negative_bases_count_as_zero() {
        // Type 3 with d = 0: a·x + b < 0 below x = 0.5 although x >= d. A fractional power
        // of the negative base would be NaN; like LittleCMS, it counts as zero.
        let type3 = parse(&para(3, &[2.2, 1.0, -0.5, 0.0, 0.0]));
        assert_close(type3.eval(0.25), 0.0);
        assert_close(type3.eval(0.75), 0.25f32.powf(2.2));
        // A negative slope: the base falls below zero above x = 0.5.
        let type4 = parse(&para(4, &[1.0, -1.0, 0.5, 0.0, 0.0, 0.1, 0.0]));
        assert_close(type4.eval(0.25), 0.35);
        assert_close(type4.eval(0.75), 0.1);
        for step in 0..=20 {
            let x = step as f32 / 20.0;
            assert!((0.0..=1.0).contains(&type3.eval(x)), "{x}");
            assert!((0.0..=1.0).contains(&type4.eval(x)), "{x}");
        }
    }

    #[test]
    fn degenerate_parameters_stay_in_range() {
        let negative_base = parse(&para(0, &[-2.0]));
        assert_close(negative_base.eval(0.0), 1.0);
        assert!((0.0..=1.0).contains(&negative_base.eval(0.5)));
        let offset = parse(&para(4, &[1.0, 1.0, 0.0, 0.0, 0.0, 5.0, 0.0]));
        assert_close(offset.eval(0.5), 1.0);
    }
}
