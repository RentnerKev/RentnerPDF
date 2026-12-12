//! Multi-dimensional ICC transforms from device values to the PCS: `mft1` (lut8Type),
//! `mft2` (lut16Type) and `mAB ` (lutAtoBType), ICC.1 10.10–10.12.

use super::colorimetry::{D50, clamp_unit, lab_to_xyz};
use super::curve::Curve;
use super::profile::{Pcs, read_s15_fixed16, read_u16, read_u32};

/// The most input channels of a supported profile (CMYK).
pub(super) const MAX_INPUTS: usize = 4;

/// The largest colour lookup table accepted, in values (nodes × 3 outputs).
const MAX_CLUT_VALUES: usize = 1 << 24;

/// The legacy 16-bit Lab encoding of `mft2` maps L* = 100 to 0xFF00 instead of 0xFFFF.
const LEGACY_LAB_SCALE: f32 = 65535.0 / 65280.0;

/// Normalised PCS XYZ: 1.0 encodes 1 + 32767/32768 (u1Fixed15Number).
const PCS_XYZ_SCALE: f32 = 65535.0 / 32768.0;

/// A device-to-PCS transform with three outputs: input curves, a colour lookup table,
/// matrix curves with a matrix (`mAB ` only) and output curves.
#[derive(Debug, Clone)]
pub(super) struct Lut {
    input_curves: Vec<Curve>,
    clut: Option<Clut>,
    matrix_curves: Vec<Curve>,
    matrix: Option<[f32; 12]>,
    output_curves: Vec<Curve>,
    /// `mft2` encodes Lab with the legacy 16-bit encoding, also in version 4 profiles.
    legacy_lab: bool,
}

/// A colour lookup table with three outputs, interpolated multilinearly.
#[derive(Debug, Clone)]
struct Clut {
    inputs: usize,
    points: [usize; MAX_INPUTS],
    /// Node strides; the first input varies slowest.
    strides: [usize; MAX_INPUTS],
    /// Three values per node, normalised to 0..=65535.
    values: Box<[u16]>,
}

impl Lut {
    /// Parses an `AToB` tag for a profile with `inputs` device channels.
    pub(super) fn parse(tag: &[u8], inputs: usize) -> Option<Self> {
        if !(1..=MAX_INPUTS).contains(&inputs)
            || usize::from(*tag.get(8)?) != inputs
            || *tag.get(9)? != 3
        {
            return None;
        }
        match tag.get(0..4)? {
            b"mft1" => parse_lut8_or_lut16(tag, inputs, SampleWidth::One),
            b"mft2" => parse_lut8_or_lut16(tag, inputs, SampleWidth::Two),
            b"mAB " => parse_lut_a_to_b(tag, inputs),
            _ => None,
        }
    }

    /// Evaluates the transform for normalised device values and decodes the PCS result to
    /// XYZ relative to the D50 PCS white. `lab_input` marks Lab device values, which `mft2`
    /// expects in the legacy encoding as well.
    pub(super) fn to_xyz(&self, input: &[f32], pcs: Pcs, lab_input: bool) -> [f32; 3] {
        let inputs = input.len().min(MAX_INPUTS);
        let mut values = [0.0; MAX_INPUTS];
        for (channel, (value, device)) in values.iter_mut().zip(input).enumerate() {
            let device = if self.legacy_lab && lab_input {
                device / LEGACY_LAB_SCALE
            } else {
                *device
            };
            *value = self
                .input_curves
                .get(channel)
                .map_or(device, |curve| curve.eval(device));
        }

        let mut pcs_values = match &self.clut {
            Some(clut) => clut.eval(&values[..inputs]),
            None => [values[0], values[1], values[2]],
        };
        if !self.matrix_curves.is_empty() {
            apply_curves(&self.matrix_curves, &mut pcs_values);
        }
        if let Some(m) = &self.matrix {
            pcs_values = core::array::from_fn(|row| {
                m[3 * row] * pcs_values[0]
                    + m[3 * row + 1] * pcs_values[1]
                    + m[3 * row + 2] * pcs_values[2]
                    + m[9 + row]
            });
        }
        apply_curves(&self.output_curves, &mut pcs_values);

        match pcs {
            Pcs::Xyz => pcs_values.map(|value| value * PCS_XYZ_SCALE),
            Pcs::Lab => {
                let scale = if self.legacy_lab {
                    LEGACY_LAB_SCALE
                } else {
                    1.0
                };
                let [l, a, b] = pcs_values.map(|value| value * scale);
                let lab = [l * 100.0, a * 255.0 - 128.0, b * 255.0 - 128.0];
                lab_to_xyz(lab, D50.map(|value| value as f32))
            }
        }
    }
}

