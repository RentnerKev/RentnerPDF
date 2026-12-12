use rentnerpdf_pdf::sfnt::{FontRef, GlyphId, GlyphMetrics, Location, Tag};

use super::{Direction, Glyph, Position, i16_at, u16_at, u32_at};

pub(super) struct Metrics<'a> {
    glyphs: GlyphMetrics<'a>,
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
            glyphs: font.glyph_metrics(location),
            line: (ascent, descent),
            vmetrics,
            vorg: table(b"VORG").filter(|table| u32_at(table, 0) == Some(0x0001_0000)),
        }
    }

    pub(super) fn horizontal(&self, glyph: GlyphId) -> i32 {
        self.glyphs.advance_width(glyph).unwrap_or_default().round() as i32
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
        let [height_delta, bearing_delta, origin_delta] = self.glyphs.vertical_deltas(glyph);
        let top = self.glyphs.glyf_bounds(glyph);
        let origin = self
            .vorg
            .and_then(|data| vertical_origin(data, id))
            .map(|origin| origin.saturating_add(origin_delta))
            .or_else(|| {
                let top = top?;
                let origin = if let Some(bearing) = metrics.and_then(|(_, bearing)| bearing) {
                    top.y_max + bearing.saturating_add(bearing_delta) as f32
                } else {
                    top.y_max + (height as f32 - (top.y_max - top.y_min)) / 2.0
                };
                Some(origin.round() as i32)
            })
            .unwrap_or(ascent);
        Position {
            y_advance: metrics
                .map_or(height, |(advance, _)| advance.saturating_add(height_delta))
                .saturating_neg(),
            x_offset: -(advance / 2),
            y_offset: origin.saturating_neg(),
            ..Position::default()
        }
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

pub(super) fn kern(
    font: &FontRef<'_>,
    glyphs: &[Glyph],
    pos: &mut [Position],
    direction: Direction,
) {
    let Some(table) = font.table_data(Tag::new(b"kern")) else {
        return;
    };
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
            if glyphs[i].mark() {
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
