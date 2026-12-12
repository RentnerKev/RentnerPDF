//! CIE colorimetry for the conversion to sRGB: XYZ matrices, Bradford chromatic adaptation,
//! CIE L*a*b* and the sRGB transfer function.

use std::sync::LazyLock;

/// A 3×3 matrix in row-major order, applied to column vectors.
pub(super) type Matrix3 = [[f64; 3]; 3];

/// The D50 illuminant of the ICC profile connection space (ICC.1, 7.2.16).
pub(super) const D50: [f64; 3] = [0.9642, 1.0, 0.8249];

pub(super) const IDENTITY: Matrix3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The smallest Bradford cone response [`bradford`] accepts for a white point with Y = 1.
/// Physical white points stay far above it (illuminant A has a smallest response of about
/// 0.34); smaller or negative responses would divide by zero or flip signs.
const MIN_CONE_RESPONSE: f64 = 1e-3;

/// The D65 white point of sRGB as chromaticity (IEC 61966-2-1).
const D65_XY: (f64, f64) = (0.3127, 0.3290);

/// The ITU-R BT.709 primaries of sRGB as chromaticities: red, green, blue.
const SRGB_PRIMARIES_XY: [(f64, f64); 3] = [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];

/// The Bradford cone response matrix.
const BRADFORD: Matrix3 = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];

/// The number of entries of the table behind [`SrgbEncoder`]. With 2^14 steps the
/// quantisation of the linear input moves the 8-bit result by at most 0.1.
const ENCODE_STEPS: usize = 1 << 14;

static ENCODER: LazyLock<SrgbEncoder> = LazyLock::new(SrgbEncoder::new);

static XYZ_D50_TO_LINEAR_SRGB: LazyLock<Matrix3> =
    LazyLock::new(|| invert(&linear_srgb_to_xyz_d50()));

pub(super) fn multiply(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    core::array::from_fn(|row| {
        core::array::from_fn(|column| (0..3).map(|k| a[row][k] * b[k][column]).sum())
    })
}

pub(super) fn apply(m: &Matrix3, v: [f64; 3]) -> [f64; 3] {
    core::array::from_fn(|row| m[row][0] * v[0] + m[row][1] * v[1] + m[row][2] * v[2])
}

/// Narrows a matrix to `f32` for the per-pixel paths.
pub(super) fn to_f32(m: &Matrix3) -> [[f32; 3]; 3] {
    m.map(|row| row.map(|value| value as f32))
}

/// Inverts a matrix by its adjugate. Only called with the well-conditioned constant
/// matrices of this module; a singular matrix yields non-finite entries.
fn invert(m: &Matrix3) -> Matrix3 {
    let cofactor =
        |r0: usize, r1: usize, c0: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    let adjugate = [
        [
            cofactor(1, 2, 1, 2),
            -cofactor(0, 2, 1, 2),
            cofactor(0, 1, 1, 2),
        ],
        [
            -cofactor(1, 2, 0, 2),
            cofactor(0, 2, 0, 2),
            -cofactor(0, 1, 0, 2),
        ],
        [
            cofactor(1, 2, 0, 1),
            -cofactor(0, 2, 0, 1),
            cofactor(0, 1, 0, 1),
        ],
    ];
    let determinant =
        m[0][0] * adjugate[0][0] + m[0][1] * adjugate[1][0] + m[0][2] * adjugate[2][0];
    adjugate.map(|row| row.map(|value| value / determinant))
}

fn xy_to_xyz((x, y): (f64, f64)) -> [f64; 3] {
    [x / y, 1.0, (1.0 - x - y) / y]
}

/// The Bradford matrix that adapts XYZ values relative to `source` white to `destination`
/// white, both with Y = 1. `None` when a cone response of either white is not above
/// [`MIN_CONE_RESPONSE`] or the matrix is not finite.
pub(super) fn bradford(source: [f64; 3], destination: [f64; 3]) -> Option<Matrix3> {
    let source_cone = apply(&BRADFORD, source);
    let destination_cone = apply(&BRADFORD, destination);
    // NaN fails the comparison as well.
    if !source_cone
        .iter()
        .chain(&destination_cone)
        .all(|cone| *cone > MIN_CONE_RESPONSE)
    {
        return None;
    }
    let matrix = cone_adaptation(source_cone, destination_cone);
    matrix
        .iter()
        .flatten()
        .all(|value| value.is_finite())
        .then_some(matrix)
}

