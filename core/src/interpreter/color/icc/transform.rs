//! 8-bit transforms to sRGB: from ICC profiles and from PDF `/Lab` colours.
//!
//! One-channel profiles become 256-entry tables, matrix/TRC profiles per-channel tables
//! around a 3×3 matrix, and LUT profiles a grid of the whole pipeline. The rendering is
//! relative colorimetric from the D50 PCS to sRGB, without black point compensation and
//! clipped to the sRGB gamut, like moxcms and LittleCMS with their defaults.

use super::colorimetry::{
    D50, IDENTITY, Matrix3, SrgbEncoder, bradford, lab_to_xyz, multiply, srgb_encode,
    srgb_encode_u8, to_f32, xyz_d50_to_linear_srgb,
};
use super::curve::Curve;
use super::grid::Grid;
use super::profile::{DataColorSpace, DeviceToPcs, Pcs, Profile};

/// Grid points per input of sampled three- and four-channel transforms; the sizes moxcms
/// samples its 8-bit LUT transforms with.
const GRID_POINTS_3: usize = 33;
const GRID_POINTS_4: usize = 17;

/// A transform of an ICC profile's 8-bit device values to sRGB.
#[derive(Debug)]
pub(super) struct Transform {
    channels: usize,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Gray(Box<GrayTables>),
    MatrixShaper(Box<MatrixShaper>),
    Grid3(Box<Grid<3>>),
    Grid4(Box<Grid<4>>),
}

#[derive(Debug)]
struct GrayTables {
    rgb: [[u8; 3]; 256],
    /// Gray encoded with the sRGB transfer function; `None` when some gray values map to
    /// colours, which a gray image cannot hold.
    luma: Option<[u8; 256]>,
}

#[derive(Debug)]
struct MatrixShaper {
    linear: [[f32; 256]; 3],
    /// Linear device RGB to linear sRGB.
    matrix: [[f32; 3]; 3],
}

impl Transform {
    pub(super) fn new(profile: &Profile) -> Self {
        let channels = profile.color_space.channels();
        let kind = match &profile.device_to_pcs {
            DeviceToPcs::GrayTrc(curve) => {
                Kind::Gray(Box::new(GrayTables::from_trc(curve, profile.pcs)))
            }
            DeviceToPcs::MatrixShaper { curves, colorants } => {
                Kind::MatrixShaper(Box::new(MatrixShaper::new(curves, colorants)))
            }
            DeviceToPcs::Lut(lut) => {
                let lab_input = profile.color_space == DataColorSpace::Lab;
                let to_xyz = |input: &[f32]| lut.to_xyz(input, profile.pcs, lab_input);
                let to_srgb = |input: &[f32]| xyz_to_srgb(to_xyz(input));
                // Data colour spaces have one, three or four channels.
                match channels {
                    1 => Kind::Gray(Box::new(GrayTables::from_xyz(to_xyz))),
                    3 => Kind::Grid3(Box::new(Grid::sample(GRID_POINTS_3, to_srgb))),
                    _ => Kind::Grid4(Box::new(Grid::sample(GRID_POINTS_4, to_srgb))),
                }
            }
        };
        Self { channels, kind }
    }

