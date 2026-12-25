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
pub(super) mod tests;
