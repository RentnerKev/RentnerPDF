//! Bitmap strikes used by the PDF writer. Only PNG pixels are rendered,
//! but strike selection also accounts for valid non-PNG glyphs.

use super::glyf::Loca;
use super::gvar::Gvar;
use super::read::{Array, Records, read};
use super::{FontRef, GlyphId, Location, Tag};
use crate::fonts::pen::OutlinePen;
use crate::fonts::ps::CffOutlines;

pub(crate) struct BitmapStrikes<'a> {
    font: FontRef<'a>,
    source: Source<'a>,
}

enum Source<'a> {
    Sbix {
        table: &'a [u8],
        strikes: Array<'a, u32>,
        glyph_count: u16,
    },
    Bdt {
        location: &'a [u8],
        data: &'a [u8],
        sizes: Records<'a>,
        color: bool,
    },
}

pub(crate) struct PngGlyph<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) bearing_x: f32,
    pub(crate) bearing_y: f32,
    pub(crate) inner_bearing_x: f32,
    pub(crate) inner_bearing_y: f32,
    pub(crate) ppem_x: f32,
    pub(crate) ppem_y: f32,
    pub(crate) bottom_left: bool,
}

enum GlyphBitmap<'a> {
    Png(PngGlyph<'a>),
    Other,
}

impl<'a> BitmapStrikes<'a> {
    pub(crate) fn new(font: &FontRef<'a>) -> Option<Self> {
        let table = |tag: &[u8; 4]| font.table_data(Tag::new(tag));
        if let Some(table) = table(b"sbix")
            && let Some(count) = read::<u32>(table, 4)
            && let Ok(maxp) = font.maxp()
        {
            return Some(Self {
                font: *font,
                source: Source::Sbix {
                    strikes: Array::new(table, 8, count as usize),
                    table,
                    glyph_count: maxp.num_glyphs(),
                },
            });
        }
        for (index_tag, image_tag, color) in [(b"CBLC", b"CBDT", true), (b"EBLC", b"EBDT", false)] {
            if let (Some(location), Some(data)) = (table(index_tag), table(image_tag))
                && let Some(count) = read::<u32>(location, 4)
                && data.len() >= 4
            {
                return Some(Self {
                    font: *font,
                    source: Source::Bdt {
                        location,
                        data,
                        sizes: Records::new(location, 8, count as usize, 48),
                        color,
                    },
                });
            }
        }
        None
    }

    pub(crate) fn is_sbix(&self) -> bool {
        matches!(self.source, Source::Sbix { .. })
    }

    pub(crate) fn png_glyph(&self, glyph: GlyphId) -> Option<PngGlyph<'a>> {
        match self.source {
            Source::Sbix {
                table,
                strikes,
                glyph_count,
            } => {
                let mut best: Option<(u16, PngGlyph<'a>)> = None;
                for index in 0..strikes.len() {
                    let Some(strike) = strikes.get(index).and_then(|offset| resolve(table, offset))
                    else {
                        continue;
                    };
                    let Some(ppem) = read::<u16>(strike, 0) else {
                        continue;
                    };
                    if best.as_ref().is_none_or(|(size, _)| ppem > *size)
                        && let Some(bitmap) = sbix_glyph(strike, glyph_count, glyph, ppem)
                    {
                        best = Some((ppem, bitmap));
                    }
                }
                let (_, mut png) = best?;
                let location = Location::default();
                let metrics = self.font.glyph_metrics(&location);
                png.bearing_x = metrics.left_side_bearing(glyph).unwrap_or_default();
                png.bearing_y = sbix_y_min(&self.font, glyph, &location).unwrap_or_default();
                Some(png)
            }
            Source::Bdt {
                location,
                data,
                sizes,
                color,
            } => {
                let mut best = None;
                for size in sizes.iter() {
                    let ppem = size[45];
                    if best.as_ref().is_none_or(|(previous, _)| ppem > *previous)
                        && let Some(bitmap) = bdt_glyph(location, data, size, glyph, color)
                    {
                        best = Some((ppem, bitmap));
                    }
                }
                match best?.1 {
                    GlyphBitmap::Png(png) => Some(png),
                    GlyphBitmap::Other => None,
                }
            }
        }
    }
}

