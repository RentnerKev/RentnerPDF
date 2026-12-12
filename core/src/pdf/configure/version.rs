use crate::pdf::icc::{GREY_V2, GREY_V4, IccMetadata, IccProfile, SRGB_V2, SRGB_V4};
use crate::pdf::image::BitsPerComponent;
use crate::pdf::writer::Pdf;

/// A PDF version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PdfVersion {
    /// PDF 1.4.
    Pdf14,
    /// PDF 1.5.
    Pdf15,
    /// PDF 1.6.
    Pdf16,
    /// PDF 1.7.
    #[default]
    Pdf17,
    /// PDF 2.0.
    Pdf20,
}

impl PdfVersion {
    /// The oldest supported version.
    pub const MIN: Self = Self::Pdf14;
    /// The newest supported version.
    pub const MAX: Self = Self::Pdf20;

    /// The version as `PDF 1.7`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf14 => "PDF 1.4",
            Self::Pdf15 => "PDF 1.5",
            Self::Pdf16 => "PDF 1.6",
            Self::Pdf17 => "PDF 1.7",
            Self::Pdf20 => "PDF 2.0",
        }
    }

    /// The version as the number XMP's `pdf:PDFVersion` holds, `1.7`.
    pub fn number(self) -> &'static str {
        match self {
            Self::Pdf14 => "1.4",
            Self::Pdf15 => "1.5",
            Self::Pdf16 => "1.6",
            Self::Pdf17 => "1.7",
            Self::Pdf20 => "2.0",
        }
    }

    /// The sRGB profile of this version: ICC v2 up to PDF 1.6, v4 from PDF 1.7.
    pub(crate) fn rgb_icc(self) -> IccProfile<3> {
        if self < Self::Pdf17 {
            (*SRGB_V2).clone()
        } else {
            (*SRGB_V4).clone()
        }
    }

    /// The grey profile of this version.
    pub(crate) fn grey_icc(self) -> IccProfile<1> {
        if self < Self::Pdf17 {
            (*GREY_V2).clone()
        } else {
            (*GREY_V4).clone()
        }
    }

    /// Whether a profile of this ICC version may be embedded.
    pub(crate) fn supports_icc(self, metadata: &IccMetadata) -> bool {
        let max_version = match self {
            Self::Pdf14 => (2, 3),
            Self::Pdf15 => (4, 0),
            Self::Pdf16 => (4, 1),
            Self::Pdf17 => (4, 2),
            Self::Pdf20 => (4, 3),
        };
        (metadata.major, metadata.minor) <= max_version
    }

    pub(crate) fn supports_bit_depth(self, bits_per_component: BitsPerComponent) -> bool {
        match bits_per_component {
            BitsPerComponent::Eight => true,
            BitsPerComponent::Sixteen => self >= Self::Pdf15,
        }
    }

    /// Whether the version defines the `/AF` key.
    pub(crate) fn specifies_associated_files(self) -> bool {
        self >= Self::Pdf20
    }

    pub(crate) fn set_version(self, pdf: &mut Pdf) {
        let (major, minor) = match self {
            Self::Pdf14 => (1, 4),
            Self::Pdf15 => (1, 5),
            Self::Pdf16 => (1, 6),
            Self::Pdf17 => (1, 7),
            Self::Pdf20 => (2, 0),
        };
        pdf.set_version(major, minor);
    }

    /// PDF 2.0 deprecates `/ProcSet`.
    pub(crate) fn deprecates_proc_sets(self) -> bool {
        self >= Self::Pdf20
    }

    /// PDF 2.0 deprecates `/CIDSet`.
    pub(crate) fn deprecates_cid_set(self) -> bool {
        self >= Self::Pdf20
    }
}
