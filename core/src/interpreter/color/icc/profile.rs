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
pub(super) mod tests {
    use super::*;
    use crate::interpreter::color::icc::curve::tests::{curv, para};

    /// Builds a profile with the given header fields and tags.
    pub(in crate::interpreter::color::icc) fn build_profile(
        color_space: &[u8; 4],
        pcs: &[u8; 4],
        tags: &[(&[u8; 4], Vec<u8>)],
    ) -> Vec<u8> {
        let mut data = vec![0; TAG_TABLE_OFFSET];
        data[8] = 4;
        data[9] = 0x20;
        data[12..16].copy_from_slice(b"mntr");
        data[16..20].copy_from_slice(color_space);
        data[20..24].copy_from_slice(pcs);
        data[36..40].copy_from_slice(b"acsp");
        data[128..132].copy_from_slice(&(tags.len() as u32).to_be_bytes());
        let mut offset = TAG_TABLE_OFFSET + tags.len() * TAG_ENTRY_LEN;
        let mut body = Vec::new();
        for (signature, tag) in tags {
            data.extend_from_slice(*signature);
            data.extend_from_slice(&(offset as u32).to_be_bytes());
            data.extend_from_slice(&(tag.len() as u32).to_be_bytes());
            let padded = tag.len().next_multiple_of(4);
            body.extend_from_slice(tag);
            body.resize(body.len() + padded - tag.len(), 0);
            offset += padded;
        }
        data.extend_from_slice(&body);
        let len = data.len() as u32;
        data[0..4].copy_from_slice(&len.to_be_bytes());
        data
    }

    pub(in crate::interpreter::color::icc) fn xyz_tag(xyz: [f64; 3]) -> Vec<u8> {
        let mut tag = b"XYZ \0\0\0\0".to_vec();
        for value in xyz {
            tag.extend_from_slice(&((value * 65536.0).round() as i32).to_be_bytes());
        }
        tag
    }

    /// A matrix/TRC RGB profile with the sRGB colorants and gamma 2.2 curves.
    pub(in crate::interpreter::color::icc) fn matrix_shaper_profile() -> Vec<u8> {
        let gamma = para(0, &[2.2]);
        build_profile(
            b"RGB ",
            b"XYZ ",
            &[
                (b"rXYZ", xyz_tag([0.4361, 0.2225, 0.0139])),
                (b"gXYZ", xyz_tag([0.3851, 0.7169, 0.0971])),
                (b"bXYZ", xyz_tag([0.1431, 0.0606, 0.7141])),
                (b"rTRC", gamma.clone()),
                (b"gTRC", gamma.clone()),
                (b"bTRC", gamma),
            ],
        )
    }

    #[test]
    fn parses_a_matrix_shaper_profile() {
        let profile = Profile::parse(&matrix_shaper_profile()).expect("profile parses");
        assert_eq!(profile.color_space, DataColorSpace::Rgb);
        assert_eq!(profile.pcs, Pcs::Xyz);
        let DeviceToPcs::MatrixShaper { colorants, .. } = profile.device_to_pcs else {
            panic!("expected a matrix/TRC profile");
        };
        assert!((colorants[0][0] - 0.4361).abs() < 1e-4);
        assert!((colorants[2][2] - 0.7141).abs() < 1e-4);
        assert!((colorants[1][0] - 0.2225).abs() < 1e-4);
    }

    #[test]
    fn parses_a_gray_profile() {
        let data = build_profile(b"GRAY", b"XYZ ", &[(b"kTRC", curv(&[0x0100]))]);
        let profile = Profile::parse(&data).expect("profile parses");
        assert!(matches!(profile.device_to_pcs, DeviceToPcs::GrayTrc(_)));
    }

    #[test]
    fn rejects_incomplete_and_unsupported_profiles() {
        let gamma = para(0, &[2.2]);
        let missing_blue = build_profile(
            b"RGB ",
            b"XYZ ",
            &[
                (b"rXYZ", xyz_tag([0.4, 0.2, 0.0])),
                (b"gXYZ", xyz_tag([0.4, 0.7, 0.1])),
                (b"rTRC", gamma.clone()),
                (b"gTRC", gamma.clone()),
                (b"bTRC", gamma),
            ],
        );
        assert!(Profile::parse(&missing_blue).is_none());
        assert!(Profile::parse(&build_profile(b"CMYK", b"Lab ", &[])).is_none());
        assert!(Profile::parse(&build_profile(b"XYZ ", b"XYZ ", &[])).is_none());

        let mut link = matrix_shaper_profile();
        link[12..16].copy_from_slice(b"link");
        assert!(Profile::parse(&link).is_none());
        let mut version_5 = matrix_shaper_profile();
        version_5[8] = 5;
        assert!(Profile::parse(&version_5).is_none());
        let mut wrong_type = matrix_shaper_profile();
        let at = wrong_type
            .windows(4)
            .rposition(|window| window == b"para")
            .expect("has a curve");
        wrong_type[at..at + 4].copy_from_slice(b"text");
        assert!(Profile::parse(&wrong_type).is_none());
    }