fn resolve(data: &[u8], offset: u32) -> Option<&[u8]> {
    (offset != 0).then(|| data.get(offset as usize..)).flatten()
}

fn sbix_glyph(strike: &[u8], count: u16, glyph: GlyphId, ppem: u16) -> Option<PngGlyph<'_>> {
    let offsets = Array::<u32>::new(strike, 4, usize::from(count) + 1);
    let index = glyph.to_u32() as usize;
    let start = offsets.get(index)? as usize;
    let end = offsets.get(index.checked_add(1)?)? as usize;
    let data = strike.get(start..end)?;
    if data.get(4..8)? != b"png " {
        return None;
    }
    let png = data.get(8..)?;
    // The old reader required the PNG width and height fields.
    png.get(..24)?;
    Some(PngGlyph {
        data: png,
        bearing_x: 0.0,
        bearing_y: 0.0,
        inner_bearing_x: f32::from(read::<i16>(data, 0)?),
        inner_bearing_y: f32::from(read::<i16>(data, 2)?),
        ppem_x: f32::from(ppem),
        ppem_y: f32::from(ppem),
        bottom_left: true,
    })
}

fn sbix_y_min(font: &FontRef<'_>, glyph: GlyphId, location: &Location) -> Option<f32> {
    let cff = CffOutlines::new(font);
    let varies = font
        .table_data(Tag::new(b"gvar"))
        .is_some_and(|table| Gvar::read(table).is_ok());
    if cff.is_some() || varies {
        let mut pen = MinY(f32::INFINITY);
        if let Some(glyf) = font.glyf_outlines() {
            glyf.get(glyph)?.draw(location, &mut pen).ok()?;
        } else {
            cff?.draw(glyph, None, &mut pen).ok()?;
        }
        return pen.0.is_finite().then_some(pen.0);
    }
    let long = font.head().ok()?.index_to_loc_format() == 1;
    let loca = Loca::read(font.table_data(Tag::new(b"loca"))?, long).ok()?;
    let glyf = font.table_data(Tag::new(b"glyf"))?;
    let glyph = loca.glyph(glyph.to_u32(), glyf).ok()??;
    Some(f32::from(glyph.bounds()[2]))
}

struct MinY(f32);

impl OutlinePen for MinY {
    fn move_to(&mut self, _: f32, y: f32) {
        self.0 = self.0.min(y);
    }

    fn line_to(&mut self, _: f32, y: f32) {
        self.0 = self.0.min(y);
    }

    fn quad_to(&mut self, _: f32, cy: f32, _: f32, y: f32) {
        self.0 = self.0.min(cy).min(y);
    }

    fn curve_to(&mut self, _: f32, cy0: f32, _: f32, cy1: f32, _: f32, y: f32) {
        self.0 = self.0.min(cy0).min(cy1).min(y);
    }

    fn close(&mut self) {}
}

fn bdt_glyph<'a>(
    location: &'a [u8],
    data: &'a [u8],
    size: &[u8],
    glyph: GlyphId,
    color: bool,
) -> Option<GlyphBitmap<'a>> {
    let glyph = u16::try_from(glyph.to_u32()).ok()?;
    let first = read::<u16>(size, 40)?;
    let last = read::<u16>(size, 42)?;
    if !(first..=last).contains(&glyph) {
        return None;
    }
    let start = read::<u32>(size, 0)? as usize;
    let length = read::<u32>(size, 4)? as usize;
    let count = read::<u32>(size, 8)? as usize;
    let list = location.get(start..start.checked_add(length)?)?;
    for record in Records::new(list, 0, count, 8).iter() {
        let first = read::<u16>(record, 0)?;
        let last = read::<u16>(record, 2)?;
        let subtable = resolve(list, read::<u32>(record, 4)?)?;
        let format = read::<u16>(subtable, 0)?;
        let header_size = match format {
            1 | 3 => 8,
            2 => 20,
            4 => 12,
            5 => 24,
            _ => return None,
        };
        subtable.get(..header_size)?;
        if (first..=last).contains(&glyph) {
            let image = image_record(subtable, format, glyph, first, last)?;
            return image.bitmap(data, size, color);
        }
    }
    None
}

