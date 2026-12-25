use self::curve::tests::{curv, para};
use self::profile::tests::{build_profile, matrix_shaper_profile};
use super::*;

const CGATS: &[u8] = include_bytes!("../../../../assets/icc/CGATS001Compat-v2-micro.icc");

/// The profile moxcms converted PDF `/Lab` colours with (the former `assets/LAB.icc`):
/// Lab data and PCS, `AToB0` with identity B curves only. moxcms ignored the white
/// point and `/Range`.
pub(in crate::interpreter::color) fn lab_identity_profile() -> Vec<u8> {
    let mut a2b0 = b"mAB \0\0\0\0".to_vec();
    a2b0.extend_from_slice(&[3, 3, 0, 0]);
    a2b0.extend_from_slice(&32u32.to_be_bytes());
    a2b0.extend_from_slice(&[0; 16]);
    for _ in 0..3 {
        a2b0.extend_from_slice(&para(0, &[1.0]));
    }
    build_profile(b"Lab ", b"Lab ", &[(b"A2B0", a2b0)])
}

/// A gray TRC, an RGB matrix/TRC, a CMYK `AToB0` and a Lab `AToB0` profile.
pub(in crate::interpreter::color) fn sample_profiles() -> [ICCProfile; 4] {
    let gray = build_profile(b"GRAY", b"XYZ ", &[(b"kTRC", curv(&[0x0100]))]);
    [
        ICCProfile::new(&gray, 1).expect("gray parses"),
        ICCProfile::new(&matrix_shaper_profile(), 3).expect("RGB parses"),
        ICCProfile::new(CGATS, 4).expect("CMYK parses"),
        ICCProfile::new(&lab_identity_profile(), 3).expect("Lab parses"),
    ]
}

fn with_device_model(mut data: Vec<u8>, model: &[u8; 4]) -> Vec<u8> {
    data[52..56].copy_from_slice(model);
    data
}

fn srgb_rgb_profile() -> ICCProfile {
    ICCProfile::new(&with_device_model(matrix_shaper_profile(), b"sRGB"), 3)
        .expect("profile parses")
}

#[test]
fn only_rgb_profiles_with_the_srgb_device_model_are_srgb() {
    assert!(srgb_rgb_profile().is_srgb());
    let rgb = ICCProfile::new(&matrix_shaper_profile(), 3).expect("profile parses");
    assert!(!rgb.is_srgb());

    let gray = build_profile(b"GRAY", b"XYZ ", &[(b"kTRC", curv(&[0x0100]))]);
    let gray = ICCProfile::new(&with_device_model(gray, b"sRGB"), 1).expect("gray parses");
    assert!(!gray.is_srgb());
    // Gray still converts through its TRC.
    let mut luma = [128];
    gray.to_luma(&mut luma).expect("converts");
    assert_eq!(luma, [188]);
    assert!(gray.convert_in_place(&mut [128]).is_none());

    let cmyk = with_device_model(CGATS.to_vec(), b"sRGB");
    let cmyk = ICCProfile::new(&cmyk, 4).expect("CMYK parses");
    assert!(!cmyk.is_srgb());
    let mut output = [0; 3];
    cmyk.convert(&[0, 0, 0, 255], &mut output)
        .expect("converts");
    assert!(output.iter().all(|value| *value < 64), "{output:?}");
}

fn holds_profile(profile: &ICCProfile) -> bool {
    profile
        .0
        .profile
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
}

#[test]
fn the_parsed_profile_is_dropped_once_the_transform_exists() {
    let cmyk = ICCProfile::new(CGATS, 4).expect("CMYK parses");
    assert!(holds_profile(&cmyk));
    let mut first = [0; 3];
    cmyk.convert(&[0, 255, 0, 0], &mut first).expect("converts");
    assert!(!holds_profile(&cmyk));
    // Later conversions use the transform alone.
    let mut second = [0; 3];
    cmyk.convert(&[0, 255, 0, 0], &mut second)
        .expect("converts");
    assert_eq!(first, second);
    // Replaced by DeviceRGB, sRGB profiles never build a transform.
    let srgb = srgb_rgb_profile();
    srgb.convert_in_place(&mut [1, 2, 3]).expect("converts");
    assert!(holds_profile(&srgb));
}

#[test]
fn srgb_profiles_keep_whole_rgb_pixels_in_place() {
    let srgb = srgb_rgb_profile();
    let mut pixels = [1, 2, 3, 4, 5, 6];
    srgb.convert_in_place(&mut pixels).expect("converts");
    assert_eq!(pixels, [1, 2, 3, 4, 5, 6]);
    assert!(srgb.convert_in_place(&mut [0; 4]).is_none());
}
