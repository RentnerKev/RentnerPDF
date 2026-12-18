use std::cell::OnceCell;

use crate::fonts::ps::CffOutlines;
use crate::fonts::sfnt::{FontRef, GlyphId, GlyphMetrics, InkBox, Location, Tag};

use super::matching::{Classes, MARK};
use super::{Direction, Glyph, Position, i16_at, u16_at, u32_at};

pub(super) struct Metrics<'a> {
    font: FontRef<'a>,
    glyphs: GlyphMetrics<'a>,
    /// The CFF outlines, which only vertical glyphs without an origin need.
    cff: OnceCell<Option<CffOutlines<'a>>>,
    line: (i32, i32),
    vmetrics: Option<(&'a [u8], usize)>,
    vorg: Option<&'a [u8]>,
}

impl<'a> Metrics<'a> {
    pub(super) fn new(font: &FontRef<'a>, location: &'a Location) -> Self {
        let table = |tag| font.table_data(Tag::new(tag));
        let vmetrics = table(b"vhea").and_then(|header| {
            let count = usize::from(u16_at(header, 34)?);
            let metrics = table(b"vmtx")?;
            (count > 0 && metrics.len() >= 4 * count).then_some((metrics, count))
        });
        let (ascent, descent) = {
            let metrics = font.metrics(location);
            if metrics.ascent != 0.0 || metrics.descent != 0.0 {
                (
                    metrics.ascent.round() as i32,
                    metrics.descent.round() as i32,
                )
            } else {
                let em = i32::from(metrics.units_per_em);
                let ascent = em * 4 / 5;
                (ascent, ascent - em)
            }
        };
        Self {
            font: *font,
            glyphs: font.glyph_metrics(location),
            cff: OnceCell::new(),
            line: (ascent, descent),
            vmetrics,
            vorg: table(b"VORG").filter(|table| u32_at(table, 0) == Some(0x0001_0000)),
        }
    }

    pub(super) fn horizontal(&self, glyph: GlyphId) -> i32 {
        advance(&self.glyphs, glyph)
    }

    pub(super) fn position(&self, glyph: GlyphId, direction: Direction) -> Position {
        let advance = self.horizontal(glyph);
        if direction != Direction::TopToBottom {
            return Position {
                x_advance: advance,
                ..Position::default()
            };
        }
        let (ascent, descent) = self.line;
        let height = ascent.saturating_sub(descent);
        let id = glyph.to_u32() as usize;
        let metrics = self.vmetrics.and_then(|(data, count)| {
            let advance = u16_at(data, 4 * id.min(count - 1))?;
            let bearing = if id < count {
                4 * id + 2
            } else {
                4 * count + 2 * (id - count)
            };
            Some((i32::from(advance), i16_at(data, bearing).map(i32::from)))
        });
        let origin = self
            .vorg
            .and_then(|data| vertical_origin(data, id))
            .map(|origin| origin.saturating_add(self.glyphs.vertical_origin_delta(glyph)))
            .or_else(|| {
                if let Some(bearing) = metrics.and_then(|(_, bearing)| bearing)
                    && let Some(origin) = self.glyphs.top_origin(glyph, bearing)
                {
                    return Some(origin);
                }
                // Like in HarfRust, other glyphs are centered in the line by
                // the box that places marks.
                let cff = self.cff.get_or_init(|| {
                    let has_glyf = self.font.table_data(Tag::new(b"glyf")).is_some();
                    (!has_glyf).then(|| CffOutlines::new(&self.font)).flatten()
                });
                let ink = self.glyphs.ink_box(glyph, cff.as_ref())?;
                Some(
                    ink.y_bearing
                        .saturating_add(height.saturating_add(ink.height) >> 1),
                )
            })
            .unwrap_or(ascent);
        let advance_height = metrics.map_or(height, |(advance, _)| {
            let delta = self.glyphs.advance_height_delta(glyph);
            advance.saturating_add(delta).max(0)
        });
        Position {
            y_advance: advance_height.saturating_neg(),
            x_offset: -(advance / 2),
            y_offset: origin.saturating_neg(),
            ..Position::default()
        }
    }
}

fn advance(glyphs: &GlyphMetrics<'_>, glyph: GlyphId) -> i32 {
    let advance = glyphs.advance_width(glyph).unwrap_or_default();
    // Variations can shrink a narrow glyph to less than nothing.
    advance.round().max(0.0) as i32
}

/// The outlines and widths of glyphs, to place marks without `GPOS`.
pub(super) struct Outlines<'a> {
    glyphs: GlyphMetrics<'a>,
    cff: Option<CffOutlines<'a>>,
    pub(super) units_per_em: i32,
}

impl<'a> Outlines<'a> {
    pub(super) fn new(font: &FontRef<'a>, location: &'a Location) -> Self {
        let has_glyf = font.table_data(Tag::new(b"glyf")).is_some();
        Self {
            glyphs: font.glyph_metrics(location),
            cff: (!has_glyf).then(|| CffOutlines::new(font)).flatten(),
            units_per_em: font.head().map_or(0, |head| i32::from(head.units_per_em())),
        }
    }

