//! The font programs PDF fonts embed: SFNT (TrueType and OpenType), bare CFF
//! and Type 1. SFNT tables and unhinted TrueType outlines use
//! `rentnerpdf_pdf::sfnt`. CFF and Type 1 outlines use `rentnerpdf_pdf::ps`.
//! TrueType hinting and VARC outlines use skrifa.

use crate::kurbo::BezPath;
use crate::pdf_font::FontData;
use crate::pdf_font::GlyphId;
use crate::pdf_font::UNITS_PER_EM;
use crate::util::hash128;
use rentnerpdf_pdf::ps::{self, CffFont, CffOutlines, Type1Font};
use rentnerpdf_pdf::sfnt::{self, PlatformId, Post, STANDARD_GLYPH_NAMES};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{
    DrawSettings, Engine, HintingInstance, HintingOptions, OutlineGlyphCollection,
    OutlineGlyphFormat, Target,
};
use skrifa::raw::FontRef;
use skrifa::{MetadataProvider, Tag};
use std::fmt::{Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

mod pen;
#[cfg(test)]
mod tests;

use pen::OutlinePath;

/// A parsed font program, shared by every PDF font that uses it.
///
/// The parsers borrow the program's bytes, so the program keeps only the bytes
/// and reads them again for each glyph; reading the table directory
/// and the headers costs little next to drawing an outline. What is expensive
/// to derive and owns its data is computed once and kept: the glyph name and
/// CID indexes and the hinting instance of fonts that need their instructions.
#[derive(Clone)]
pub(crate) struct FontProgram(Arc<Inner>);

struct Inner {
    hash: u128,
    data: FontData,
    format: Format,
    names: OnceLock<NameIndex>,
    cids: OnceLock<Box<[u16]>>,
    hinting: OnceLock<Option<HintingInstance>>,
}

enum Format {
    /// The font at `index` of an SFNT file or collection.
    Sfnt(u32),
    /// The font at `index` of the CFF data in `range`: a standalone CFF file,
    /// or the `CFF ` table of an SFNT that lacks the tables to read it as one.
    Cff {
        range: Range<usize>,
        index: u32,
    },
    Type1(Box<Type1Font>),
}

impl FontProgram {
    pub(crate) fn new(data: FontData, index: u32) -> Option<Self> {
        let bytes = data.as_ref().as_ref();
        let format = if let Ok(font) = FontRef::from_index(bytes, index) {
            sfnt_format(&font, bytes, index)?
        } else if is_type1(bytes) {
            Format::Type1(Box::new(Type1Font::new(bytes).ok()?))
        } else {
            let range = 0..bytes.len();
            CffFont::new(bytes, index).ok()?;
            Format::Cff { range, index }
        };

        Some(Self(Arc::new(Inner {
            hash: content_hash(bytes, index),
            data,
            format,
            names: OnceLock::new(),
            cids: OnceLock::new(),
            hinting: OnceLock::new(),
        })))
    }

    pub(crate) fn kind(&self) -> ProgramKind {
        match self.0.format {
            Format::Sfnt(_) => ProgramKind::Sfnt,
            Format::Cff { .. } => ProgramKind::Cff,
            Format::Type1(_) => ProgramKind::Type1,
        }
    }

    pub(crate) fn content_hash(&self) -> u128 {
        self.0.hash
    }

    pub(crate) fn has_cff_outlines(&self) -> bool {
        self.cff().is_some()
    }

    /// Whether the program is a standalone CID-keyed CFF font, whose glyphs are
    /// selected by CID.
    pub(crate) fn is_cid_keyed(&self) -> bool {
        matches!(self.0.format, Format::Cff { .. }) && self.cff().is_some_and(|cff| cff.is_cid())
    }

    /// The first glyph with the name `name`.
    pub(crate) fn glyph_by_name(&self, name: &str) -> Option<GlyphId> {
        self.0.names.get_or_init(|| NameIndex::new(self)).get(name)
    }

    /// The first glyph with the CID `cid` in a CID-keyed font.
    pub(crate) fn glyph_by_cid(&self, cid: u32) -> Option<GlyphId> {
        let cids = self.0.cids.get_or_init(|| self.cid_table());
        let glyph = *cids.get(cid as usize)?;
        (cid == 0 || glyph != 0).then(|| GlyphId::new(u32::from(glyph)))
    }

    pub(crate) fn builtin_encoding_glyph(&self, code: u8) -> Option<GlyphId> {
        let glyph = match &self.0.format {
            Format::Type1(font) => font.encoding()?.map(code),
            Format::Cff { .. } | Format::Sfnt(_) => self.cff()?.encoding()?.map(code),
        };

        glyph.map(from_raw)
    }

    pub(crate) fn builtin_encoding_glyph_name(&self, code: u8) -> Option<&str> {
        match &self.0.format {
            Format::Type1(font) => font.encoding()?.glyph_name(code),
            Format::Cff { .. } | Format::Sfnt(_) => {
                let cff = self.cff()?;
                cff_glyph_name(&cff, cff.encoding()?.map(code)?)
            }
        }
    }

    /// The glyph the Unicode `cmap` subtable maps `c` to.
    ///
    /// Type 1 and CFF programs have no such table and map nothing.
    pub(crate) fn cmap_glyph(&self, c: char) -> Option<GlyphId> {
        let cmap = self.tables()?.cmap().ok()?;
        let (_, record, subtable) = cmap.best_subtable()?;
        let mut code = u32::from(c);
        // A character Mac Roman cannot encode maps to nothing.
        if record.is_mac_roman() && code > 0x7f {
            code = u32::from(sfnt::mac_roman_encode(c)?);
        }
        let glyph = mapped(subtable.map(code));
        if glyph.is_none() && record.is_symbol() && code <= 0xff {
            return mapped(subtable.map(0xf000 + code));
        }

        glyph
    }

    pub(crate) fn cmap_subtables(&self) -> Vec<CmapSubtable<'_>> {
        let Some(cmap) = self.tables().and_then(|font| font.cmap().ok()) else {
            return Vec::new();
        };
        // The reader only reads the subtable formats that map characters.
        cmap.encoding_records()
            .filter_map(|record| {
                Some(CmapSubtable {
                    platform: match record.platform_id {
                        PlatformId::Unicode => CmapPlatform::Unicode,
                        PlatformId::Macintosh => CmapPlatform::Macintosh,
                        PlatformId::Windows => CmapPlatform::Windows,
                        _ => CmapPlatform::Other,
                    },
                    encoding_id: record.encoding_id,
                    subtable: cmap.subtable(&record).ok()?,
                })
            })
            .collect()
    }

    /// The advance width the `hmtx` table states for `glyph`, scaled to
    /// [`UNITS_PER_EM`]. Only SFNT programs with a units-per-em value have one.
    pub(crate) fn advance_width(&self, glyph: GlyphId) -> Option<f32> {
        let font = self.tables()?;
        let units_per_em = font
            .head()
            .ok()
            .map(|head| head.units_per_em())
            .filter(|&units| units != 0)?;
        let hmtx = font.hmtx().ok();
        let metrics = hmtx.map_or(0, |hmtx| hmtx.long_metric_count());
        let advance = if metrics == 0 {
            // A font that states no widths gives every glyph half an em.
            f32::from(units_per_em / 2)
        } else if glyph.to_u32() >= font.num_glyphs() {
            0.0
        } else {
            let index = (glyph.to_u32() as usize).min(metrics - 1);
            hmtx.and_then(|hmtx| hmtx.advance(index))
                .map_or(0.0, f32::from)
        };

        Some(advance * UNITS_PER_EM / f32::from(units_per_em))
    }

    /// The outline of `glyph`, in a [`UNITS_PER_EM`] em square.
    pub(crate) fn outline(&self, glyph: GlyphId) -> BezPath {
        let mut path = OutlinePath::new();
        match &self.0.format {
            Format::Sfnt(_) => {
                let raw = glyph.to_raw();
                let Some(font) = self.sfnt() else {
                    return BezPath::new();
                };
                let outlines = font.outline_glyphs();
                if matches!(
                    outlines.format(),
                    Some(OutlineGlyphFormat::Cff | OutlineGlyphFormat::Cff2)
                ) && let Some(tables) = self.tables()
                    && let Some(cff) = CffOutlines::new(&tables)
                {
                    let _ = cff.draw(
                        ps::GlyphId::new(glyph.to_u32()),
                        Some(UNITS_PER_EM),
                        &mut path,
                    );
                    return path.take();
                }
                let hinting = self.0.hinting.get_or_init(|| hinting_instance(&outlines));
                if let Some(instance) = hinting
                    && let Some(outline) = outlines.get(raw)
                    && outline
                        .draw(DrawSettings::hinted(instance, false), &mut path)
                        .is_ok()
                {
                    return path.take();
                }
                path = OutlinePath::new();
                if outlines.format() == Some(OutlineGlyphFormat::Glyf)
                    && let Some(tables) = self.tables()
                    && let Some(glyf) = tables.glyf_outlines()
                {
                    if let Some(outline) = glyf.get(sfnt::GlyphId::new(glyph.to_u32())) {
                        let _ = outline.draw_scaled(
                            &sfnt::Location::default(),
                            UNITS_PER_EM,
                            &mut path,
                        );
                    }
                } else if let Some(outline) = outlines.get(raw) {
                    let settings =
                        DrawSettings::unhinted(Size::new(UNITS_PER_EM), LocationRef::default());
                    let _ = outline.draw(settings, &mut path);
                }
            }
            Format::Cff { .. } => {
                let glyph = ps::GlyphId::new(glyph.to_u32());
                if let Some(cff) = self.cff()
                    && let Some(subfont) = cff
                        .subfont_index(glyph)
                        .and_then(|index| cff.subfont(index).ok())
                {
                    let _ = cff.draw(&subfont, glyph, Some(UNITS_PER_EM), &mut path);
                }
            }
            Format::Type1(font) => {
                let glyph = ps::GlyphId::new(glyph.to_u32());
                let _ = font.draw(glyph, Some(UNITS_PER_EM), &mut path);
            }
        }

        path.take()
    }

    fn bytes(&self) -> &[u8] {
        self.0.data.as_ref().as_ref()
    }

    fn sfnt(&self) -> Option<FontRef<'_>> {
        match self.0.format {
            Format::Sfnt(index) => FontRef::from_index(self.bytes(), index).ok(),
            _ => None,
        }
    }

    /// The tables of an SFNT program.
    fn tables(&self) -> Option<sfnt::FontRef<'_>> {
        match self.0.format {
            Format::Sfnt(index) => sfnt::FontRef::from_index(self.bytes(), index).ok(),
            _ => None,
        }
    }

    /// The CFF outlines: the program itself, or the `CFF ` table of an SFNT.
    fn cff(&self) -> Option<CffFont<'_>> {
        match &self.0.format {
            Format::Cff { range, index } => {
                CffFont::new(self.bytes().get(range.clone())?, *index).ok()
            }
            Format::Sfnt(_) => {
                let font = self.sfnt()?;
                let range = cff_table(&font, self.bytes())?;
                CffFont::new(self.bytes().get(range)?, 0).ok()
            }
            Format::Type1(_) => None,
        }
    }

    fn num_glyphs(&self) -> u32 {
        match &self.0.format {
            Format::Sfnt(_) => self.tables().map_or(0, |font| font.num_glyphs()),
            Format::Cff { .. } => self.cff().map_or(0, |cff| cff.num_glyphs()),
            Format::Type1(font) => font.num_glyphs(),
        }
    }

    /// The glyph of each CID in a CID-keyed font; zero marks a CID without one.
    fn cid_table(&self) -> Box<[u16]> {
        let Some(cff) = self.cff().filter(|cff| self.is_cid_keyed() && cff.is_cid()) else {
            return Box::default();
        };
        let Some(charset) = cff.charset() else {
            return Box::new([0]);
        };
        let num_glyphs = cff.num_glyphs();
        let cids = || {
            charset
                .iter()
                .filter(move |(glyph, _)| glyph.to_u32() < num_glyphs)
                .map(|(glyph, cid)| (glyph.to_u32() as u16, usize::from(cid.to_u16())))
        };
        let max_cid = cids().map(|(_, cid)| cid).max().unwrap_or(0);
        let mut glyphs = vec![0u16; max_cid + 1];
        // Glyph zero has CID zero, so that slot is already right and no later glyph takes it.
        for (glyph, cid) in cids() {
            if cid != 0 && glyphs[cid] == 0 {
                glyphs[cid] = glyph;
            }
        }
        glyphs.into_boxed_slice()
    }

    /// Calls `f` with each glyph and the name the program stores for it, in
    /// glyph order. Glyphs without a name are skipped.
    fn for_each_name(&self, mut f: impl FnMut(u32, &str)) {
        let mut visit = |glyph: u32, name: Option<&str>| {
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                f(glyph, name);
            }
        };
        let num_glyphs = self.num_glyphs();
        let cff_names = |visit: &mut dyn FnMut(u32, Option<&str>)| {
            let Some(cff) = self.cff().filter(|cff| !cff.is_cid()) else {
                return;
            };
            let Some(charset) = cff.charset() else {
                return;
            };
            // Iterating walks the ranges of charset formats 1 and 2 once, where looking up
            // each glyph scans them from the start.
            for (glyph, sid) in charset.iter() {
                let glyph = glyph.to_u32();
                if glyph >= num_glyphs {
                    break;
                }
                let name = cff
                    .string(sid)
                    .and_then(|bytes| std::str::from_utf8(bytes).ok());
                visit(glyph, name);
            }
        };
        match &self.0.format {
            Format::Type1(font) => {
                for glyph in 0..num_glyphs {
                    visit(glyph, font.glyph_name(ps::GlyphId::new(glyph)));
                }
            }
            Format::Cff { .. } => cff_names(&mut visit),
            Format::Sfnt(_) => {
                let post = self
                    .tables()
                    .and_then(|font| font.post().ok())
                    .filter(|post| post.num_names() != 0);
                match post {
                    Some(post) => {
                        // `Post::glyph_name` walks the string data up to the name for each
                        // glyph; the names are read once instead.
                        let strings: Vec<Option<&str>> = post.strings().collect();
                        let version = post.version();
                        for glyph in 0..num_glyphs {
                            let glyph_index = glyph as usize;
                            let name = if version == Post::VERSION_1_0 {
                                STANDARD_GLYPH_NAMES.get(glyph_index).copied()
                            } else {
                                // Version 2.0, the only other one with names: indices past
                                // the standard Macintosh names point into the string data.
                                post.glyph_name_index(glyph_index).and_then(|index| {
                                    let index = usize::from(index);
                                    match index.checked_sub(STANDARD_GLYPH_NAMES.len()) {
                                        Some(string) => strings.get(string).copied().flatten(),
                                        None => STANDARD_GLYPH_NAMES.get(index).copied(),
                                    }
                                })
                            };
                            visit(glyph, name);
                        }
                    }
                    None => cff_names(&mut visit),
                }
            }
        }
    }
}