/// The Bradford adaptation between whites with the given (non-zero) cone responses.
fn cone_adaptation(source_cone: [f64; 3], destination_cone: [f64; 3]) -> Matrix3 {
    let mut scale = [[0.0; 3]; 3];
    for (channel, row) in scale.iter_mut().enumerate() {
        row[channel] = destination_cone[channel] / source_cone[channel];
    }
    multiply(&invert(&BRADFORD), &multiply(&scale, &BRADFORD))
}

/// Linear sRGB to PCS XYZ: the sRGB primaries relative to D65, adapted to D50 like the
/// colorants of the ICC sRGB profile.
fn linear_srgb_to_xyz_d50() -> Matrix3 {
    let primaries = SRGB_PRIMARIES_XY.map(xy_to_xyz);
    let columns: Matrix3 = core::array::from_fn(|row| primaries.map(|xyz| xyz[row]));
    let d65 = xy_to_xyz(D65_XY);
    let scale = apply(&invert(&columns), d65);
    let to_xyz_d65 = columns.map(|row| core::array::from_fn(|column| row[column] * scale[column]));
    // D65 and D50 have cone responses of about 0.8 to 1.
    let adaptation = cone_adaptation(apply(&BRADFORD, d65), apply(&BRADFORD, D50));
    multiply(&adaptation, &to_xyz_d65)
}

/// PCS XYZ (D50) to linear sRGB.
pub(super) fn xyz_d50_to_linear_srgb() -> &'static Matrix3 {
    &XYZ_D50_TO_LINEAR_SRGB
}

/// CIE L*a*b* to XYZ relative to `white` (CIE 15, ISO 32000-1 8.6.5.4).
pub(super) fn lab_to_xyz([l, a, b]: [f32; 3], white: [f32; 3]) -> [f32; 3] {
    fn inverse_f(t: f32) -> f32 {
        const DELTA: f32 = 6.0 / 29.0;
        if t > DELTA {
            t * t * t
        } else {
            3.0 * DELTA * DELTA * (t - 4.0 / 29.0)
        }
    }

    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    [
        white[0] * inverse_f(fx),
        white[1] * inverse_f(fy),
        white[2] * inverse_f(fz),
    ]
}