    /// Converts pixels of `channels` values to RGB. Fails like moxcms for buffers that do
    /// not hold whole pixels or whose pixel counts differ.
    pub(super) fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        if !same_pixel_count(input, self.channels, output) {
            return None;
        }
        let output = output.as_chunks_mut::<3>().0;
        match &self.kind {
            Kind::Gray(tables) => {
                for (value, output) in input.iter().zip(output) {
                    *output = tables.rgb[usize::from(*value)];
                }
            }
            Kind::MatrixShaper(matrix_shaper) => {
                let encoder = SrgbEncoder::get();
                for (pixel, output) in input.as_chunks::<3>().0.iter().zip(output) {
                    *output = matrix_shaper.eval(*pixel, encoder);
                }
            }
            Kind::Grid3(grid) => {
                for (pixel, output) in input.as_chunks::<3>().0.iter().zip(output) {
                    *output = grid.eval(*pixel);
                }
            }
            Kind::Grid4(grid) => {
                for (pixel, output) in input.as_chunks::<4>().0.iter().zip(output) {
                    *output = grid.eval(*pixel);
                }
            }
        }
        Some(())
    }

    /// Converts RGB-sized pixels in place; `None` for other channel counts.
    pub(super) fn convert_in_place(&self, data: &mut [u8]) -> Option<()> {
        if self.channels != 3 || !data.len().is_multiple_of(3) {
            return None;
        }
        let pixels = data.as_chunks_mut::<3>().0;
        match &self.kind {
            Kind::MatrixShaper(matrix_shaper) => {
                let encoder = SrgbEncoder::get();
                for pixel in pixels {
                    *pixel = matrix_shaper.eval(*pixel, encoder);
                }
            }
            Kind::Grid3(grid) => {
                for pixel in pixels {
                    *pixel = grid.eval(*pixel);
                }
            }
            Kind::Gray(_) | Kind::Grid4(_) => return None,
        }
        Some(())
    }

    /// Converts gray values in place to gray with the sRGB transfer function. `None`, with
    /// `data` unchanged, for profiles that are not gray or map gray values to colours.
    pub(super) fn to_luma(&self, data: &mut [u8]) -> Option<()> {
        let Kind::Gray(tables) = &self.kind else {
            return None;
        };
        let luma = tables.luma.as_ref()?;
        for value in data {
            *value = luma[usize::from(*value)];
        }
        Some(())
    }
}

impl GrayTables {
    /// A gray TRC maps to the luminance Y with PCSXYZ and to the lightness L* with PCSLAB
    /// (ICC.1 grayTRCTag; LittleCMS reads it the same way). Gray stays neutral in sRGB.
    fn from_trc(curve: &Curve, pcs: Pcs) -> Self {
        let luma = core::array::from_fn(|value| {
            let connection = curve.eval(value as f32 / 255.0);
            let luminance = match pcs {
                Pcs::Xyz => connection,
                Pcs::Lab => lab_to_xyz([connection * 100.0, 0.0, 0.0], [1.0; 3])[1],
            };
            srgb_encode_u8(luminance)
        });
        Self {
            rgb: luma.map(|value| [value; 3]),
            luma: Some(luma),
        }
    }

    /// A gray LUT maps to PCS colours, which need not be neutral. Only when all 256 are
    /// neutral in sRGB can gray images keep one channel.
    fn from_xyz(to_xyz: impl Fn(&[f32]) -> [f32; 3]) -> Self {
        let rgb: [[u8; 3]; 256] = core::array::from_fn(|value| {
            xyz_to_srgb(to_xyz(&[value as f32 / 255.0])).map(|value| (value * 255.0 + 0.5) as u8)
        });
        let luma = rgb
            .iter()
            .all(|[r, g, b]| r == g && g == b)
            .then(|| rgb.map(|[gray, _, _]| gray));
        Self { rgb, luma }
    }
}

impl MatrixShaper {
    fn new(curves: &[Curve; 3], colorants: &Matrix3) -> Self {
        Self {
            linear: core::array::from_fn(|channel| {
                core::array::from_fn(|value| curves[channel].eval(value as f32 / 255.0))
            }),
            matrix: to_f32(&multiply(xyz_d50_to_linear_srgb(), colorants)),
        }
    }

    #[inline]
    fn eval(&self, [r, g, b]: [u8; 3], encoder: &SrgbEncoder) -> [u8; 3] {
        let linear = [
            self.linear[0][usize::from(r)],
            self.linear[1][usize::from(g)],
            self.linear[2][usize::from(b)],
        ];
        self.matrix.map(|row| encoder.encode(dot(row, linear)))
    }
}

/// The default `/Range` of `/Lab`: a* and b* in -100..=100.
pub(in crate::interpreter::color) const DEFAULT_LAB_RANGE: [f32; 4] =
    [-100.0, 100.0, -100.0, 100.0];