impl Debug for FontProgram {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "FontProgram {{ .. }}")
    }
}

impl PartialEq for FontProgram {
    fn eq(&self, other: &Self) -> bool {
        self.content_hash() == other.content_hash()
    }
}

impl Eq for FontProgram {}

impl Hash for FontProgram {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.content_hash());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProgramKind {
    Sfnt,
    Cff,
    Type1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CmapPlatform {
    Unicode,
    Macintosh,
    Windows,
    Other,
}

/// One supported subtable of an SFNT `cmap` table.
pub(crate) struct CmapSubtable<'a> {
    platform: CmapPlatform,
    encoding_id: u16,
    subtable: sfnt::CmapSubtable<'a>,
}

impl CmapSubtable<'_> {
    pub(crate) fn platform(&self) -> CmapPlatform {
        self.platform
    }

    pub(crate) fn encoding_id(&self) -> u16 {
        self.encoding_id
    }

    /// The glyph the subtable maps `code` to, as the font stores it.
    pub(crate) fn map(&self, code: u32) -> Option<GlyphId> {
        mapped(self.subtable.map(code))
    }
}

/// The glyph names of a program, sorted by name and then glyph.
struct NameIndex {
    names: Box<[u8]>,
    // The byte range of a name in `names` and its glyph.
    entries: Box<[(u32, u32, u32)]>,
}

