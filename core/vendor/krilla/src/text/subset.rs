//! Subsets of the font programs embedded in PDF documents.

mod cff;
mod glyf;
mod sfnt;

use std::borrow::Cow;
use std::fmt;
use std::hash::{Hash, Hasher};

use rustc_hash::FxHashMap;
use skrifa::raw::TableProvider;
use skrifa::Tag;

use super::font::Font;

const FAST_REMAP_LEN: usize = 1024;
const UNMAPPED_GID: u16 = u16::MAX;

#[derive(Clone, Debug)]
pub(super) struct GlyphRemapper {
    glyphs: Vec<u16>,
    fast: Box<[u16; FAST_REMAP_LEN]>,
    ids: FxHashMap<u16, u16>,
}

impl GlyphRemapper {
    pub(super) fn new() -> Self {
        let mut fast = Box::new([UNMAPPED_GID; FAST_REMAP_LEN]);
        fast[0] = 0;
        Self {
            glyphs: vec![0],
            fast,
            ids: FxHashMap::from_iter([(0, 0)]),
        }
    }

    #[inline]
    pub(super) fn get(&self, source: u16) -> Option<u16> {
        let idx = usize::from(source);
        if idx < FAST_REMAP_LEN {
            let mapped = self.fast[idx];
            if mapped != UNMAPPED_GID {
                return Some(mapped);
            }
            return self.ids.get(&source).copied();
        }
        self.ids.get(&source).copied()
    }

    #[inline]
    pub(super) fn remap(&mut self, source: u16) -> u16 {
        let idx = usize::from(source);
        if idx < FAST_REMAP_LEN {
            let mapped = self.fast[idx];
            if mapped != UNMAPPED_GID {
                return mapped;
            }
        }
        *self.ids.entry(source).or_insert_with(|| {
            let target = self.glyphs.len() as u16;
            self.glyphs.push(source);
            if idx < FAST_REMAP_LEN && target != UNMAPPED_GID {
                self.fast[idx] = target;
            }
            target
        })
    }

    pub(super) fn remapped_gids(&self) -> impl Iterator<Item = u16> + '_ {
        self.glyphs.iter().copied()
    }

    pub(super) fn num_gids(&self) -> u16 {
        self.glyphs.len() as u16
    }
}

impl PartialEq for GlyphRemapper {
    fn eq(&self, other: &Self) -> bool {
        self.glyphs == other.glyphs
    }
}

impl Eq for GlyphRemapper {}

impl Hash for GlyphRemapper {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.glyphs.hash(state);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    Table(&'static str),
    Glyph(u16),
    Cff,
    Size,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Table(tag) => write!(formatter, "invalid {tag} table"),
            Self::Glyph(glyph) => write!(formatter, "invalid glyph {glyph}"),
            Self::Cff => formatter.write_str("invalid CFF outlines"),
            Self::Size => formatter.write_str("font subset exceeds OpenType field sizes"),
        }
    }
}

pub(super) fn subset(font: &Font, glyphs: &GlyphRemapper) -> Result<Vec<u8>, Error> {
    let source = font.font_ref();
    let mut glyphs = glyphs.clone();
    if let Some(&glyph) = glyphs
        .glyphs
        .iter()
        .find(|&&glyph| u32::from(glyph) >= font.num_glyphs())
    {
        return Err(Error::Glyph(glyph));
    }

    let mut head = required(font, b"head", "head")?.to_vec();
    let mut hhea = required(font, b"hhea", "hhea")?.to_vec();
    let mut builder = sfnt::FontTables::default();

    let (metrics, maxp) = if let Some(outlines) = source.data_for_tag(Tag::new(b"CFF ")) {
        let cff = cff::subset(outlines.as_bytes(), &glyphs.glyphs).ok_or(Error::Cff)?;
        builder.add(b"CFF ", cff);
        let mut maxp = required(font, b"maxp", "maxp")?.to_vec();
        set_u16(&mut maxp, 4, glyph_count(&glyphs)?).ok_or(Error::Table("maxp"))?;
        (copy_metrics(font, &glyphs)?, maxp)
    } else {
        let outlines = if source.glyf().is_ok() {
            if font.location_ref().is_default() {
                let outlines = glyf::copy(font, &mut glyphs)?;
                for tag in [b"cvt ", b"fpgm", b"prep"] {
                    if let Some(table) = source.data_for_tag(Tag::new(tag)) {
                        builder.add(tag, table.as_bytes());
                    }
                }
                outlines
            } else {
                glyf::instantiate(font, &glyphs)?
            }
        } else if source.cff2().is_ok() {
            glyf::instantiate(font, &glyphs)?
        } else {
            return Err(Error::Table("outline"));
        };

        set_u16(&mut head, 50, u16::from(outlines.long_loca)).ok_or(Error::Table("head"))?;
        builder
            .add(b"glyf", outlines.glyf)
            .add(b"loca", outlines.loca);
        (outlines.metrics, outlines.maxp)
    };

    let (hmtx, long_metrics) = encode_metrics(&metrics)?;
    set_u16(&mut hhea, 34, long_metrics).ok_or(Error::Table("hhea"))?;
    builder
        .add(b"head", head)
        .add(b"hhea", hhea)
        .add(b"hmtx", hmtx)
        .add(b"maxp", maxp)
        .add(b"name", name_table(required(font, b"name", "name")?)?);

    if let Some(table) = source.data_for_tag(Tag::new(b"post")) {
        let mut post = table
            .as_bytes()
            .get(..32)
            .ok_or(Error::Table("post"))?
            .to_vec();
        post[..4].copy_from_slice(&0x0003_0000_u32.to_be_bytes());
        builder.add(b"post", post);
    }
    builder.finish()
}