    pub(super) fn ink(&self, glyph: u16) -> Option<InkBox> {
        let glyph = GlyphId::new(u32::from(glyph));
        self.glyphs.ink_box(glyph, self.cff.as_ref())
    }

    pub(super) fn width(&self, glyph: u16) -> i32 {
        advance(&self.glyphs, GlyphId::new(u32::from(glyph)))
    }
}

fn vertical_origin(data: &[u8], glyph: usize) -> Option<i32> {
    let count = usize::from(u16_at(data, 6)?).min(data.len().saturating_sub(8) / 4);
    let at = find_record(data, 8, count, 4, glyph as u16);
    let value = at
        .and_then(|at| i16_at(data, at + 2))
        .or_else(|| i16_at(data, 4))?;
    Some(i32::from(value))
}

/// Whether a `kern` table moves glyphs across the line.
pub(super) fn kerns_across(table: &[u8]) -> bool {
    KernSubtables::new(table).is_some_and(|mut tables| tables.any(|(_, cross)| cross))
}

pub(super) fn kern_table(
    table: &[u8],
    classes: Classes<'_>,
    glyphs: &[Glyph],
    pos: &mut [Position],
    direction: Direction,
) {
    let Some(subtables) = KernSubtables::new(table) else {
        return;
    };
    for table in subtables.take(64) {
        let (data, cross) = table;
        let mut previous: Option<usize> = None;
        for i in 0..glyphs.len() {
            let i = if direction == Direction::RightToLeft {
                glyphs.len() - 1 - i
            } else {
                i
            };
            // Kerning skips marks and default ignorable characters, except
            // for one at the start.
            if previous.is_some()
                && (classes.of(glyphs[i]) == MARK || glyphs[i].scalar.ignorable())
            {
                continue;
            }
            if let Some(j) = previous
                && let Some(adjust) = kern_pair(data, glyphs[j].id, glyphs[i].id)
            {
                if cross {
                    pos[i].y_offset = if adjust == i32::from(i16::MIN) {
                        0
                    } else {
                        adjust
                    };
                } else {
                    let first = adjust >> 1;
                    let second = adjust - first;
                    pos[j].x_advance = pos[j].x_advance.saturating_add(first);
                    pos[i].x_advance = pos[i].x_advance.saturating_add(second);
                    pos[i].x_offset = pos[i].x_offset.saturating_add(second);
                }
            }
            previous = Some(i);
        }
    }
}

fn kern_pair(data: &[u8], left: u16, right: u16) -> Option<i32> {
    let count = usize::from(u16_at(data, 0)?).min(data.len().saturating_sub(8) / 6);
    let pair = u32::from(left) << 16 | u32::from(right);
    let mut low = 0;
    let mut high = count;
    while low < high {
        let middle = low + (high - low) / 2;
        let at = 8 + middle * 6;
        match u32_at(data, at)?.cmp(&pair) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => return i16_at(data, at + 4).map(i32::from),
        }
    }
    None
}

struct KernSubtables<'a> {
    data: &'a [u8],
    count: usize,
    apple: bool,
}

impl<'a> KernSubtables<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        match u16_at(data, 0)? {
            0 => Some(Self {
                data: data.get(4..)?,
                count: usize::from(u16_at(data, 2)?),
                apple: false,
            }),
            1 if u16_at(data, 2)? == 0 => Some(Self {
                data: data.get(8..)?,
                count: u32_at(data, 4)? as usize,
                apple: true,
            }),
            _ => None,
        }
    }
}

impl<'a> Iterator for KernSubtables<'a> {
    type Item = (&'a [u8], bool);
    fn next(&mut self) -> Option<Self::Item> {
        while self.count > 0 {
            self.count -= 1;
            let (len, flags, header) = if self.apple {
                (u32_at(self.data, 0)? as usize, u16_at(self.data, 4)?, 8)
            } else {
                (usize::from(u16_at(self.data, 2)?), u16_at(self.data, 4)?, 6)
            };
            if len < header {
                return None;
            }
            let table = self.data.get(header..len)?;
            self.data = self.data.get(len..)?;
            if self.apple && flags & 0xA0FF == 0 {
                return Some((table, flags & 0x4000 != 0));
            }
            if !self.apple && flags & 0xFF03 == 1 {
                return Some((table, flags & 4 != 0));
            }
        }
        None
    }
}

pub(super) fn find_record(
    data: &[u8],
    start: usize,
    count: usize,
    stride: usize,
    glyph: u16,
) -> Option<usize> {
    let mut low = 0;
    let mut high = count;
    while low < high {
        let middle = low + (high - low) / 2;
        let at = start.checked_add(middle.checked_mul(stride)?)?;
        match u16_at(data, at)?.cmp(&glyph) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => return Some(at),
        }
    }
    None
}
