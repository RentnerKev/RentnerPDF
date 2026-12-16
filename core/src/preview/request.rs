//! What a client asks for: the pages it shows and the content it already
//! holds. The request comes from a browser, so every field is bounded.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::{Error, ErrorCode};

use super::PREVIEW_VERSION;

/// The client wants the finished PDF instead of a draw list.
const WANTS_PDF: u8 = 1;

/// A client caps its lists; more than this is not one of ours.
const MAX_REQUEST_BYTES: usize = 256 * 1024;

/// The scales the engine rasterizes letterheads at, in pixels per point.
const RASTER_SCALES: std::ops::RangeInclusive<f32> = 0.25..=4.0;

/// Which part of a document a preview needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewRequest {
    /// The first page to encode, from 0. A document that became shorter gets
    /// its last pages instead.
    pub first_page: usize,
    /// How many pages to encode at most.
    pub max_pages: usize,
    /// Pixels per point of content the engine rasterizes (letterheads).
    pub raster_scale: f32,
    /// The hash of the outline the client holds.
    pub known_outline: u64,
    /// The hashes of the pages the client holds.
    pub known_pages: HashSet<u64>,
    /// The content hashes of the resources the client holds.
    pub known_resources: HashSet<u128>,
    /// The glyphs the client holds, by font key.
    pub known_glyphs: HashMap<u64, HashSet<u16>>,
}

impl Default for PreviewRequest {
    fn default() -> Self {
        Self {
            first_page: 0,
            max_pages: usize::MAX,
            raster_scale: 2.0,
            known_outline: 0,
            known_pages: HashSet::new(),
            known_resources: HashSet::new(),
            known_glyphs: HashMap::new(),
        }
    }
}

impl PreviewRequest {
    /// Reads a client's request; an empty one asks for every page. `None`
    /// means that the client needs the PDF: it asks for it, or it draws
    /// another version of the list.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::InvalidDocument`] for a malformed request.
    pub fn decode(request: &[u8]) -> Result<Option<Self>, Error> {
        if request.is_empty() {
            return Ok(Some(Self::default()));
        }
        if request.len() > MAX_REQUEST_BYTES {
            return Err(invalid());
        }
        let mut reader = Reader(request);
        if reader.array().map(u16::from_le_bytes)? != PREVIEW_VERSION {
            return Ok(None);
        }
        let [flags] = reader.array()?;
        if flags & WANTS_PDF != 0 {
            return Ok(None);
        }
        let raster_scale = reader.array().map(f32::from_le_bytes)?;
        if !RASTER_SCALES.contains(&raster_scale) {
            return Err(invalid());
        }
        let first_page = reader.count()?;
        let max_pages = match reader.count()? {
            0 => usize::MAX,
            count => count,
        };
        let known_outline = reader.array().map(u64::from_le_bytes)?;
        let known_pages = reader.set(u64::from_le_bytes)?;
        let known_resources = reader.set(u128::from_le_bytes)?;
        let mut known_glyphs = HashMap::new();
        for _ in 0..reader.count()? {
            let key = reader.array().map(u64::from_le_bytes)?;
            known_glyphs.insert(key, reader.glyphs()?);
        }
        if !reader.0.is_empty() {
            return Err(invalid());
        }
        Ok(Some(Self {
            first_page,
            max_pages,
            raster_scale,
            known_outline,
            known_pages,
            known_resources,
            known_glyphs,
        }))
    }

    /// The pages to encode of a document with `count` pages.
    pub(super) fn pages(&self, count: usize) -> Range<usize> {
        let first = if self.first_page < count {
            self.first_page
        } else {
            count.saturating_sub(self.max_pages)
        };
        first..first.saturating_add(self.max_pages).min(count)
    }
}

/// The bytes of a request in base64url without padding, the form it travels
/// in through an application's own requests.
pub(super) fn from_text(text: &str) -> Result<Vec<u8>, Error> {
    if text.len() > MAX_REQUEST_BYTES / 3 * 4 {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for group in text.as_bytes().chunks(4) {
        let mut bits = 0_u32;
        for &byte in group {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'-' => 62,
                b'_' => 63,
                _ => return Err(invalid()),
            };
            bits = bits << 6 | u32::from(value);
        }
        let length = match group.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return Err(invalid()),
        };
        bits <<= 6 * (4 - group.len());
        bytes.extend_from_slice(bits.to_be_bytes().get(1..=length).unwrap_or_default());
    }
    Ok(bytes)
}