/// Clamps to 0..=1; NaN becomes 0.
pub(super) fn clamp_unit(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// The sRGB transfer function (IEC 61966-2-1) of a linear value, clamped to 0..=1.
pub(super) fn srgb_encode(linear: f32) -> f32 {
    let linear = clamp_unit(linear);
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// The 8-bit sRGB value of a linear value, computed exactly.
pub(super) fn srgb_encode_u8(linear: f32) -> u8 {
    (srgb_encode(linear) * 255.0 + 0.5) as u8
}

/// A table of the sRGB transfer function for the per-pixel paths.
pub(super) struct SrgbEncoder([u8; ENCODE_STEPS]);

impl SrgbEncoder {
    fn new() -> Self {
        let last = (ENCODE_STEPS - 1) as f32;
        Self(core::array::from_fn(|index| {
            srgb_encode_u8(index as f32 / last)
        }))
    }

    pub(super) fn get() -> &'static Self {
        &ENCODER
    }

    /// The 8-bit sRGB value of a linear value, clamped to 0..=1.
    #[inline]
    pub(super) fn encode(&self, linear: f32) -> u8 {
        let index = (clamp_unit(linear) * (ENCODE_STEPS - 1) as f32 + 0.5) as usize;
        self.0[index.min(ENCODE_STEPS - 1)]
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn xyz_to_lab(xyz: [f32; 3], white: [f32; 3]) -> [f32; 3] {
        fn f(t: f32) -> f32 {
            const DELTA: f32 = 6.0 / 29.0;
            if t > DELTA * DELTA * DELTA {
                t.cbrt()
            } else {
                t / (3.0 * DELTA * DELTA) + 4.0 / 29.0
            }
        }

        let [fx, fy, fz] = [0, 1, 2].map(|index| f(xyz[index] / white[index]));
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    }

    fn d50_f32() -> [f32; 3] {
        D50.map(|value| value as f32)
    }

    #[test]
    fn lab_white_and_black_map_to_the_white_point_and_zero() {
        let white = lab_to_xyz([100.0, 0.0, 0.0], d50_f32());
        for (value, expected) in white.iter().zip(d50_f32()) {
            assert!((value - expected).abs() < 1e-6, "{white:?}");
        }
        assert_eq!(lab_to_xyz([0.0, 0.0, 0.0], d50_f32()), [0.0; 3]);
    }

    #[test]
    fn lab_round_trips_through_xyz() {
        for lab in [
            [50.0, 20.0, -30.0],
            [5.0, -3.0, 4.0],
            [90.0, 80.0, 70.0],
            [1.0, 0.0, 0.0],
        ] {
            let back = xyz_to_lab(lab_to_xyz(lab, d50_f32()), d50_f32());
            for (value, expected) in back.iter().zip(lab) {
                assert!((value - expected).abs() < 1e-3, "{lab:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn bradford_maps_the_source_white_to_the_destination_white() {
        let d65 = xy_to_xyz(D65_XY);
        let adapted = apply(&bradford(d65, D50).expect("D65 adapts"), d65);
        for (value, expected) in adapted.iter().zip(D50) {
            assert!((value - expected).abs() < 1e-9, "{adapted:?}");
        }
    }

    #[test]
    fn bradford_rejects_whites_without_positive_cone_responses() {
        // Positive whites whose first, second or third cone response is negative, one
        // whose third response is zero within rounding, and non-finite values.
        for white in [
            [0.01, 1.0, 5.0],
            [5.0, 1.0, 0.01],
            [0.01, 1.0, 0.01],
            [0.0, 1.0, 0.066_53],
            [f64::NAN, 1.0, 1.0],
            [f64::INFINITY, 1.0, 1.0],
        ] {
            assert!(bradford(white, D50).is_none(), "{white:?}");
            assert!(bradford(D50, white).is_none(), "{white:?}");
        }
        let adapted = bradford([3.0, 1.0, 15.0], D50).expect("a valid but extreme white");
        assert!(adapted.iter().flatten().all(|value| value.is_finite()));
    }

    #[test]
    fn srgb_matrix_matches_the_icc_srgb_colorants() {
        // The rXYZ/gXYZ/bXYZ tags of the ICC sRGB profiles, as columns.
        let expected = [
            [0.4361, 0.3851, 0.1431],
            [0.2225, 0.7169, 0.0606],
            [0.0139, 0.0971, 0.7141],
        ];
        let actual = linear_srgb_to_xyz_d50();
        for (row, expected_row) in actual.iter().zip(expected) {
            for (value, expected) in row.iter().zip(expected_row) {
                assert!((value - expected).abs() < 2e-4, "{actual:?}");
            }
        }
        let white = apply(xyz_d50_to_linear_srgb(), D50);
        for value in white {
            assert!((value - 1.0).abs() < 1e-9, "{white:?}");
        }
    }

    #[test]
    fn srgb_encoding_matches_the_reference_values() {
        assert_eq!(srgb_encode_u8(0.0), 0);
        assert_eq!(srgb_encode_u8(1.0), 255);
        assert_eq!(srgb_encode_u8(0.215_861), 128);
        assert_eq!(srgb_encode_u8(f32::NAN), 0);
        assert_eq!(srgb_encode_u8(2.0), 255);

        let encoder = SrgbEncoder::get();
        for step in 0..=4096 {
            let linear = step as f32 / 4096.0;
            let exact = srgb_encode(linear) * 255.0;
            let tabled = encoder.encode(linear) as f32;
            assert!(
                (exact - tabled).abs() <= 0.6,
                "{linear}: {exact} vs {tabled}"
            );
        }
    }
}
