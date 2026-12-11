//! CFF charsets: glyph IDs to SIDs, or to CIDs in CID-keyed fonts.

use super::tables::{EXPERT_CHARSET, EXPERT_SUBSET_CHARSET};
use super::{Error, GlyphId, Sid};
use crate::sfnt::read::read;

/// The mapping of a CFF font from glyph IDs to string identifiers (SIDs),
/// or to CIDs in a CID-keyed font. Glyph 0, `.notdef`, maps to 0.
#[derive(Clone, Copy)]
pub struct Charset<'a> {
    kind: Kind<'a>,
    num_glyphs: u32,
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    IsoAdobe,
    Expert,
    ExpertSubset,
    /// Format 0: the SIDs of glyphs 1 and up.
    Format0(&'a [u8]),
    /// Format 1: ranges of a first SID (u16) and a count (u8).
    Format1(&'a [u8]),
    /// Format 2: ranges of a first SID (u16) and a count (u16).
    Format2(&'a [u8]),
}

impl<'a> Charset<'a> {
    /// The charset at `offset` of the CFF data; offsets 0 to 2 select the
    /// predefined charsets.
    pub(crate) fn new(cff_data: &'a [u8], offset: usize, num_glyphs: u32) -> Result<Self, Error> {
        let kind = match offset {
            0 => Kind::IsoAdobe,
            1 => Kind::Expert,
            2 => Kind::ExpertSubset,
            _ => {
                let data = cff_data.get(offset..).ok_or(Error::OutOfBounds)?;
                let format = *data.first().ok_or(Error::OutOfBounds)?;
                // The arrays run to the end of the data, in whole records.
                let records = |size: usize| {
                    let len = (data.len() - 1) / size * size;
                    data.get(1..1 + len).unwrap_or_default()
                };
                match format {
                    0 => Kind::Format0(records(2)),
                    1 => Kind::Format1(records(3)),
                    2 => Kind::Format2(records(4)),
                    _ => return Err(Error::InvalidFormat(format)),
                }
            }
        };
        Ok(Self { kind, num_glyphs })
    }

    /// The number of glyphs the charset maps.
    pub fn num_glyphs(&self) -> u32 {
        self.num_glyphs
    }

    /// The SID (or CID) of `glyph`.
    pub fn string_id(&self, glyph: GlyphId) -> Result<Sid, Error> {
        let gid = glyph.to_u32();
        if gid >= self.num_glyphs {
            return Err(Error::OutOfBounds);
        }
        match self.kind {
            // The ISOAdobe charset maps glyphs 0 to 228 to the same SIDs.
            Kind::IsoAdobe => {
                if gid <= 228 {
                    Ok(Sid::new(gid as u16))
                } else {
                    Err(Error::OutOfBounds)
                }
            }
            Kind::Expert => EXPERT_CHARSET
                .get(gid as usize)
                .map(|&sid| Sid::new(sid))
                .ok_or(Error::OutOfBounds),
            Kind::ExpertSubset => EXPERT_SUBSET_CHARSET
                .get(gid as usize)
                .map(|&sid| Sid::new(sid))
                .ok_or(Error::OutOfBounds),
            Kind::Format0(glyphs) => {
                if gid == 0 {
                    Ok(Sid::new(0))
                } else {
                    read::<u16>(glyphs, (gid as usize - 1).saturating_mul(2))
                        .map(Sid::new)
                        .ok_or(Error::OutOfBounds)
                }
            }
            Kind::Format1(ranges) => string_id_from_ranges(Ranges::new(ranges, 3), gid),
            Kind::Format2(ranges) => string_id_from_ranges(Ranges::new(ranges, 4), gid),
        }
    }

    /// The glyph with the SID (or CID) `sid`.
    pub fn glyph_id(&self, sid: Sid) -> Result<GlyphId, Error> {
        let raw = sid.to_u16();
        match self.kind {
            Kind::IsoAdobe => {
                if raw <= 228 {
                    Ok(GlyphId::new(raw.into()))
                } else {
                    Err(Error::OutOfBounds)
                }
            }
            Kind::Expert => position(&EXPERT_CHARSET, raw),
            Kind::ExpertSubset => position(&EXPERT_SUBSET_CHARSET, raw),
            Kind::Format0(glyphs) => {
                if raw == 0 {
                    return Ok(GlyphId::new(0));
                }
                glyphs
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .position(|&sid| u16::from_be_bytes(sid) == raw)
                    .map(|index| GlyphId::new((index as u16).saturating_add(1).into()))
                    .ok_or(Error::OutOfBounds)
            }
            Kind::Format1(ranges) => glyph_id_from_ranges(Ranges::new(ranges, 3), raw),
            Kind::Format2(ranges) => glyph_id_from_ranges(Ranges::new(ranges, 4), raw),
        }
    }

    /// The glyphs and their SIDs (or CIDs) in glyph order, up to the first
    /// glyph the charset does not map.
    pub fn iter(&self) -> CharsetIter<'a> {
        CharsetIter(match self.kind {
            Kind::Format1(ranges) => IterKind::Ranges(RangeIter::new(
                Ranges::new(ranges, 3),
                self.num_glyphs,
            )),
            Kind::Format2(ranges) => IterKind::Ranges(RangeIter::new(
                Ranges::new(ranges, 4),
                self.num_glyphs,
            )),
            _ => IterKind::Simple(*self, 0),
        })
    }
}

fn position(charset: &[u16], sid: u16) -> Result<GlyphId, Error> {
    charset
        .iter()
        .position(|&entry| entry == sid)
        .map(|index| GlyphId::new(index as u32))
        .ok_or(Error::OutOfBounds)
}

/// The ranges of charset formats 1 and 2: a first SID and the number of
/// SIDs that follow it.
#[derive(Clone, Copy)]
struct Ranges<'a> {
    data: &'a [u8],
    size: usize,
}

