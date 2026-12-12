//! The predefined encodings of CFF and Type 1 fonts.

use super::Sid;
use super::tables::{EXPERT_ENCODING, ISO_LATIN1_ENCODING, STANDARD_ENCODING, STANDARD_STRINGS};

/// A predefined encoding: character codes to glyph names.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum PredefinedEncoding {
    Standard,
    Expert,
    IsoLatin1,
}

impl PredefinedEncoding {
    /// The glyph name of `code`; `.notdef` for unencoded codes.
    pub(crate) fn name(self, code: u8) -> &'static str {
        let code = usize::from(code);
        let sid = match self {
            Self::Standard => STANDARD_ENCODING.get(code).copied().map(u16::from),
            Self::Expert => EXPERT_ENCODING.get(code).copied(),
            // The standard strings lack these two; the names follow the
            // Adobe Glyph List.
            Self::IsoLatin1 => match code {
                0xA0 => return "nonbreakingspace",
                0xAD => return "softhyphen",
                _ => ISO_LATIN1_ENCODING.get(code).copied(),
            },
        };
        sid.and_then(|sid| STANDARD_STRINGS.get(usize::from(sid)))
            .copied()
            .unwrap_or_default()
    }

    /// The SID of `code` in the CFF encodings, Standard and Expert.
    pub(crate) fn sid(self, code: u8) -> Option<Sid> {
        let code = usize::from(code);
        match self {
            Self::Standard => STANDARD_ENCODING.get(code).map(|&sid| Sid::new(sid.into())),
            Self::Expert => EXPERT_ENCODING.get(code).map(|&sid| Sid::new(sid)),
            Self::IsoLatin1 => None,
        }
    }
}