impl NameIndex {
    fn new(program: &FontProgram) -> Self {
        let mut names = Vec::new();
        let mut entries = Vec::new();
        program.for_each_name(|glyph, name| {
            let start = names.len() as u32;
            names.extend_from_slice(name.as_bytes());
            entries.push((start, names.len() as u32, glyph));
        });
        let name = |entry: &(u32, u32, u32)| &names[entry.0 as usize..entry.1 as usize];
        entries.sort_unstable_by(|a, b| name(a).cmp(name(b)).then(a.2.cmp(&b.2)));
        Self {
            names: names.into_boxed_slice(),
            entries: entries.into_boxed_slice(),
        }
    }

    fn get(&self, name: &str) -> Option<GlyphId> {
        let key = name.as_bytes();
        let index = self.entries.partition_point(|entry| self.name(entry) < key);
        let entry = self.entries.get(index)?;
        (self.name(entry) == key).then(|| GlyphId::new(entry.2))
    }

    fn name(&self, entry: &(u32, u32, u32)) -> &[u8] {
        self.names
            .get(entry.0 as usize..entry.1 as usize)
            .unwrap_or_default()
    }
}

fn cff_glyph_name<'a>(cff: &CffFont<'a>, glyph: ps::GlyphId) -> Option<&'a str> {
    if cff.is_cid() {
        return None;
    }

    let sid = cff.charset()?.string_id(glyph).ok()?;
    std::str::from_utf8(cff.string(sid)?).ok()
}