struct ImageRecord<'a> {
    pixels: std::ops::Range<usize>,
    format: u16,
    metrics: Option<&'a [u8]>,
}

fn image_record(
    index: &[u8],
    format: u16,
    glyph: u16,
    first: u16,
    last: u16,
) -> Option<ImageRecord<'_>> {
    let base = read::<u32>(index, 4)? as usize;
    let ordinal = usize::from(glyph - first);
    let count = usize::from(last - first) + 2;
    let (start, end, metrics) = match format {
        1 => {
            let offsets = Array::<u32>::new(index, 8, count);
            (
                base.checked_add(offsets.get(ordinal)? as usize)?,
                base.checked_add(offsets.get(ordinal + 1)? as usize)?,
                None,
            )
        }
        3 => {
            let offsets = Array::<u16>::new(index, 8, count);
            (
                base.checked_add(usize::from(offsets.get(ordinal)?))?,
                base.checked_add(usize::from(offsets.get(ordinal + 1)?))?,
                None,
            )
        }
        4 => {
            let count = (read::<u32>(index, 8)? as usize).checked_add(1)?;
            let bytes = super::read::bytes(index, 12, count, 4);
            let (records, _) = bytes.as_chunks::<4>();
            let index = records
                .binary_search_by_key(&glyph, |pair| u16::from_be_bytes([pair[0], pair[1]]))
                .ok()?;
            let offset = |index: usize| {
                let record = records.get(index)?;
                Some(usize::from(u16::from_be_bytes([record[2], record[3]])))
            };
            // Match the reference's interpretation of absolute format 4 offsets.
            (offset(index)?, offset(index + 1)?, None)
        }
        2 | 5 => {
            let ordinal = if format == 5 {
                let count = read::<u32>(index, 20)? as usize;
                let bytes = super::read::bytes(index, 24, count, 2);
                bytes
                    .as_chunks::<2>()
                    .0
                    .binary_search_by_key(&glyph, |id| u16::from_be_bytes(*id))
                    .ok()?
            } else {
                ordinal
            };
            let length = read::<u32>(index, 8)? as usize;
            let start = base.checked_add(ordinal.checked_mul(length)?)?;
            (start, start.checked_add(length)?, Some(index.get(12..20)?))
        }
        _ => return None,
    };
    Some(ImageRecord {
        pixels: start..end,
        format: read::<u16>(index, 2)?,
        metrics,
    })
}

impl<'a> ImageRecord<'a> {
    fn bitmap(self, data: &'a [u8], size: &[u8], color: bool) -> Option<GlyphBitmap<'a>> {
        let bytes = data.get(self.pixels)?;
        let (metrics, pixels) = match self.format {
            1 | 2 | 17 => (bytes.get(..5)?, bytes.get(5..)?),
            6 | 7 | 18 => (bytes.get(..8)?, bytes.get(8..)?),
            5 | 19 => (self.metrics?, bytes),
            _ => return None,
        };
        let depth = usize::from(size[46]);
        match self.format {
            17..=19 if depth == 32 && color => {
                let length = read::<u32>(pixels, 0)? as usize;
                Some(GlyphBitmap::Png(PngGlyph {
                    data: pixels.get(4..4_usize.checked_add(length)?)?,
                    bearing_x: 0.0,
                    bearing_y: 0.0,
                    inner_bearing_x: f32::from(metrics[2] as i8),
                    inner_bearing_y: f32::from(metrics[3] as i8),
                    ppem_x: f32::from(size[44]),
                    ppem_y: f32::from(size[45]),
                    bottom_left: false,
                }))
            }
            // Byte-aligned bitmaps may also be BGRA at 32 bits per pixel.
            1 | 6 if matches!(depth, 1 | 2 | 4 | 8 | 32) => {
                let pitch = (usize::from(metrics[1]) * depth).div_ceil(8);
                pixels.get(..pitch * usize::from(metrics[0]))?;
                Some(GlyphBitmap::Other)
            }
            2 | 5 | 7 if matches!(depth, 1 | 2 | 4 | 8) => {
                let bits = usize::from(metrics[1]) * usize::from(metrics[0]) * depth;
                pixels.get(..bits.div_ceil(8))?;
                Some(GlyphBitmap::Other)
            }
            _ => None,
        }
    }
}
