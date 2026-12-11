//! 8-bit transforms to sRGB: from ICC profiles and from PDF `/Lab` colours.
//!
//! One-channel profiles become 256-entry tables, matrix/TRC profiles per-channel tables
//! around a 3×3 matrix, and LUT profiles a grid of the whole pipeline. The rendering is
//! relative colorimetric from the D50 PCS to sRGB, without black point compensation and
//! clipped to the sRGB gamut, like moxcms and LittleCMS with their defaults.

use super::colorimetry::{
    D50, Matrix3, SrgbEncoder, bradford, lab_to_xyz, multiply, srgb_encode, srgb_encode_u8, to_f32,
    xyz_d50_to_linear_srgb,
};
use super::curve::Curve;
use super::grid::Grid;
use super::profile::{DataColorSpace, DeviceToPcs, Profile};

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
    Grid(Box<Grid>),
}

#[derive(Debug)]
struct GrayTables {
    rgb: [[u8; 3]; 256],
    /// Gray encoded with the sRGB transfer function.
    luma: [u8; 256],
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
            DeviceToPcs::GrayTrc(curve) => Kind::Gray(Box::new(GrayTables::from_trc(curve))),
            DeviceToPcs::MatrixShaper { curves, colorants } => {
                Kind::MatrixShaper(Box::new(MatrixShaper::new(curves, colorants)))
            }
            DeviceToPcs::Lut(lut) => {
                let lab_input = profile.color_space == DataColorSpace::Lab;
                let to_xyz = |input: &[f32]| lut.to_xyz(input, profile.pcs, lab_input);
                let points = if channels == 3 {
                    GRID_POINTS_3
                } else {
                    GRID_POINTS_4
                };
                match channels {
                    1 => Kind::Gray(Box::new(GrayTables::from_xyz(to_xyz))),
                    _ => Kind::Grid(Box::new(Grid::sample(channels, points, |input| {
                        xyz_to_srgb(to_xyz(input))
                    }))),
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
            Kind::Grid(grid) => {
                for (pixel, output) in input.chunks_exact(self.channels).zip(output) {
                    *output = grid.eval(pixel);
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
            Kind::Grid(grid) => {
                for pixel in pixels {
                    *pixel = grid.eval(pixel);
                }
            }
            Kind::Gray(_) => return None,
        }
        Some(())
    }

    /// Converts gray values in place to gray with the sRGB transfer function.
    pub(super) fn to_luma(&self, data: &mut [u8]) -> Option<()> {
        let Kind::Gray(tables) = &self.kind else {
            return None;
        };
        for value in data {
            *value = tables.luma[usize::from(*value)];
        }
        Some(())
    }
}

impl GrayTables {
    /// A gray TRC maps to luminance; gray stays neutral in sRGB.
    fn from_trc(curve: &Curve) -> Self {
        let luma = core::array::from_fn(|value| srgb_encode_u8(curve.eval(value as f32 / 255.0)));
        Self {
            rgb: luma.map(|value| [value; 3]),
            luma,
        }
    }

    /// A gray LUT maps to PCS XYZ; luma is its luminance relative to the PCS white.
    fn from_xyz(to_xyz: impl Fn(&[f32]) -> [f32; 3]) -> Self {
        let xyz: [[f32; 3]; 256] = core::array::from_fn(|value| to_xyz(&[value as f32 / 255.0]));
        Self {
            rgb: xyz.map(|xyz| xyz_to_srgb(xyz).map(|value| (value * 255.0 + 0.5) as u8)),
            luma: xyz.map(|xyz| srgb_encode_u8(xyz[1] / D50[1] as f32)),
        }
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

/// PDF `/Lab` colours (ISO 32000-1 8.6.5.4) to sRGB: L*a*b* relative to the colour
/// space's white point, adapted to the D50 PCS white with Bradford, then to sRGB.
#[derive(Debug, Clone)]
pub(in crate::color) struct LabTransform {
    white: [f32; 3],
    /// XYZ relative to `white` to linear sRGB.
    matrix: [[f32; 3]; 3],
}

impl LabTransform {
    pub(in crate::color) fn new(white_point: [f32; 3]) -> Self {
        let white = if white_point
            .iter()
            .all(|value| value.is_finite() && *value > 0.0)
        {
            white_point.map(f64::from)
        } else {
            D50
        };
        Self {
            white: white.map(|value| value as f32),
            matrix: to_f32(&multiply(xyz_d50_to_linear_srgb(), &bradford(white, D50))),
        }
    }

    /// Converts pixels of L* (0..=100 as 0..=255), a* and b* (-128..=127 as 0..=255).
    pub(in crate::color) fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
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

    pub(in crate::color) fn convert_in_place(&self, data: &mut [u8]) -> Option<()> {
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
        let lab = [
            f32::from(l) * (100.0 / 255.0),
            f32::from(a) - 128.0,
            f32::from(b) - 128.0,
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
mod tests {
    use super::*;
    use crate::color::icc::curve::tests::{curv, para};
    use crate::color::icc::profile::tests::{build_profile, matrix_shaper_profile, xyz_tag};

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
            let lab = LabTransform::new(white);
            let mut output = [0; 6];
            lab.convert(&[255, 128, 128, 0, 128, 128], &mut output)
                .expect("converts");
            assert_eq!(output, [255, 255, 255, 0, 0, 0], "{white:?}");
        }
        // L* = 50 is sRGB 119 (linear luminance 0.1842).
        let mut gray = [128, 128, 128];
        LabTransform::new([0.9505, 1.0, 1.089])
            .convert_in_place(&mut gray)
            .expect("converts");
        assert_eq!(gray, [119, 119, 119]);
    }
}
