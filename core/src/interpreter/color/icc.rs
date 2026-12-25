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
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

struct ICCColorRepr {
    number_components: usize,
    is_srgb: bool,
    is_lab: bool,
    /// The parsed profile until the transform is built from it. A LUT profile can hold a
    /// CLUT of up to 32 MiB, which the transform no longer needs.
    profile: Mutex<Option<Profile>>,
    /// Built on first use: profiles replaced by DeviceRGB or never painted with skip it.
    transform: OnceLock<Option<Transform>>,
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
            is_lab: parsed.color_space == DataColorSpace::Lab,
            profile: Mutex::new(Some(parsed)),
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
        self.0.is_lab
    }

    /// The transform, built on first use; the parsed profile is dropped then. `None` only
    /// if an earlier build panicked after taking the profile.
    fn transform(&self) -> Option<&Transform> {
        self.0
            .transform
            .get_or_init(|| {
                let profile = self
                    .0
                    .profile
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()?;
                Some(Transform::new(&profile))
            })
            .as_ref()
    }
}

impl ToRgb for ICCProfile {
    fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.transform()?.convert(input, output)
    }

    fn convert_in_place(&self, input: &mut [u8]) -> Option<()> {
        if self.is_srgb() {
            // sRGB to sRGB leaves whole RGB pixels unchanged.
            return (self.0.number_components == 3 && input.len().is_multiple_of(3)).then_some(());
        }
        self.transform()?.convert_in_place(input)
    }
}

impl ToLuma for ICCProfile {
    fn to_luma(&self, input: &mut [u8]) -> Option<()> {
        self.transform()?.to_luma(input)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
pub(super) mod tests;
