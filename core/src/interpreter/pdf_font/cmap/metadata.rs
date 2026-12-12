//! What a CMap declares about itself: its character collection and writing mode.

use super::CMapName;

/// The metadata a CMap file declares.
#[derive(Debug, Clone)]
pub(crate) struct Metadata {
    /// The character collection from `/CIDSystemInfo`, if it is complete.
    pub(crate) character_collection: Option<CharacterCollection>,
    /// The writing mode from `/WMode`.
    pub(crate) writing_mode: Option<WritingMode>,
}

/// A CID character collection identifying the character set and ordering.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CharacterCollection {
    /// The registry+ordering family.
    pub family: CidFamily,
    /// The supplement number.
    pub supplement: i32,
}

/// The registry+ordering family of a CID character collection.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CidFamily {
    /// Adobe-Japan1
    AdobeJapan1,
    /// Adobe-GB1
    AdobeGB1,
    /// Adobe-CNS1
    AdobeCNS1,
    /// Adobe-Korea1
    AdobeKorea1,
    /// Adobe-Identity
    AdobeIdentity,
    /// A non-predefined registry/ordering pair.
    Custom {
        /// The registry name.
        registry: Vec<u8>,
        /// The ordering name.
        ordering: Vec<u8>,
    },
}

impl CidFamily {
    /// Create a family from the raw registry and ordering strings.
    pub fn from_registry_ordering(registry: &[u8], ordering: &[u8]) -> Self {
        let custom = || Self::Custom {
            registry: registry.to_vec(),
            ordering: ordering.to_vec(),
        };

        if registry != b"Adobe" {
            return custom();
        }

        match ordering {
            b"Japan1" => Self::AdobeJapan1,
            b"GB1" => Self::AdobeGB1,
            b"CNS1" => Self::AdobeCNS1,
            b"Korea1" => Self::AdobeKorea1,
            b"Identity" => Self::AdobeIdentity,
            _ => custom(),
        }
    }

    /// Return the name of the predefined `UCS2` CMap of this family, which maps its CIDs
    /// to Unicode.
    pub fn ucs2_cmap(&self) -> Option<CMapName<'static>> {
        match self {
            Self::AdobeJapan1 => Some(CMapName::AdobeJapan1Ucs2),
            Self::AdobeGB1 => Some(CMapName::AdobeGb1Ucs2),
            Self::AdobeCNS1 => Some(CMapName::AdobeCns1Ucs2),
            Self::AdobeKorea1 => Some(CMapName::AdobeKorea1Ucs2),
            Self::AdobeIdentity | Self::Custom { .. } => None,
        }
    }
}

/// The writing mode of a CMap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WritingMode {
    /// Horizontal writing mode.
    #[default]
    Horizontal,
    /// Vertical writing mode.
    Vertical,
}