/// PDF `/Lab` colours (ISO 32000-2 8.6.5.4) to sRGB: L*a*b* relative to the colour
/// space's white point, adapted to the D50 PCS white with Bradford, then to sRGB.
#[derive(Debug, Clone)]
pub(in crate::interpreter::color) struct LabTransform {
    white: [f32; 3],
    /// XYZ relative to `white` to linear sRGB.
    matrix: [[f32; 3]; 3],
    /// `[a_min a_max b_min b_max]`, finite and ordered.
    range: [f32; 4],
}

impl LabTransform {
    /// A transform for the `/WhitePoint` and `/Range` of a `/Lab` colour space.
    ///
    /// ISO 32000-2 requires a white point with positive X and Z and Y = 1. Whites with a
    /// positive Y are normalised to Y = 1, which leaves the result unchanged because Lab is
    /// relative to the white. Invalid whites, and whites Bradford cannot adapt, fall back
    /// to D50. A range that is not finite or has a minimum above its maximum falls back to
    /// the default.
    pub(in crate::interpreter::color) fn new(white_point: [f32; 3], range: [f32; 4]) -> Self {
        let adapted =
            normalised_white(white_point).and_then(|white| Some((white, bradford(white, D50)?)));
        let (white, adaptation) = adapted.unwrap_or((D50, IDENTITY));
        let range_is_valid = range.iter().all(|value| value.is_finite())
            && range[0] <= range[1]
            && range[2] <= range[3];
        Self {
            white: white.map(|value| value as f32),
            matrix: to_f32(&multiply(xyz_d50_to_linear_srgb(), &adaptation)),
            range: if range_is_valid {
                range
            } else {
                DEFAULT_LAB_RANGE
            },
        }
    }

    /// The valid range of a* and b*: `[a_min a_max b_min b_max]`.
    pub(in crate::interpreter::color) fn range(&self) -> [f32; 4] {
        self.range
    }

    /// Converts pixels of L* (0..=100 as 0..=255), a* and b* (-128..=127 as 0..=255). a*
    /// and b* outside the range are clamped to it.
    pub(in crate::interpreter::color) fn convert(
        &self,
        input: &[u8],
        output: &mut [u8],
    ) -> Option<()> {
        if !same_pixel_count(input, 3, output) {
            return None;
        }
        let encoder = SrgbEncoder::get();
        for (pixel, output) in input
            .as_chunks::<3>()
            .0
            .iter()
            .zip(output.as_chunks_mut::<3>().0)
        {
            *output = self.eval(*pixel, encoder);
        }
        Some(())
    }

    pub(in crate::interpreter::color) fn convert_in_place(&self, data: &mut [u8]) -> Option<()> {
        if !data.len().is_multiple_of(3) {
            return None;
        }
        let encoder = SrgbEncoder::get();
        for pixel in data.as_chunks_mut::<3>().0 {
            *pixel = self.eval(*pixel, encoder);
        }
        Some(())
    }

    #[inline]
    fn eval(&self, [l, a, b]: [u8; 3], encoder: &SrgbEncoder) -> [u8; 3] {
        let [a_min, a_max, b_min, b_max] = self.range;
        // `max`/`min` instead of `clamp`, which panics on unordered bounds.
        let lab = [
            f32::from(l) * (100.0 / 255.0),
            (f32::from(a) - 128.0).max(a_min).min(a_max),
            (f32::from(b) - 128.0).max(b_min).min(b_max),
        ];
        self.to_linear_srgb(lab).map(|value| encoder.encode(value))
    }

    /// L*a*b* relative to the white point to linear sRGB, not yet clipped to the gamut.
    #[inline]
    pub(super) fn to_linear_srgb(&self, lab: [f32; 3]) -> [f32; 3] {
        let xyz = lab_to_xyz(lab, self.white);
        self.matrix.map(|row| dot(row, xyz))
    }
}

/// A `/WhitePoint` with finite and positive values, scaled to Y = 1.
fn normalised_white(white_point: [f32; 3]) -> Option<[f64; 3]> {
    if !white_point
        .iter()
        .all(|value| value.is_finite() && *value > 0.0)
    {
        return None;
    }
    let [x, y, z] = white_point.map(f64::from);
    Some([x / y, 1.0, z / y])
}

