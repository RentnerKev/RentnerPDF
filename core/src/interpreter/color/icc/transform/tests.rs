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