    #[test]
    fn tag_counts_are_capped() {
        let gamma = para(0, &[2.2]);
        let with_tags = |count: usize| {
            let mut tags = vec![(b"kTRC", gamma.clone())];
            tags.resize(count, (b"zzzz", Vec::new()));
            build_profile(b"GRAY", b"XYZ ", &tags)
        };
        assert!(Profile::parse(&with_tags(MAX_TAG_COUNT)).is_some());
        assert!(Profile::parse(&with_tags(MAX_TAG_COUNT + 1)).is_none());
    }

    #[test]
    fn s15_fixed16_numbers_are_exact() {
        let read = |value: i32| read_s15_fixed16(&value.to_be_bytes(), 0);
        assert_eq!(read(i32::MAX), Some(32767.0 + 65535.0 / 65536.0));
        assert_eq!(read(i32::MIN), Some(-32768.0));
        assert_eq!(read(0x0001_0001), Some(1.0 + 1.0 / 65536.0));
        assert_eq!(read_s15_fixed16(&[0; 3], 0), None);
        assert_eq!(read_s15_fixed16(&[0; 4], usize::MAX), None);
    }

    #[test]
    fn matrix_shapers_yield_xyz_whatever_the_pcs() {
        let xyz = Profile::parse(&matrix_shaper_profile()).expect("profile parses");
        let mut lab_header = matrix_shaper_profile();
        lab_header[20..24].copy_from_slice(b"Lab ");
        let lab = Profile::parse(&lab_header).expect("profile parses");
        assert_eq!(lab.pcs, Pcs::Lab);
        let (
            DeviceToPcs::MatrixShaper { colorants, .. },
            DeviceToPcs::MatrixShaper {
                colorants: lab_colorants,
                ..
            },
        ) = (xyz.device_to_pcs, lab.device_to_pcs)
        else {
            panic!("expected matrix/TRC profiles");
        };
        assert_eq!(colorants, lab_colorants);
    }

    #[test]
    fn luts_other_than_a2b0_are_not_used() {
        let a2b1 = crate::interpreter::color::icc::lut::tests::lut16(4, 2, |_| [0; 3]);
        let cmyk = build_profile(b"CMYK", b"Lab ", &[(b"A2B1", a2b1.clone())]);
        assert!(Profile::parse(&cmyk).is_none());
        // An RGB profile falls back to its matrix/TRC, as LittleCMS does.
        let gamma = para(0, &[2.2]);
        let rgb = build_profile(
            b"RGB ",
            b"XYZ ",
            &[
                (b"A2B1", a2b1),
                (b"rXYZ", xyz_tag([0.4361, 0.2225, 0.0139])),
                (b"gXYZ", xyz_tag([0.3851, 0.7169, 0.0971])),
                (b"bXYZ", xyz_tag([0.1431, 0.0606, 0.7141])),
                (b"rTRC", gamma.clone()),
                (b"gTRC", gamma.clone()),
                (b"bTRC", gamma),
            ],
        );
        let profile = Profile::parse(&rgb).expect("profile parses");
        assert!(matches!(
            profile.device_to_pcs,
            DeviceToPcs::MatrixShaper { .. }
        ));
    }

    #[test]
    fn malformed_profiles_do_not_panic() {
        let valid = matrix_shaper_profile();
        for len in 0..valid.len() {
            let _ = Profile::parse(&valid[..len]);
        }
        // A tag count that the data does not back and tags pointing past the end.
        let mut huge_count = valid.clone();
        huge_count[128..132].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Profile::parse(&huge_count).is_none());
        let mut out_of_bounds = valid.clone();
        out_of_bounds[136..140].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Profile::parse(&out_of_bounds).is_none());
        // Every byte flipped in turn.
        for index in 0..valid.len() {
            let mut corrupted = valid.clone();
            corrupted[index] ^= 0xa5;
            let _ = Profile::parse(&corrupted);
        }
        // Pseudo-random bytes behind a valid header.
        let mut state = 0x1234_5678_u32;
        for _ in 0..64 {
            let mut data = valid[..TAG_TABLE_OFFSET].to_vec();
            for _ in 0..512 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                data.push((state >> 24) as u8);
            }
            data[128..132].copy_from_slice(&8u32.to_be_bytes());
            let _ = Profile::parse(&data);
        }
    }

    #[test]
    fn corrupted_lut_profiles_do_not_panic() {
        const CGATS: &[u8] = include_bytes!("../../../../assets/icc/CGATS001Compat-v2-micro.icc");
        assert!(Profile::parse(CGATS).is_some());
        let mut state = 0x9e37_79b9_u32;
        for _ in 0..2000 {
            let mut data = CGATS.to_vec();
            for _ in 0..4 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let index = (state >> 8) as usize % data.len();
                data[index] = (state >> 24) as u8;
            }
            let Some(profile) = Profile::parse(&data) else {
                continue;
            };
            if let DeviceToPcs::Lut(lut) = &profile.device_to_pcs {
                for input in [[0.0; 4], [1.0; 4], [0.3, 0.6, 0.1, 0.9]] {
                    let _ = lut.to_xyz(&input, profile.pcs, false);
                }
            }
        }
    }
}
