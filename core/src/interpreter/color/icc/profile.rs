//! The ICC profile header and tag table (ICC.1 7.2, 7.3), and the device-to-PCS model a
//! profile describes.

use super::colorimetry::Matrix3;
use super::curve::Curve;
use super::lut::Lut;

/// Profiles beyond this size are rejected.
const MAX_PROFILE_LEN: usize = 16 << 20;

/// The header and the tag count.
const TAG_TABLE_OFFSET: usize = 132;
const TAG_ENTRY_LEN: usize = 12;

/// Profiles with more tags are rejected, which bounds the linear tag lookups. Real profiles
/// have a few dozen; LittleCMS rejects more than 100.
const MAX_TAG_COUNT: usize = 1024;

/// The data colour space of a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DataColorSpace {
    Gray,
    Rgb,
    Cmyk,
    Lab,
    /// Other colour spaces with three or four channels, such as `CMY ` or `4CLR`; they
    /// can only be converted through an `AToB0` tag.
    Other {
        channels: usize,
    },
}

impl DataColorSpace {
    fn from_signature(signature: &[u8]) -> Option<Self> {
        Some(match signature {
            b"GRAY" => Self::Gray,
            b"RGB " => Self::Rgb,
            b"CMYK" => Self::Cmyk,
            b"Lab " => Self::Lab,
            b"CMY " | b"3CLR" | b"YCbr" | b"Luv " | b"Yxy " | b"HSV " | b"HLS " => {
                Self::Other { channels: 3 }
            }
            b"4CLR" => Self::Other { channels: 4 },
            _ => return None,
        })
    }

    pub(super) fn channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb | Self::Lab => 3,
            Self::Cmyk => 4,
            Self::Other { channels } => channels,
        }
    }
}

/// The profile connection space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pcs {
    Xyz,
    Lab,
}

/// How device values reach the PCS.
#[derive(Debug, Clone)]
pub(super) enum DeviceToPcs {
    /// `kTRC`: the luminance of a gray profile.
    GrayTrc(Curve),
    /// `rTRC`/`gTRC`/`bTRC` followed by the colorant matrix of `rXYZ`/`gXYZ`/`bXYZ`.
    MatrixShaper {
        curves: Box<[Curve; 3]>,
        colorants: Matrix3,
    },
    /// The perceptual `AToB0` tag.
    Lut(Box<Lut>),
}

/// The parts of an ICC profile that the conversion to sRGB needs.
#[derive(Debug, Clone)]
pub(super) struct Profile {
    pub(super) color_space: DataColorSpace,
    pub(super) pcs: Pcs,
    pub(super) device_to_pcs: DeviceToPcs,
}

impl Profile {
    /// Parses a profile. Returns `None` for malformed or unsupported profiles.
    ///
    /// Like LittleCMS and moxcms with their default perceptual intent, `AToB0` takes
    /// precedence over the matrix/TRC and gray TRC models. Neither falls back to `AToB1`
    /// or `AToB2` without `AToB0` (which ICC.1 requires of LUT-based profiles), and
    /// neither does this.
    ///
    /// The matrix/TRC model yields XYZ whatever the header PCS says: ICC.1 allows it only
    /// with PCSXYZ, and LittleCMS reads it as XYZ for a PCSLAB header as well (converting
    /// the result to Lab), so such profiles keep their colorants instead of being rejected.
    pub(super) fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < TAG_TABLE_OFFSET
            || data.len() > MAX_PROFILE_LEN
            || data.get(36..40)? != b"acsp"
            // Versions 2 to 4; version 5 (iccMAX) has different semantics.
            || !(2..=4).contains(data.get(8)?)
        {
            return None;
        }
        // Device link and named colour profiles do not map device values to the PCS.
        if !matches!(
            data.get(12..16)?,
            b"scnr" | b"mntr" | b"prtr" | b"spac" | b"abst"
        ) {
            return None;
        }
        let color_space = DataColorSpace::from_signature(data.get(16..20)?)?;
        let pcs = match data.get(20..24)? {
            b"XYZ " => Pcs::Xyz,
            b"Lab " => Pcs::Lab,
            _ => return None,
        };
        let tags = TagTable::new(data)?;

        let device_to_pcs = if let Some(tag) = tags.find(b"A2B0") {
            DeviceToPcs::Lut(Box::new(Lut::parse(tag, color_space.channels())?))
        } else {
            match color_space {
                DataColorSpace::Gray => DeviceToPcs::GrayTrc(tags.curve(b"kTRC")?),
                DataColorSpace::Rgb => {
                    let curves = [b"rTRC", b"gTRC", b"bTRC"].map(|signature| tags.curve(signature));
                    let [Some(red), Some(green), Some(blue)] = curves else {
                        return None;
                    };
                    let [red_xyz, green_xyz, blue_xyz] =
                        [b"rXYZ", b"gXYZ", b"bXYZ"].map(|signature| tags.xyz(signature));
                    let columns = [red_xyz?, green_xyz?, blue_xyz?];
                    DeviceToPcs::MatrixShaper {
                        curves: Box::new([red, green, blue]),
                        colorants: core::array::from_fn(|row| columns.map(|xyz| xyz[row])),
                    }
                }
                _ => return None,
            }
        };

        Some(Self {
            color_space,
            pcs,
            device_to_pcs,
        })
    }
}

/// The tag table of a profile with validated bounds.
struct TagTable<'a> {
    data: &'a [u8],
    count: usize,
}

impl<'a> TagTable<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let count = usize::try_from(read_u32(data, 128)?).ok()?;
        if count > MAX_TAG_COUNT {
            return None;
        }
        let end = count
            .checked_mul(TAG_ENTRY_LEN)?
            .checked_add(TAG_TABLE_OFFSET)?;
        (end <= data.len()).then_some(Self { data, count })
    }

    /// The data of the first tag with `signature`, `None` if there is none. A tag that
    /// exceeds the profile yields no data, so parsing it fails.
    fn find(&self, signature: &[u8; 4]) -> Option<&'a [u8]> {
        let entry = (0..self.count)
            .map(|index| TAG_TABLE_OFFSET + index * TAG_ENTRY_LEN)
            .find(|entry| {
                self.data
                    .get(*entry..entry + 4)
                    .is_some_and(|candidate| candidate == signature)
            })?;
        let offset = usize::try_from(read_u32(self.data, entry + 4)?).ok()?;
        let len = usize::try_from(read_u32(self.data, entry + 8)?).ok()?;
        Some(
            offset
                .checked_add(len)
                .and_then(|end| self.data.get(offset..end))
                .unwrap_or_default(),
        )
    }

    fn curve(&self, signature: &[u8; 4]) -> Option<Curve> {
        Curve::parse(self.find(signature)?).map(|(curve, _)| curve)
    }

    /// An `XYZ ` tag with one value.
    fn xyz(&self, signature: &[u8; 4]) -> Option<[f64; 3]> {
        let tag = self.find(signature)?;
        if tag.get(0..4)? != b"XYZ " {
            return None;
        }
        let mut xyz = [0.0; 3];
        for (index, value) in xyz.iter_mut().enumerate() {
            *value = read_s15_fixed16(tag, 8 + 4 * index)?;
        }
        Some(xyz)
    }
}

pub(super) fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

pub(super) fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// An s15Fixed16Number, exactly.
pub(super) fn read_s15_fixed16(data: &[u8], offset: usize) -> Option<f64> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(f64::from(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])) / 65536.0)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
pub(super) mod tests;