fn apply_curves(curves: &[Curve], values: &mut [f32; 3]) {
    for (value, curve) in values.iter_mut().zip(curves) {
        *value = curve.eval(*value);
    }
}

impl Clut {
    fn new(inputs: usize, points: [usize; MAX_INPUTS], values: Box<[u16]>) -> Option<Self> {
        let mut strides = [0; MAX_INPUTS];
        let mut nodes = 1usize;
        for index in (0..inputs).rev() {
            if points[index] < 2 {
                return None;
            }
            strides[index] = nodes;
            nodes = nodes.checked_mul(points[index])?;
        }
        (nodes.checked_mul(3)? == values.len()).then_some(Self {
            inputs,
            points,
            strides,
            values,
        })
    }

    fn eval(&self, input: &[f32]) -> [f32; 3] {
        let mut base = 0;
        let mut fractions = [0.0; MAX_INPUTS];
        for (dimension, value) in input.iter().enumerate().take(self.inputs) {
            let last = self.points[dimension] - 1;
            let position = clamp_unit(*value) * last as f32;
            let index = (position as usize).min(last - 1);
            fractions[dimension] = position - index as f32;
            base += index * self.strides[dimension];
        }

        let mut output = [0.0; 3];
        for corner in 0..(1usize << self.inputs) {
            let mut weight = 1.0;
            let mut node = base;
            for (dimension, fraction) in fractions.iter().enumerate().take(self.inputs) {
                if (corner >> dimension) & 1 == 1 {
                    weight *= fraction;
                    node += self.strides[dimension];
                } else {
                    weight *= 1.0 - fraction;
                }
            }
            if weight == 0.0 {
                continue;
            }
            for (channel, output) in output.iter_mut().enumerate() {
                *output += weight * f32::from(self.values[3 * node + channel]);
            }
        }
        output.map(|value| value / 65535.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SampleWidth {
    One,
    Two,
}

impl SampleWidth {
    fn bytes(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }
}

/// Reads `count` samples of `width` at `offset`, scaled to 0..=65535.
fn read_samples(
    data: &[u8],
    offset: usize,
    count: usize,
    width: SampleWidth,
) -> Option<Box<[u16]>> {
    let end = count.checked_mul(width.bytes())?.checked_add(offset)?;
    let bytes = data.get(offset..end)?;
    Some(match width {
        SampleWidth::One => bytes.iter().map(|value| u16::from(*value) * 257).collect(),
        SampleWidth::Two => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect(),
    })
}

/// Reads `channels` tables of `entries` (at least two) samples each as curves; returns them
/// and the offset after the tables.
fn read_tables(
    data: &[u8],
    offset: usize,
    channels: usize,
    entries: usize,
    width: SampleWidth,
) -> Option<(Vec<Curve>, usize)> {
    // `chunks_exact` panics on zero, and a curve needs two samples.
    if entries < 2 {
        return None;
    }
    let samples = read_samples(data, offset, channels.checked_mul(entries)?, width)?;
    let curves = samples
        .chunks_exact(entries)
        .map(|table| Curve::from_samples(table.iter().map(|v| f32::from(*v) / 65535.0).collect()))
        .collect::<Option<Vec<_>>>()?;
    Some((curves, offset + samples.len() * width.bytes()))
}

fn clut_values(points: &[usize]) -> Option<usize> {
    let values = points
        .iter()
        .try_fold(3usize, |values, points| values.checked_mul(*points))?;
    (values <= MAX_CLUT_VALUES).then_some(values)
}

/// `mft1` and `mft2`: input tables, CLUT, output tables. Their matrix only applies to XYZ
/// device values, which this engine does not accept, so it is ignored.
fn parse_lut8_or_lut16(tag: &[u8], inputs: usize, width: SampleWidth) -> Option<Lut> {
    let grid_points = usize::from(*tag.get(10)?);
    let (input_entries, output_entries, tables_offset) = match width {
        SampleWidth::One => (256, 256, 48),
        SampleWidth::Two => (
            usize::from(read_u16(tag, 48)?),
            usize::from(read_u16(tag, 50)?),
            52,
        ),
    };
    if !(2..=4096).contains(&input_entries) || !(2..=4096).contains(&output_entries) {
        return None;
    }

    let (input_curves, clut_offset) =
        read_tables(tag, tables_offset, inputs, input_entries, width)?;
    let mut points = [0; MAX_INPUTS];
    points[..inputs].fill(grid_points);
    let value_count = clut_values(&points[..inputs])?;
    let values = read_samples(tag, clut_offset, value_count, width)?;
    let clut = Clut::new(inputs, points, values)?;
    let output_offset = clut_offset + value_count * width.bytes();
    let (output_curves, _) = read_tables(tag, output_offset, 3, output_entries, width)?;

    Some(Lut {
        input_curves,
        clut: Some(clut),
        matrix_curves: Vec::new(),
        matrix: None,
        output_curves,
        legacy_lab: width == SampleWidth::Two,
    })
}

/// `mAB `: A curves, CLUT, M curves, matrix and B curves; only the B curves are required.
fn parse_lut_a_to_b(tag: &[u8], inputs: usize) -> Option<Lut> {
    let offset = |position| read_u32(tag, position).and_then(|value| usize::try_from(value).ok());
    let b_offset = offset(12)?;
    let matrix_offset = offset(16)?;
    let m_offset = offset(20)?;
    let clut_offset = offset(24)?;
    let a_offset = offset(28)?;

    if b_offset == 0 || (clut_offset == 0 && inputs != 3) {
        return None;
    }
    let output_curves = parse_curves(tag, b_offset, 3)?;
    let matrix_curves = match m_offset {
        0 => Vec::new(),
        _ => parse_curves(tag, m_offset, 3)?,
    };
    let input_curves = match a_offset {
        0 => Vec::new(),
        _ => parse_curves(tag, a_offset, inputs)?,
    };
    let matrix = match matrix_offset {
        0 => None,
        _ => {
            let mut matrix = [0.0; 12];
            for (index, value) in matrix.iter_mut().enumerate() {
                *value = read_s15_fixed16(tag, matrix_offset.checked_add(4 * index)?)? as f32;
            }
            Some(matrix)
        }
    };
    let clut = match clut_offset {
        0 => None,
        _ => {
            let mut points = [0; MAX_INPUTS];
            for (index, points) in points.iter_mut().enumerate().take(inputs) {
                *points = usize::from(*tag.get(clut_offset.checked_add(index)?)?);
            }
            let width = match tag.get(clut_offset.checked_add(16)?)? {
                1 => SampleWidth::One,
                2 => SampleWidth::Two,
                _ => return None,
            };
            let value_count = clut_values(&points[..inputs])?;
            let values = read_samples(tag, clut_offset.checked_add(20)?, value_count, width)?;
            Some(Clut::new(inputs, points, values)?)
        }
    };

    Some(Lut {
        input_curves,
        clut,
        matrix_curves,
        matrix,
        output_curves,
        legacy_lab: false,
    })
}

/// Parses `count` consecutive curves. Each one is padded to the next multiple of four bytes
/// from the start of the tag (ICC.1 10.12.1), which moxcms and LittleCMS skip the same way.
fn parse_curves(tag: &[u8], offset: usize, count: usize) -> Option<Vec<Curve>> {
    let mut position = offset;
    let mut curves = Vec::with_capacity(count);
    for _ in 0..count {
        let (curve, len) = Curve::parse(tag.get(position..)?)?;
        curves.push(curve);
        position = position.checked_add(len)?.checked_next_multiple_of(4)?;
    }
    Some(curves)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
pub(super) mod tests {
    use super::*;
    use crate::interpreter::color::icc::curve::tests::{curv, para};

    fn s15(value: f64) -> [u8; 4] {
        ((value * 65536.0).round() as i32).to_be_bytes()
    }

    /// An `mft1` or `mft2` tag with identity tables (256 or 2 entries) around a CLUT of
    /// `points` per dimension. `node` returns 16-bit values; `mft1` rounds them to 8 bits.
    fn lut8_or_16(
        width: SampleWidth,
        inputs: usize,
        points: u8,
        node: impl Fn(&[usize]) -> [u16; 3],
    ) -> Vec<u8> {
        let push = |tag: &mut Vec<u8>, value: u16| match width {
            SampleWidth::One => tag.push(((u32::from(value) * 255 + 32767) / 65535) as u8),
            SampleWidth::Two => tag.extend_from_slice(&value.to_be_bytes()),
        };
        let (mut tag, entries) = match width {
            SampleWidth::One => (b"mft1\0\0\0\0".to_vec(), 256u32),
            SampleWidth::Two => (b"mft2\0\0\0\0".to_vec(), 2),
        };
        let identity_table = |tag: &mut Vec<u8>| {
            for entry in 0..entries {
                push(tag, (entry * 65535 / (entries - 1)) as u16);
            }
        };
        tag.extend_from_slice(&[inputs as u8, 3, points, 0]);
        for index in 0..9 {
            tag.extend_from_slice(&s15(if index % 4 == 0 { 1.0 } else { 0.0 }));
        }
        if width == SampleWidth::Two {
            tag.extend_from_slice(&2u16.to_be_bytes());
            tag.extend_from_slice(&2u16.to_be_bytes());
        }
        for _ in 0..inputs {
            identity_table(&mut tag);
        }
        let nodes = usize::from(points).pow(inputs as u32);
        for index in 0..nodes {
            let mut coordinates = vec![0; inputs];
            let mut rest = index;
            for coordinate in coordinates.iter_mut().rev() {
                *coordinate = rest % usize::from(points);
                rest /= usize::from(points);
            }
            for value in node(&coordinates) {
                push(&mut tag, value);
            }
        }
        for _ in 0..3 {
            identity_table(&mut tag);
        }
        tag
    }

    /// An `mft2` tag with identity tables around a CLUT of `points` per dimension.
    pub(in crate::interpreter::color::icc) fn lut16(
        inputs: usize,
        points: u8,
        node: impl Fn(&[usize]) -> [u16; 3],
    ) -> Vec<u8> {
        lut8_or_16(SampleWidth::Two, inputs, points, node)
    }

    /// An `mft1` tag with identity tables around a CLUT of `points` per dimension.
    pub(in crate::interpreter::color::icc) fn lut8(
        inputs: usize,
        points: u8,
        node: impl Fn(&[usize]) -> [u16; 3],
    ) -> Vec<u8> {
        lut8_or_16(SampleWidth::One, inputs, points, node)
    }

    fn assert_close(actual: [f32; 3], expected: [f32; 3], tolerance: f32) {
        for (actual_value, expected_value) in actual.iter().zip(expected) {
            assert!(
                (actual_value - expected_value).abs() < tolerance,
                "{actual:?} vs {expected:?}"
            );
        }
    }

    #[test]
    fn lut16_interpolates_its_clut_multilinearly() {
        // Output = the normalised input coordinates, with PCS XYZ scaling undone.
        let tag = lut16(3, 3, |c| [c[0], c[1], c[2]].map(|v| (v * 0x7fff) as u16));
        let lut = Lut::parse(&tag, 3).expect("lut16 parses");
        let xyz = lut.to_xyz(&[0.25, 0.5, 1.0], Pcs::Xyz, false);
        let expected = [0.25, 0.5, 1.0].map(|v: f32| v * 2.0 * 32767.0 / 65535.0 * PCS_XYZ_SCALE);
        assert_close(xyz, expected, 1e-4);
    }

    #[test]
    fn lut8_interpolates_its_8_bit_tables_and_clut() {
        let node = |c: &[usize]| [c[0], c[1], c[2]].map(|v| (v * 0x7fff) as u16);
        let eight = Lut::parse(&lut8(3, 3, node), 3).expect("lut8 parses");
        let sixteen = Lut::parse(&lut16(3, 3, node), 3).expect("lut16 parses");
        for input in [[0.25, 0.5, 1.0], [0.0; 3], [1.0, 0.1, 0.7]] {
            // The 8-bit nodes and tables differ by at most half a step from the 16-bit
            // ones, scaled by the PCS XYZ encoding.
            assert_close(
                eight.to_xyz(&input, Pcs::Xyz, false),
                sixteen.to_xyz(&input, Pcs::Xyz, false),
                1.5 / 255.0 * PCS_XYZ_SCALE,
            );
        }
        // mft1 has no legacy Lab encoding: 0xFF is L* = 100.
        let white = lut8(4, 2, |_| [0xffff, 0x8080, 0x8080]);
        let lut = Lut::parse(&white, 4).expect("lut8 parses");
        assert!(!lut.legacy_lab);
        assert_close(
            lut.to_xyz(&[0.0; 4], Pcs::Lab, false),
            D50.map(|v| v as f32),
            1e-4,
        );
    }

    #[test]
    fn lut16_lab_uses_the_legacy_encoding() {
        // White in the legacy encoding: L* = 0xFF00, a* = b* = 0x8000.
        let tag = lut16(4, 2, |_| [0xff00, 0x8000, 0x8000]);
        let lut = Lut::parse(&tag, 4).expect("lut16 parses");
        let xyz = lut.to_xyz(&[0.0; 4], Pcs::Lab, false);
        assert_close(xyz, D50.map(|v| v as f32), 1e-4);
    }

    #[test]
    fn lut_a_to_b_applies_all_stages() {
        // B curves only: identity in PCS Lab.
        let mut tag = b"mAB \0\0\0\0".to_vec();
        tag.extend_from_slice(&[3, 3, 0, 0]);
        let header_end = 32u32;
        tag.extend_from_slice(&header_end.to_be_bytes()); // B
        tag.extend_from_slice(&[0; 16]); // matrix, M, CLUT, A
        for _ in 0..3 {
            tag.extend_from_slice(&curv(&[]));
        }
        let lut = Lut::parse(&tag, 3).expect("mAB parses");
        let xyz = lut.to_xyz(&[1.0, 128.0 / 255.0, 128.0 / 255.0], Pcs::Lab, false);
        assert_close(xyz, D50.map(|v| v as f32), 1e-4);

        // A curves (gamma 2), a 2-point CLUT swapping the first two channels, M curves,
        // a matrix that halves and offsets, B curves.
        let mut tag = b"mAB \0\0\0\0".to_vec();
        tag.extend_from_slice(&[3, 3, 0, 0]);
        let mut body = Vec::new();
        let b_offset = 32 + body.len();
        for _ in 0..3 {
            body.extend_from_slice(&curv(&[]));
        }
        let matrix_offset = 32 + body.len();
        for value in [0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.25, 0.0, 0.0] {
            body.extend_from_slice(&s15(value));
        }
        let m_offset = 32 + body.len();
        for _ in 0..3 {
            body.extend_from_slice(&para(0, &[1.0]));
        }
        let clut_offset = 32 + body.len();
        body.extend_from_slice(&[2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
        for index in 0..8usize {
            let [r, g, b] = [(index >> 2) & 1, (index >> 1) & 1, index & 1].map(|v| v as u8 * 255);
            body.extend_from_slice(&[g, r, b]);
        }
        let a_offset = 32 + body.len();
        for _ in 0..3 {
            body.extend_from_slice(&para(0, &[2.0]));
        }
        for offset in [b_offset, matrix_offset, m_offset, clut_offset, a_offset] {
            tag.extend_from_slice(&(offset as u32).to_be_bytes());
        }
        tag.extend_from_slice(&body);
        let lut = Lut::parse(&tag, 3).expect("mAB parses");
        let xyz = lut.to_xyz(&[0.5, 1.0, 0.0], Pcs::Xyz, false);
        // A: [0.25, 1, 0] -> CLUT: [1, 0.25, 0] -> matrix: [0.75, 0.125, 0].
        assert_close(xyz, [0.75, 0.125, 0.0].map(|v| v * PCS_XYZ_SCALE), 1e-4);
    }

    #[test]
    fn mab_curves_are_padded_to_four_bytes() {
        // Three-entry `curv` tables take 18 bytes, padded to 20 within the tag.
        let tables: [[u16; 3]; 3] = [
            [0, 0x4000, 0xffff],
            [0, 0xc000, 0xffff],
            [0, 0x8000, 0xffff],
        ];
        let mut tag = b"mAB \0\0\0\0".to_vec();
        tag.extend_from_slice(&[3, 3, 0, 0]);
        tag.extend_from_slice(&32u32.to_be_bytes());
        tag.extend_from_slice(&[0; 16]);
        for table in tables {
            let curve = curv(&table);
            assert_eq!(curve.len(), 18);
            tag.extend_from_slice(&curve);
            tag.extend_from_slice(&[0; 2]);
        }
        let lut = Lut::parse(&tag, 3).expect("mAB parses");
        let xyz = lut.to_xyz(&[0.5; 3], Pcs::Xyz, false);
        let expected =
            [0x4000, 0xc000, 0x8000].map(|v: u16| f32::from(v) / 65535.0 * PCS_XYZ_SCALE);
        assert_close(xyz, expected, 1e-4);

        // Without the padding the second curve starts at the wrong place.
        let mut unpadded = tag[..32].to_vec();
        for table in tables {
            unpadded.extend_from_slice(&curv(&table));
        }
        assert!(Lut::parse(&unpadded, 3).is_none());
    }

    #[test]
    fn lut16_lab_input_uses_the_legacy_encoding() {
        // An identity in the legacy encoding: Lab in, the same Lab out.
        let tag = lut16(3, 2, |c| [c[0], c[1], c[2]].map(|v| (v * 0xffff) as u16));
        let lut = Lut::parse(&tag, 3).expect("lut16 parses");
        let d50 = D50.map(|v| v as f32);
        // L* = 100, a* = b* = 0 in the v4 encoding of 8-bit device values.
        let white = [1.0, 128.0 / 255.0, 128.0 / 255.0];
        assert_close(lut.to_xyz(&white, Pcs::Lab, true), d50, 1e-4);
        for lab in [[50.0, 20.0, -30.0], [90.0, -60.0, 40.0], [5.0, 0.0, 0.0]] {
            let [l, a, b]: [f32; 3] = lab;
            let input = [l / 100.0, (a + 128.0) / 255.0, (b + 128.0) / 255.0];
            assert_close(
                lut.to_xyz(&input, Pcs::Lab, true),
                lab_to_xyz(lab, d50),
                1e-4,
            );
        }
        // Read as v4 values, the input would leave the range of the table at white.
        let unscaled = lut.to_xyz(&white, Pcs::Lab, false);
        assert!(unscaled[1] > 1.005, "{unscaled:?}");
    }

    #[test]
    fn mab_clut_supports_different_grid_sizes() {
        let points = [2u8, 3, 4];
        let mut tag = b"mAB \0\0\0\0".to_vec();
        tag.extend_from_slice(&[3, 3, 0, 0]);
        let mut body = Vec::new();
        for _ in 0..3 {
            body.extend_from_slice(&curv(&[]));
        }
        let clut_offset = 32 + body.len();
        let mut grid = [0u8; 20];
        grid[..3].copy_from_slice(&points);
        grid[16] = 2;
        body.extend_from_slice(&grid);
        for i in 0..2u32 {
            for j in 0..3u32 {
                for k in 0..4u32 {
                    for value in [i * 65535, j * 65535 / 2, k * 65535 / 3] {
                        body.extend_from_slice(&(value as u16).to_be_bytes());
                    }
                }
            }
        }
        tag.extend_from_slice(&32u32.to_be_bytes());
        tag.extend_from_slice(&[0; 8]);
        tag.extend_from_slice(&(clut_offset as u32).to_be_bytes());
        tag.extend_from_slice(&[0; 4]);
        tag.extend_from_slice(&body);
        let lut = Lut::parse(&tag, 3).expect("mAB parses");
        let input = [0.3, 0.6, 0.9];
        let xyz = lut.to_xyz(&input, Pcs::Xyz, false);
        assert_close(xyz, input.map(|v| v * PCS_XYZ_SCALE), 1e-4);
    }

    #[test]
    fn malformed_luts_are_rejected() {
        let valid = lut16(3, 2, |_| [0; 3]);
        assert!(Lut::parse(&valid, 3).is_some());
        // Channel count mismatch, truncation, a degenerate grid and unknown types.
        assert!(Lut::parse(&valid, 4).is_none());
        for len in [0, 8, 47, 52, valid.len() - 1] {
            assert!(Lut::parse(&valid[..len], 3).is_none(), "{len}");
        }
        let mut one_point = valid.clone();
        one_point[10] = 1;
        assert!(Lut::parse(&one_point, 3).is_none());
        let mut unknown = valid.clone();
        unknown[..4].copy_from_slice(b"mBA ");
        assert!(Lut::parse(&unknown, 3).is_none());
        // A huge grid that the data does not back.
        let mut huge = valid;
        huge[10] = 255;
        assert!(Lut::parse(&huge, 3).is_none());
        // mAB without B curves, and with offsets past the end.
        let mut mab = b"mAB \0\0\0\0".to_vec();
        mab.extend_from_slice(&[3, 3, 0, 0]);
        mab.extend_from_slice(&[0; 20]);
        assert!(Lut::parse(&mab, 3).is_none());
        mab[12..16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Lut::parse(&mab, 3).is_none());
    }
}