fn required<'font>(
    font: &'font Font,
    tag: &[u8; 4],
    name: &'static str,
) -> Result<&'font [u8], Error> {
    font.font_ref()
        .data_for_tag(Tag::new(tag))
        .map(|table| table.as_bytes())
        .ok_or(Error::Table(name))
}

fn glyph_count(glyphs: &GlyphRemapper) -> Result<u16, Error> {
    u16::try_from(glyphs.glyphs.len()).map_err(|_| Error::Size)
}

type Metric = (u16, i16);

fn copy_metrics(font: &Font, glyphs: &GlyphRemapper) -> Result<Vec<Metric>, Error> {
    let hhea = required(font, b"hhea", "hhea")?;
    let count = usize::from(
        u16_at(hhea, 34)
            .filter(|&count| count > 0)
            .ok_or(Error::Table("hhea"))?,
    );
    let hmtx = required(font, b"hmtx", "hmtx")?;
    glyphs
        .glyphs
        .iter()
        .map(|&glyph| {
            let glyph = usize::from(glyph);
            let advance = u16_at(hmtx, glyph.min(count - 1) * 4)?;
            let bearing = if glyph < count {
                glyph * 4 + 2
            } else {
                count * 4 + (glyph - count) * 2
            };
            Some((advance, i16_at(hmtx, bearing)?))
        })
        .collect::<Option<_>>()
        .ok_or(Error::Table("hmtx"))
}

fn encode_metrics(metrics: &[Metric]) -> Result<(Vec<u8>, u16), Error> {
    let last_advance = metrics.last().ok_or(Error::Table("hmtx"))?.0;
    let count = metrics
        .iter()
        .rposition(|&(advance, _)| advance != last_advance)
        .map_or(1, |index| index + 2);
    let mut data = Vec::with_capacity(metrics.len() * 2 + count * 2);
    for (index, &(advance, bearing)) in metrics.iter().enumerate() {
        if index < count {
            data.extend_from_slice(&advance.to_be_bytes());
        }
        data.extend_from_slice(&bearing.to_be_bytes());
    }
    Ok((data, u16::try_from(count).map_err(|_| Error::Size)?))
}

fn name_table(source: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    let header = u16_at(source, 0).ok_or(Error::Table("name"))?;
    if header != 0 {
        return Ok(Cow::Borrowed(source));
    }

    let count = usize::from(u16_at(source, 2).ok_or(Error::Table("name"))?);
    let storage = usize::from(u16_at(source, 4).ok_or(Error::Table("name"))?);
    let records = source.get(6..6 + 12 * count).ok_or(Error::Table("name"))?;
    let storage = source.get(storage..).ok_or(Error::Table("name"))?;
    let mut output = vec![0; 6];
    let mut strings = Vec::new();
    let mut offsets = FxHashMap::default();
    for record in records.as_chunks::<12>().0.iter() {
        let platform = u16_at(record, 0).ok_or(Error::Table("name"))?;
        let encoding = u16_at(record, 2).ok_or(Error::Table("name"))?;
        let name = u16_at(record, 6).ok_or(Error::Table("name"))?;
        if !(platform == 0 || (platform == 3 && matches!(encoding, 0 | 1 | 10)))
            || !matches!(name, 0..=9 | 11..=14)
        {
            continue;
        }
        let length = usize::from(u16_at(record, 8).ok_or(Error::Table("name"))?);
        let offset = usize::from(u16_at(record, 10).ok_or(Error::Table("name"))?);
        let string = storage
            .get(offset..offset + length)
            .ok_or(Error::Table("name"))?;
        let start = u16::try_from(strings.len()).map_err(|_| Error::Size)?;
        let offset = *offsets.entry(string).or_insert_with(|| {
            strings.extend_from_slice(string);
            start
        });
        output.extend_from_slice(&record[..10]);
        output.extend_from_slice(&offset.to_be_bytes());
    }
    if output.len() == 6 {
        return Ok(Cow::Borrowed(source));
    }
    let count = u16::try_from((output.len() - 6) / 12).map_err(|_| Error::Size)?;
    let storage = u16::try_from(output.len()).map_err(|_| Error::Size)?;
    output[2..4].copy_from_slice(&count.to_be_bytes());
    output[4..6].copy_from_slice(&storage.to_be_bytes());
    output.extend_from_slice(&strings);
    Ok(Cow::Owned(output))
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn i16_at(bytes: &[u8], offset: usize) -> Option<i16> {
    Some(u16_at(bytes, offset)? as i16)
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn set_u16(bytes: &mut [u8], offset: usize, value: u16) -> Option<()> {
    bytes
        .get_mut(offset..offset.checked_add(2)?)?
        .copy_from_slice(&value.to_be_bytes());
    Some(())
}