fn invalid() -> Error {
    Error::new(ErrorCode::InvalidDocument, "malformed preview request")
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (head, rest) = self.0.split_first_chunk().ok_or_else(invalid)?;
        self.0 = rest;
        Ok(*head)
    }

    /// LEB128, at most five bytes.
    fn count(&mut self) -> Result<usize, Error> {
        let mut value = 0_u32;
        for shift in (0..35).step_by(7) {
            let [byte] = self.array()?;
            value |= u32::from(byte & 0x7f)
                .checked_shl(shift)
                .ok_or_else(invalid)?;
            if byte & 0x80 == 0 {
                return Ok(value as usize);
            }
        }
        Err(invalid())
    }

    fn set<const N: usize, T: std::hash::Hash + Eq>(
        &mut self,
        read: impl Fn([u8; N]) -> T,
    ) -> Result<HashSet<T>, Error> {
        let count = self.count()?;
        (0..count).map(|_| self.array().map(&read)).collect()
    }

    /// Ascending glyph IDs as deltas.
    fn glyphs(&mut self) -> Result<HashSet<u16>, Error> {
        let mut id = 0_usize;
        (0..self.count()?)
            .map(|_| {
                id = id.saturating_add(self.count()?);
                u16::try_from(id).map_err(|_| invalid())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "test code asserts invariants")]

    use super::{MAX_REQUEST_BYTES, PREVIEW_VERSION, PreviewRequest, WANTS_PDF, from_text};

    fn request(flags: u8, scale: f32, rest: &[u8]) -> Vec<u8> {
        let mut bytes = PREVIEW_VERSION.to_le_bytes().to_vec();
        bytes.push(flags);
        bytes.extend_from_slice(&scale.to_le_bytes());
        bytes.extend_from_slice(rest);
        bytes
    }

    #[test]
    fn reads_the_pages_and_the_known_content() {
        let mut rest = vec![2, 3];
        rest.extend_from_slice(&9_u64.to_le_bytes());
        rest.push(1);
        rest.extend_from_slice(&7_u64.to_le_bytes());
        rest.push(1);
        rest.extend_from_slice(&5_u128.to_le_bytes());
        rest.push(1);
        rest.extend_from_slice(&3_u64.to_le_bytes());
        rest.extend_from_slice(&[3, 4, 1, 0x80, 2]);
        let decoded = PreviewRequest::decode(&request(0, 2.0, &rest))
            .expect("valid")
            .expect("a draw list");
        assert_eq!((decoded.first_page, decoded.max_pages), (2, 3));
        assert_eq!(decoded.known_outline, 9);
        assert!(decoded.known_pages.contains(&7));
        assert!(decoded.known_resources.contains(&5));
        let mut glyphs: Vec<_> = decoded.known_glyphs[&3].iter().copied().collect();
        glyphs.sort_unstable();
        assert_eq!(glyphs, [4, 5, 261]);
    }

    #[test]
    fn another_version_and_the_flag_ask_for_the_pdf() {
        let other = (PREVIEW_VERSION + 1).to_le_bytes();
        assert_eq!(PreviewRequest::decode(&other).expect("valid"), None);
        let flagged = request(WANTS_PDF, 0.0, &[]);
        assert_eq!(PreviewRequest::decode(&flagged).expect("valid"), None);
        let all = PreviewRequest::decode(&[]).expect("valid");
        assert_eq!(all, Some(PreviewRequest::default()));
    }

    #[test]
    fn reads_base64url_text() {
        assert_eq!(from_text("").expect("valid"), [0_u8; 0]);
        assert_eq!(from_text("_w").expect("valid"), [255]);
        assert_eq!(from_text("AQI").expect("valid"), [1, 2]);
        assert_eq!(from_text("-_8Aq1c").expect("valid"), [251, 255, 0, 171, 87]);
        for text in ["A", "AAAAA", "AQ==", "A Q", "+/AA", "ü"] {
            assert!(from_text(text).is_err());
        }
    }

    #[test]
    fn rejects_malformed_requests() {
        let empty = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(PreviewRequest::decode(&request(0, 1.0, &empty)).is_ok());
        for bytes in [
            vec![1],
            request(0, 1.0, &[]),
            request(0, f32::NAN, &empty),
            request(0, 64.0, &empty),
            request(0, 1.0, &[&empty[..], &[0]].concat()),
            request(0, 1.0, &[0xff; 24]),
            vec![0; MAX_REQUEST_BYTES + 1],
        ] {
            assert!(PreviewRequest::decode(&bytes).is_err());
        }
    }

    #[test]
    fn a_shorter_document_gets_its_last_pages() {
        let request = PreviewRequest {
            first_page: 6,
            max_pages: 3,
            ..PreviewRequest::default()
        };
        assert_eq!(request.pages(20), 6..9);
        assert_eq!(request.pages(7), 6..7);
        assert_eq!(request.pages(5), 2..5);
        assert_eq!(request.pages(1), 0..1);
        assert_eq!(PreviewRequest::default().pages(4), 0..4);
    }
}
