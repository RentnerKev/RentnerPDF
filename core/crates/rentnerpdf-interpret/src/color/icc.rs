//! ICC-based colour spaces, converted to sRGB by a first-party ICC engine.
//!
//! Supported are profiles of versions 2 to 4 with the data colour spaces gray, RGB, CMYK
//! and Lab (and other three- or four-channel spaces through `AToB0`), with an XYZ or Lab
//! PCS, through the perceptual `AToB0` tag (`mft1`, `mft2`, `mAB `), the matrix/TRC model
//! or the gray TRC. The destination is always sRGB.

mod colorimetry;
mod curve;
#[cfg(test)]
mod differential;
mod grid;
mod lut;
mod profile;
mod transform;

pub(super) use self::transform::{DEFAULT_LAB_RANGE, LabTransform};

use self::profile::{DataColorSpace, Profile};
use self::transform::Transform;
use super::{ToLuma, ToRgb};
use std::fmt::{Debug, Formatter};
use std::sync::{Arc, OnceLock};

struct ICCColorRepr {
    number_components: usize,
    is_srgb: bool,
    profile: Profile,
    /// Built on first use: profiles replaced by DeviceRGB or never painted with skip it.
    transform: OnceLock<Transform>,
}

#[derive(Clone)]
pub(crate) struct ICCProfile(Arc<ICCColorRepr>);

impl Debug for ICCProfile {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "ICCColor {{..}}")
    }
}

impl ICCProfile {
    /// Parses a profile for a colour space with `number_components` components. Returns
    /// `None` for malformed or unsupported profiles and for a component count that does
    /// not match the profile.
    pub(super) fn new(profile: &[u8], number_components: usize) -> Option<Self> {
        const SRGB_MARKER: &[u8] = b"sRGB";

        let parsed = Profile::parse(profile)?;
        if parsed.color_space.channels() != number_components {
            return None;
        }
        // The device model alone does not make a profile sRGB: some gray or CMYK profiles
        // carry it as well.
        let is_srgb = parsed.color_space == DataColorSpace::Rgb
            && profile
                .get(52..56)
                .is_some_and(|device_model| device_model == SRGB_MARKER);

        Some(Self(Arc::new(ICCColorRepr {
            number_components,
            is_srgb,
            profile: parsed,
            transform: OnceLock::new(),
        })))
    }

    pub(super) fn number_components(&self) -> usize {
        self.0.number_components
    }

    /// Whether this is an RGB profile with the device model `sRGB`; such colour spaces are
    /// treated as DeviceRGB.
    pub(super) fn is_srgb(&self) -> bool {
        self.0.is_srgb
    }

    /// Whether the device values are CIE L*a*b*, encoded like the PDF `/Lab` space.
    pub(super) fn is_lab(&self) -> bool {
        self.0.profile.color_space == DataColorSpace::Lab
    }

    fn transform(&self) -> &Transform {
        self.0
            .transform
            .get_or_init(|| Transform::new(&self.0.profile))
    }
}

impl ToRgb for ICCProfile {
    fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.transform().convert(input, output)
    }

    fn convert_in_place(&self, input: &mut [u8]) -> Option<()> {
        if self.is_srgb() {
            // sRGB to sRGB leaves whole RGB pixels unchanged.
            return (self.0.number_components == 3 && input.len().is_multiple_of(3)).then_some(());
        }
        self.transform().convert_in_place(input)
    }
}

impl ToLuma for ICCProfile {
    fn to_luma(&self, input: &mut [u8]) -> Option<()> {
        self.transform().to_luma(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use self::curve::tests::curv;
    use self::profile::tests::{build_profile, matrix_shaper_profile};

    const CGATS: &[u8] = include_bytes!("../../assets/CGATS001Compat-v2-micro.icc");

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
        cmyk.convert(&[0, 0, 0, 255], &mut output).expect("converts");
        assert!(output.iter().all(|value| *value < 64), "{output:?}");
    }

    #[test]
    fn srgb_profiles_keep_whole_rgb_pixels_in_place() {
        let srgb = srgb_rgb_profile();
        let mut pixels = [1, 2, 3, 4, 5, 6];
        srgb.convert_in_place(&mut pixels).expect("converts");
        assert_eq!(pixels, [1, 2, 3, 4, 5, 6]);
        assert!(srgb.convert_in_place(&mut [0; 4]).is_none());
    }
}