/// PCS XYZ to sRGB values in 0..=1, clipped to the gamut.
fn xyz_to_srgb(xyz: [f32; 3]) -> [f32; 3] {
    let matrix = xyz_d50_to_linear_srgb();
    matrix.map(|row| {
        let linear =
            row[0] * f64::from(xyz[0]) + row[1] * f64::from(xyz[1]) + row[2] * f64::from(xyz[2]);
        srgb_encode(linear as f32)
    })
}

#[inline]
fn dot(row: [f32; 3], vector: [f32; 3]) -> f32 {
    row[0] * vector[0] + row[1] * vector[1] + row[2] * vector[2]
}

fn same_pixel_count(input: &[u8], channels: usize, output: &[u8]) -> bool {
    input.len().is_multiple_of(channels)
        && output.len().is_multiple_of(3)
        && input.len() / channels == output.len() / 3
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::interpreter::color::icc::curve::tests::{curv, para};
    use crate::interpreter::color::icc::lut::tests::lut16;
    use crate::interpreter::color::icc::profile::tests::{
        build_profile, matrix_shaper_profile, xyz_tag,
    };

    fn transform(data: &[u8]) -> Transform {
        Transform::new(&Profile::parse(data).expect("profile parses"))
    }

    fn convert(transform: &Transform, input: &[u8]) -> Vec<u8> {
        let mut output = vec![0; input.len() / transform.channels * 3];
        transform.convert(input, &mut output).expect("converts");
        output
    }

    #[test]
    fn srgb_matrix_shaper_is_close_to_identity() {
        let srgb = para(3, &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045]);
        let data = build_profile(
            b"RGB ",
            b"XYZ ",
            &[
                (b"rXYZ", xyz_tag([0.436_065_7, 0.222_493_2, 0.013_923_2])),
                (b"gXYZ", xyz_tag([0.385_147_8, 0.716_887_9, 0.097_081_3])),
                (b"bXYZ", xyz_tag([0.143_066_9, 0.060_608_9, 0.713_913_5])),
                (b"rTRC", srgb.clone()),
                (b"gTRC", srgb.clone()),
                (b"bTRC", srgb),
            ],
        );
        let transform = transform(&data);
        for pixel in [
            [0, 0, 0],
            [255, 255, 255],
            [255, 0, 0],
            [12, 130, 250],
            [128, 128, 128],
        ] {
            let output = convert(&transform, &pixel);
            for (output, input) in output.iter().zip(pixel) {
                assert!(output.abs_diff(input) <= 1, "{pixel:?} -> {output:?}");
            }
            let mut in_place = pixel;
            transform.convert_in_place(&mut in_place).expect("converts");
            assert_eq!(in_place.as_slice(), output.as_slice());
        }
    }

    #[test]
    fn gamma_matrix_shaper_converts_gray_to_neutral_srgb() {
        let transform = transform(&matrix_shaper_profile());
        let output = convert(&transform, &[128, 128, 128]);
        // Linear 0.5^2.2 = 0.2176 is sRGB 128.9.
        let expected = srgb_encode_u8(0.5f32.powf(2.2));
        for value in output {
            assert!(value.abs_diff(expected) <= 1, "{value} vs {expected}");
        }
    }

    #[test]
    fn gray_trc_converts_to_neutral_rgb_and_luma() {
        let data = build_profile(b"GRAY", b"XYZ ", &[(b"kTRC", curv(&[0x0100]))]);
        let transform = transform(&data);
        // A linear gray TRC: luminance 0.5 is sRGB 188.
        let output = convert(&transform, &[0, 128, 255]);
        assert_eq!(output, [0, 0, 0, 188, 188, 188, 255, 255, 255]);
        let mut luma = [0, 128, 255];
        transform.to_luma(&mut luma).expect("converts");
        assert_eq!(luma, [0, 188, 255]);
        assert!(transform.convert_in_place(&mut [0, 0, 0]).is_none());
    }

    #[test]
    fn gray_trc_of_a_lab_pcs_profile_is_lightness() {
        let data = build_profile(b"GRAY", b"Lab ", &[(b"kTRC", curv(&[]))]);
        let transform = transform(&data);
        // L* = 50.2 is sRGB 119, as for PDF `/Lab`.
        let output = convert(&transform, &[0, 128, 255]);
        assert_eq!(output, [0, 0, 0, 119, 119, 119, 255, 255, 255]);
        let mut luma = [0, 128, 255];
        transform.to_luma(&mut luma).expect("converts");
        assert_eq!(luma, [0, 119, 255]);
    }

    /// A gray profile with a two-node `mft2` `AToB0` from L* = 0 to L* = 100, with a* of
    /// `a_white` (legacy encoding) at white.
    fn gray_lut_profile(a_white: u16) -> Vec<u8> {
        let a2b0 = lut16(1, 2, |node| match node[0] {
            0 => [0, 0x8000, 0x8000],
            _ => [0xff00, a_white, 0x8000],
        });
        build_profile(b"GRAY", b"Lab ", &[(b"A2B0", a2b0)])
    }

    #[test]
    fn neutral_gray_lut_converts_to_neutral_rgb_and_luma() {
        let transform = transform(&gray_lut_profile(0x8000));
        let input: Vec<u8> = (0..=255).collect();
        let rgb = convert(&transform, &input);
        let mut luma = input.clone();
        transform.to_luma(&mut luma).expect("neutral gray has luma");
        for (pixel, luma) in rgb.as_chunks::<3>().0.iter().zip(&luma) {
            assert_eq!(*pixel, [*luma; 3]);
        }
        // L* = 0, 50.2 and 100: sRGB 0, 119 (linear 0.1842 for L* = 50) and 255.
        assert_eq!([luma[0], luma[128], luma[255]], [0, 119, 255]);
    }

    #[test]
    fn chromatic_gray_lut_has_no_luma() {
        // a* = 32 at white.
        let transform = transform(&gray_lut_profile(0xa000));
        let rgb = convert(&transform, &[0, 255]);
        // A positive a* takes green away.
        assert_eq!(&rgb[..3], &[0, 0, 0]);
        assert!(rgb[4] < rgb[3] && rgb[4] < rgb[5], "{rgb:?}");
        // Images fall back to `convert` and keep the colour.
        let mut data = [0, 128, 255];
        assert!(transform.to_luma(&mut data).is_none());
        assert_eq!(data, [0, 128, 255]);
    }

    #[test]
    fn rejects_buffers_without_whole_pixels() {
        let transform = transform(&matrix_shaper_profile());
        assert!(transform.convert(&[0; 4], &mut [0; 3]).is_none());
        assert!(transform.convert(&[0; 6], &mut [0; 3]).is_none());
        assert!(transform.convert_in_place(&mut [0; 4]).is_none());
        assert!(transform.to_luma(&mut [0; 3]).is_none());
    }

    #[test]
    fn lab_white_maps_to_srgb_white_for_any_white_point() {
        for white in [
            [0.9642, 1.0, 0.8249],
            [0.9505, 1.0, 1.089],
            [1.0, 1.0, 1.0],
            [0.0; 3],
        ] {
            let lab = LabTransform::new(white, DEFAULT_LAB_RANGE);
            let mut output = [0; 6];
            lab.convert(&[255, 128, 128, 0, 128, 128], &mut output)
                .expect("converts");
            assert_eq!(output, [255, 255, 255, 0, 0, 0], "{white:?}");
        }
        // L* = 50 is sRGB 119 (linear luminance 0.1842).
        let mut gray = [128, 128, 128];
        LabTransform::new([0.9505, 1.0, 1.089], DEFAULT_LAB_RANGE)
            .convert_in_place(&mut gray)
            .expect("converts");
        assert_eq!(gray, [119, 119, 119]);
    }

    /// Chromatic samples across the 8-bit Lab encoding.
    fn lab_samples() -> Vec<u8> {
        let levels = [0, 40, 100, 128, 160, 220, 255];
        let mut samples = Vec::new();
        for l in levels {
            for a in levels {
                for b in levels {
                    samples.extend_from_slice(&[l, a, b]);
                }
            }
        }
        samples
    }

    fn lab_convert(white: [f32; 3], range: [f32; 4], input: &[u8]) -> Vec<u8> {
        let mut output = vec![0; input.len()];
        LabTransform::new(white, range)
            .convert(input, &mut output)
            .expect("converts");
        output
    }

    #[test]
    fn lab_degenerate_white_points_fall_back_to_d50() {
        let samples = lab_samples();
        let d50 = lab_convert([0.9642, 1.0, 0.8249], DEFAULT_LAB_RANGE, &samples);
        // Positive whites with a zero or negative Bradford cone response, whites that
        // violate ISO 32000-2 (X or Z not positive) and non-finite ones.
        for white in [
            [0.01, 1.0, 5.0],
            [5.0, 1.0, 0.01],
            [0.01, 1.0, 0.01],
            [f32::MAX, 1.0, f32::MAX],
            [0.0, 1.0, 0.5],
            [0.9505, 1.0, -1.089],
            [0.9505, 0.0, 1.089],
            [f32::NAN, 1.0, 1.0],
            [f32::INFINITY, 1.0, 1.0],
        ] {
            let transform = LabTransform::new(white, DEFAULT_LAB_RANGE);
            assert!(
                transform
                    .matrix
                    .iter()
                    .flatten()
                    .all(|value| value.is_finite()),
                "{white:?}"
            );
            assert_eq!(
                lab_convert(white, DEFAULT_LAB_RANGE, &samples),
                d50,
                "{white:?}"
            );
        }
    }

    #[test]
    fn lab_white_points_are_normalised_to_unit_luminance() {
        let samples = lab_samples();
        let d65 = [0.9505, 1.0, 1.089];
        let expected = lab_convert(d65, DEFAULT_LAB_RANGE, &samples);
        // Scaling by a power of two is exact.
        assert_eq!(
            lab_convert(d65.map(|value| value * 2.0), DEFAULT_LAB_RANGE, &samples),
            expected
        );
        for scale in [1e-20, 1e20] {
            let scaled = lab_convert(d65.map(|value| value * scale), DEFAULT_LAB_RANGE, &samples);
            for (scaled, expected) in scaled.iter().zip(&expected) {
                assert!(scaled.abs_diff(*expected) <= 1, "{scale}");
            }
        }
    }

    #[test]
    fn lab_clamps_a_and_b_to_the_range() {
        let white = [0.9642, 1.0, 0.8249];
        let range = [-20.0, 20.0, -10.0, 10.0];
        // a* = 100 clamps to 20 (byte 148), b* = -100 clamps to -10 (byte 118).
        assert_eq!(
            lab_convert(white, range, &[160, 228, 28]),
            lab_convert(white, range, &[160, 148, 118])
        );
        assert_ne!(
            lab_convert(white, range, &[160, 148, 118]),
            lab_convert(white, range, &[160, 128, 128])
        );
        // Within the range nothing changes.
        let inside = [160, 138, 123];
        assert_eq!(
            lab_convert(white, range, &inside),
            lab_convert(white, [-128.0, 127.0, -128.0, 127.0], &inside)
        );
        // The default range clamps a* = 127 to 100.
        assert_eq!(
            lab_convert(white, DEFAULT_LAB_RANGE, &[160, 255, 128]),
            lab_convert(white, DEFAULT_LAB_RANGE, &[160, 228, 128])
        );
    }

    #[test]
    fn invalid_lab_ranges_fall_back_to_the_default() {
        let white = [0.9642, 1.0, 0.8249];
        for range in [
            [10.0, -10.0, -100.0, 100.0],
            [-100.0, 100.0, 5.0, 4.0],
            [f32::NAN, 100.0, -100.0, 100.0],
            [-100.0, f32::INFINITY, -100.0, 100.0],
        ] {
            assert_eq!(
                LabTransform::new(white, range).range(),
                DEFAULT_LAB_RANGE,
                "{range:?}"
            );
        }
        // An empty range is valid: a* and b* are constant.
        let constant = [5.0, 5.0, -5.0, -5.0];
        assert_eq!(LabTransform::new(white, constant).range(), constant);
        assert_eq!(
            lab_convert(white, constant, &[160, 0, 255]),
            lab_convert(white, constant, &[160, 133, 123])
        );
    }
}
