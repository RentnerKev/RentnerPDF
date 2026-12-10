//! ICC profiles and the ICC-based colour spaces that use them.

use std::sync::{Arc, LazyLock};

use crate::deflate::encode_zlib;
use crate::hash::Prehashed;
use crate::serialize::{Cacheable, Section, Serializer};
use crate::writer::{Finish, Name, Ref};

/// The colour space a profile describes.
#[derive(Clone, Copy, Hash, Debug, Eq, PartialEq)]
pub(crate) enum IccColorSpace {
    Xyz,
    Lab,
    Luv,
    Ycbr,
    Yxy,
    Lms,
    Rgb,
    Gray,
    Hsv,
    Hls,
    Cmyk,
    Cmy,
    OneClr,
    ThreeClr,
    FourClr,
}

impl IccColorSpace {
    pub(crate) fn num_components(self) -> u8 {
        match self {
            Self::Gray | Self::OneClr => 1,
            Self::Cmyk | Self::FourClr => 4,
            _ => 3,
        }
    }

    fn from_signature(signature: u32) -> Option<Self> {
        Some(match signature {
            0x5859_5A20 => Self::Xyz,
            0x4C61_6220 => Self::Lab,
            0x4C75_7620 => Self::Luv,
            0x5943_6272 => Self::Ycbr,
            0x5978_7920 => Self::Yxy,
            0x4C4D_5320 => Self::Lms,
            0x5247_4220 => Self::Rgb,
            0x4752_4159 => Self::Gray,
            0x4853_5620 => Self::Hsv,
            0x484C_5320 => Self::Hls,
            0x434D_594B => Self::Cmyk,
            0x434D_5920 => Self::Cmy,
            0x3143_4C52 => Self::OneClr,
            0x3343_4C52 => Self::ThreeClr,
            0x3443_4C52 => Self::FourClr,
            _ => return None,
        })
    }
}

/// The version and colour space read from a profile header.
#[derive(Clone, Copy, Hash, Debug, Eq, PartialEq)]
pub(crate) struct IccMetadata {
    pub(crate) major: u8,
    pub(crate) minor: u8,
    pub(crate) color_space: IccColorSpace,
}

impl IccMetadata {
    fn from_data(data: &[u8]) -> Option<Self> {
        let major = *data.get(8)?;
        let minor = *data.get(9)? >> 4;
        let signature = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        Some(Self {
            major,
            minor,
            color_space: IccColorSpace::from_signature(signature)?,
        })
    }
}

#[derive(Debug, Hash, PartialEq, Eq)]
struct Repr {
    /// The profile, already zlib-compressed.
    data: Vec<u8>,
    metadata: IccMetadata,
}

/// An ICC profile with `C` colour components.
#[derive(Debug, Eq, PartialEq, Hash, Clone)]
pub struct IccProfile<const C: u8>(Arc<Prehashed<Repr>>);

impl<const C: u8> IccProfile<C> {
    /// Reads a profile; `None` if its header cannot be read or it has another number of
    /// components than `C`.
    pub fn new(data: &[u8]) -> Option<Self> {
        let metadata = IccMetadata::from_data(data)?;
        (metadata.color_space.num_components() == C).then(|| {
            Self(Arc::new(Prehashed::new(Repr {
                data: encode_zlib(data),
                metadata,
            })))
        })
    }

    fn built_in(data: &[u8], fallback: IccMetadata) -> Self {
        let metadata = IccMetadata::from_data(data).unwrap_or(fallback);
        Self(Arc::new(Prehashed::new(Repr {
            data: encode_zlib(data),
            metadata,
        })))
    }

    pub(crate) fn metadata(&self) -> &IccMetadata {
        &self.0.metadata
    }
}

impl<const C: u8> Cacheable for IccProfile<C> {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let stream = ser.filter_stream_deflated(&self.0.data);
        let mut chunk = ser.new_chunk();
        let mut profile = chunk.icc_profile(root, stream.data());
        profile
            .n(i32::from(C))
            .range([0.0, 1.0].repeat(usize::from(C)));
        stream.write_filters(&mut profile);
        profile.finish();
        ser.chunk(Section::IccProfiles).extend(&chunk);
    }
}

/// A profile of any of the supported component counts.
#[derive(Debug, Eq, PartialEq, Hash, Clone)]
pub(crate) enum GenericIccProfile {
    Luma(IccProfile<1>),
    Rgb(IccProfile<3>),
    Cmyk(IccProfile<4>),
}

impl GenericIccProfile {
    pub(crate) fn metadata(&self) -> &IccMetadata {
        match self {
            Self::Luma(profile) => profile.metadata(),
            Self::Rgb(profile) => profile.metadata(),
            Self::Cmyk(profile) => profile.metadata(),
        }
    }
}

/// An `[/ICCBased profile]` colour space.
#[derive(Debug, Eq, PartialEq, Hash, Clone)]
pub(crate) struct IccBasedColorSpace<const C: u8>(pub(crate) IccProfile<C>);

impl<const C: u8> Cacheable for IccBasedColorSpace<C> {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let profile = ser.register(self.0);
        let mut array = ser.chunk(Section::ColorSpaces).indirect(root).array();
        array.item(Name(b"ICCBased"));
        array.item(profile);
        array.finish();
    }
}

impl GenericIccProfile {
    /// Registers the profile as an `ICCBased` colour space.
    pub(crate) fn register_color_space(self, ser: &mut Serializer) -> Ref {
        match self {
            Self::Luma(profile) => ser.register(IccBasedColorSpace(profile)),
            Self::Rgb(profile) => ser.register(IccBasedColorSpace(profile)),
            Self::Cmyk(profile) => ser.register(IccBasedColorSpace(profile)),
        }
    }
}

const SRGB_V4_DATA: &[u8] = include_bytes!("../../../vendor/krilla/icc/sRGB-v4.icc");
const SRGB_V2_DATA: &[u8] = include_bytes!("../../../vendor/krilla/icc/sRGB-v2-magic.icc");
const GREY_V4_DATA: &[u8] = include_bytes!("../../../vendor/krilla/icc/sGrey-v4.icc");
const GREY_V2_DATA: &[u8] = include_bytes!("../../../vendor/krilla/icc/sGrey-v2-magic.icc");

const fn meta(major: u8, minor: u8, color_space: IccColorSpace) -> IccMetadata {
    IccMetadata {
        major,
        minor,
        color_space,
    }
}

/// The sRGB profile in ICC version 4.
pub(crate) static SRGB_V4: LazyLock<IccProfile<3>> =
    LazyLock::new(|| IccProfile::built_in(SRGB_V4_DATA, meta(4, 2, IccColorSpace::Rgb)));
/// The sRGB profile in ICC version 2.
pub(crate) static SRGB_V2: LazyLock<IccProfile<3>> =
    LazyLock::new(|| IccProfile::built_in(SRGB_V2_DATA, meta(2, 1, IccColorSpace::Rgb)));
/// The grey profile in ICC version 4.
pub(crate) static GREY_V4: LazyLock<IccProfile<1>> =
    LazyLock::new(|| IccProfile::built_in(GREY_V4_DATA, meta(4, 2, IccColorSpace::Gray)));
/// The grey profile in ICC version 2.
pub(crate) static GREY_V2: LazyLock<IccProfile<1>> =
    LazyLock::new(|| IccProfile::built_in(GREY_V2_DATA, meta(2, 1, IccColorSpace::Gray)));
