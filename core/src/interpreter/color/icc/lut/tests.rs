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
    let expected = [0x4000, 0xc000, 0x8000].map(|v: u16| f32::from(v) / 65535.0 * PCS_XYZ_SCALE);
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