/// How to read the SFNT font `font` at `index` of `bytes`: as an SFNT, or through
/// its bare `CFF ` table when skrifa cannot read its outlines.
///
/// OpenType fonts embedded in PDFs sometimes only contain the tables needed for
/// their CFF outlines: they lack `maxp`, which tells the number of glyphs, or
/// the `head`, `hhea` and `hmtx` tables, without which skrifa reads neither
/// `glyf` nor `CFF ` outlines. A font without outlines either way is rejected,
/// so that its text is reported as missing instead of being drawn empty.
fn sfnt_format(font: &FontRef<'_>, bytes: &[u8], index: u32) -> Option<Format> {
    let tables = sfnt::FontRef::from_index(bytes, index).ok()?;
    let has_glyph_count = tables.num_glyphs() != 0;
    let has_outlines = font.outline_glyphs().format().is_some();
    if !(has_glyph_count && has_outlines)
        && let Some(range) = cff_table(font, bytes).filter(|range| {
            bytes
                .get(range.clone())
                .is_some_and(|cff| CffFont::new(cff, 0).is_ok())
        })
    {
        return Some(Format::Cff { range, index: 0 });
    }

    if !has_outlines {
        return None;
    }

    // Reject fonts with an invalid post table version, fixes pdf.js issue 9462.
    if tables.post().is_ok_and(|post| {
        ![
            Post::VERSION_1_0,
            Post::VERSION_2_0,
            Post::VERSION_2_5,
            Post::VERSION_3_0,
        ]
        .contains(&post.version())
    }) {
        return None;
    }

    Some(Format::Sfnt(index))
}