impl<'a> Ranges<'a> {
    fn new(data: &'a [u8], size: usize) -> Self {
        Self { data, size }
    }

    /// The first SID and the count (`nLeft + 1`) of each range.
    fn iter(self) -> impl Iterator<Item = (u32, u32)> + Clone + 'a {
        self.data.chunks_exact(self.size).map(move |range| {
            let first = u32::from(read::<u16>(range, 0).unwrap_or_default());
            let n_left = if self.size == 3 {
                u32::from(range.get(2).copied().unwrap_or_default())
            } else {
                u32::from(read::<u16>(range, 2).unwrap_or_default())
            };
            (first, n_left)
        })
    }
}

fn string_id_from_ranges(ranges: Ranges<'_>, gid: u32) -> Result<Sid, Error> {
    // .notdef is implicit; the ranges start at glyph 1.
    if gid == 0 {
        return Ok(Sid::new(0));
    }
    let gid = gid - 1;
    let mut end = 0u32;
    for (first, n_left) in ranges.iter() {
        let next_end = end.checked_add(n_left + 1).ok_or(Error::OutOfBounds)?;
        if gid < next_end {
            return (gid - end)
                .checked_add(first)
                .and_then(|sid| u16::try_from(sid).ok())
                .map(Sid::new)
                .ok_or(Error::OutOfBounds);
        }
        end = next_end;
    }
    Err(Error::OutOfBounds)
}

fn glyph_id_from_ranges(ranges: Ranges<'_>, sid: u16) -> Result<GlyphId, Error> {
    let sid = u32::from(sid);
    if sid == 0 {
        return Ok(GlyphId::new(0));
    }
    let mut gid = 1u32;
    for (first, n_left) in ranges.iter() {
        if first <= sid && sid <= first + n_left {
            return Ok(GlyphId::new(gid.wrapping_add(sid - first)));
        }
        gid = gid.wrapping_add(n_left + 1);
    }
    Err(Error::OutOfBounds)
}

/// An iterator over the glyphs of a charset and their SIDs (or CIDs).
#[derive(Clone)]
pub struct CharsetIter<'a>(IterKind<'a>);

#[derive(Clone)]
enum IterKind<'a> {
    /// The predefined charsets and format 0, which map by lookup.
    Simple(Charset<'a>, u32),
    /// Formats 1 and 2, which are walked range by range.
    Ranges(RangeIter<'a>),
}

impl Iterator for CharsetIter<'_> {
    type Item = (GlyphId, Sid);

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.0 {
            IterKind::Simple(charset, current) => {
                let glyph = GlyphId::new(*current);
                let sid = charset.string_id(glyph).ok()?;
                *current = current.checked_add(1)?;
                Some((glyph, sid))
            }
            IterKind::Ranges(ranges) => ranges.next(),
        }
    }
}

#[derive(Clone)]
struct RangeIter<'a> {
    ranges: std::slice::ChunksExact<'a, u8>,
    size: usize,
    num_glyphs: u32,
    gid: u32,
    first: u32,
    end: u32,
    previous_end: u32,
}

impl<'a> RangeIter<'a> {
    fn new(ranges: Ranges<'a>, num_glyphs: u32) -> Self {
        let mut iter = Self {
            ranges: ranges.data.chunks_exact(ranges.size),
            size: ranges.size,
            num_glyphs,
            gid: 0,
            first: 0,
            end: 0,
            previous_end: 0,
        };
        (iter.first, iter.end) = iter.next_range().unwrap_or_default();
        iter
    }

    /// The first SID and the count of the next range.
    fn next_range(&mut self) -> Option<(u32, u32)> {
        let range = self.ranges.next()?;
        let first = u32::from(read::<u16>(range, 0).unwrap_or_default());
        let n_left = if self.size == 3 {
            u32::from(*range.get(2)?)
        } else {
            u32::from(read::<u16>(range, 2).unwrap_or_default())
        };
        Some((first, n_left + 1))
    }

    fn next(&mut self) -> Option<(GlyphId, Sid)> {
        if self.gid >= self.num_glyphs {
            return None;
        }
        if self.gid == 0 {
            self.gid += 1;
            return Some((GlyphId::new(0), Sid::new(0)));
        }
        let gid = self.gid - 1;
        self.gid = self.gid.checked_add(1)?;
        while gid >= self.end {
            let (first, count) = self.next_range()?;
            self.previous_end = self.end;
            self.first = first;
            self.end = self.previous_end.checked_add(count)?;
        }
        let sid = self
            .first
            .checked_add(gid.checked_sub(self.previous_end)?)?
            .try_into()
            .ok()?;
        Some((GlyphId::new(gid + 1), Sid::new(sid)))
    }
}
