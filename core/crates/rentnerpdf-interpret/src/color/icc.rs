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
        let is_srgb = profile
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

    /// Whether the profile's device model is `sRGB`; such colour spaces are treated as
    /// DeviceRGB.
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
            return Some(());
        }
        self.transform().convert_in_place(input)
    }
}

impl ToLuma for ICCProfile {
    fn to_luma(&self, input: &mut [u8]) -> Option<()> {
        self.transform().to_luma(input)
    }
}