/// The instance that runs the TrueType instructions of a font that needs them
/// to assemble its glyphs, such as MingLiU and DFKai-SB (FreeType's "tricky"
/// fonts); `None` for other fonts, which are drawn unhinted.
///
/// The check reads the `name` table and checksums the instruction tables, so
/// it runs once per program, as does the instance's setup.
fn hinting_instance(outlines: &OutlineGlyphCollection<'_>) -> Option<HintingInstance> {
    if outlines.format() != Some(OutlineGlyphFormat::Glyf) || !outlines.require_interpreter() {
        return None;
    }

    // The settings skrifa prescribes for such fonts.
    let options = HintingOptions {
        engine: Engine::Interpreter,
        target: Target::Mono,
    };
    HintingInstance::new(
        outlines,
        Size::new(UNITS_PER_EM),
        LocationRef::default(),
        options,
    )
    .ok()
}

/// The byte range of the `CFF ` table of `font` within `bytes`.
fn cff_table(font: &FontRef<'_>, bytes: &[u8]) -> Option<Range<usize>> {
    let record = font
        .table_directory
        .table_records()
        .iter()
        .find(|record| record.tag() == Tag::new(b"CFF "))?;
    let start = record.offset() as usize;
    let range = start..start.checked_add(record.length() as usize)?;
    bytes.get(range.clone())?;
    Some(range)
}

/// Whether `data` is a Type 1 font, as PFA or PFB.
fn is_type1(data: &[u8]) -> bool {
    let check =
        |data: &[u8]| data.starts_with(b"%!PS-AdobeFont") || data.starts_with(b"%!FontType");
    check(data) || data.get(6..).is_some_and(check)
}

/// A mapping to glyph 0 is treated as unmapped.
fn mapped(glyph: Option<sfnt::GlyphId>) -> Option<GlyphId> {
    glyph
        .map(|glyph| glyph.to_u32())
        .filter(|&glyph| glyph != 0)
        .map(GlyphId::new)
}

fn from_raw(glyph: ps::GlyphId) -> GlyphId {
    GlyphId::new(glyph.to_u32())
}

pub(crate) fn content_hash(data: &[u8], index: u32) -> u128 {
    hash128(&(data, index))
}
