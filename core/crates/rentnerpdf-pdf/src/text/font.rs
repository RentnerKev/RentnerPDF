//! The font type: an OpenType font (a variable-font instance included) that documents embed.

use std::fmt::{Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use skrifa::FontRef;
use skrifa::instance::LocationRef;
use skrifa::raw::TableProvider;

use super::GlyphId;
use super::subset::GlyphRemapper;
use crate::data::Data;
use crate::hash::Prehashed;
use crate::matrix::Bounds;
use crate::sfnt;
use crate::sfnt::{bitmap::BitmapStrikes, svg::Svg};

/// A 4-byte OpenType tag, such as the name of a variation axis.
#[derive(Copy, Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Tag([u8; 4]);

impl Tag {
    /// A tag.
    pub fn new(tag: &[u8; 4]) -> Self {
        Self(*tag)
    }

    /// A tag from a string of 4 bytes.
    pub fn try_from_str(s: &str) -> Option<Self> {
        let tag: [u8; 4] = s.as_bytes().try_into().ok()?;
        Some(Self(tag))
    }

    /// The 4 bytes of the tag.
    pub fn get(&self) -> &[u8; 4] {
        &self.0
    }
}

/// A finite number, hashed by its bits.
#[derive(Copy, Clone, Debug, PartialEq)]
struct FiniteF32(f32);

impl FiniteF32 {
    fn new(value: f32) -> Option<Self> {
        value.is_finite().then_some(Self(value))
    }

    fn get(self) -> f32 {
        self.0
    }
}

impl Eq for FiniteF32 {}

impl Hash for FiniteF32 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// An OpenType font: a TrueType or OpenType font, or one font of a TrueType collection, at a
/// location in its design space if it is variable.
///
/// It holds the font data and some basic information about the font. Cloning and hashing are
/// cheap: equality and the hash depend on the immutable information read when the font was
/// created (index, checksum, size, variation coordinates and metrics), not on the whole data.
#[derive(Clone, Hash, Eq, PartialEq)]
pub struct Font(Arc<Prehashed<Repr>>);

/// A subset of a font as it is embedded.
pub(crate) struct FontSubset {
    pub(crate) deflated: Vec<u8>,
    pub(crate) bbox: Bounds,
    pub(crate) glyph_count: u32,
}

struct CachedSubset {
    mapping: Box<[u16]>,
    subset: Arc<FontSubset>,
}

struct Repr {
    font_info: Arc<FontInfo>,
    font_data: Data,
    subset: Mutex<Option<CachedSubset>>,
    /// The advance widths read so far, one slot per glyph (see [`Font::advance_width`]).
    advances: OnceLock<Box<[AtomicU32]>>,
    /// Whether the font has any table with colour or bitmap glyphs.
    color_tables: bool,
}

/// The tables that can hold glyphs other than outlines.
const COLOR_TABLES: [&[u8; 4]; 7] = [
    b"COLR", b"SVG ", b"sbix", b"CBDT", b"CBLC", b"EBDT", b"EBLC",
];

/// An advance slot that has not been read yet. Like [`NO_ADVANCE`] it is a NaN, which no
/// advance read from a font is.
const UNREAD_ADVANCE: u32 = u32::MAX;
/// An advance slot of a glyph without an advance width.
const NO_ADVANCE: u32 = u32::MAX - 1;

impl Hash for Repr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Distinct font information means a distinct font. The reverse does not have to hold:
        // the checksum is a `u32`. The whole data would be the proper key but costs too much
        // for fonts of several megabytes; equal metrics and names with equal checksums but
        // different data are not a practical case.
        self.font_info.hash(state);
    }
}

impl Font {
    /// A font from data. `index` selects the font of a TrueType collection and is 0
    /// otherwise. Returns `None` if the index is invalid or the font cannot be read. For a
    /// variable font at a given location use [`Font::new_variable`].
    pub fn new(data: Data, index: u32) -> Option<Self> {
        Self::new_variable(data, index, &[])
    }

    /// Like [`Font::new`], at the given variation coordinates of a variable font.
    pub fn new_variable(data: Data, index: u32, variation_coords: &[(Tag, f32)]) -> Option<Self> {
        let font_ref = FontRef::from_index(data.as_ref(), index).ok()?;
        let tables = sfnt::FontRef::from_index(data.as_ref(), index).ok()?;
        let font_info = FontInfo::new(&font_ref, &tables, variation_coords)?;
        let color_tables = COLOR_TABLES
            .iter()
            .any(|tag| tables.table_data(Tag::new(tag)).is_some());
        Some(Font(Arc::new(Prehashed::new(Repr {
            font_data: data,
            font_info: Arc::new(font_info),
            subset: Mutex::new(None),
            advances: OnceLock::new(),
            color_tables,
        }))))
    }

    pub(crate) fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The subset for the glyphs; the last one is kept with the font, because documents
    /// that embed the same glyphs again (a font used on a new page is not, but a render
    /// of the same document is) need the same bytes.
    pub(crate) fn subset(
        &self,
        glyphs: &GlyphRemapper,
        build: fn(&Font, &GlyphRemapper) -> Result<FontSubset, String>,
    ) -> Result<Arc<FontSubset>, String> {
        let cache = || self.0.subset.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = cache().as_ref()
            && entry.mapping.iter().copied().eq(glyphs.remapped_gids())
        {
            return Ok(Arc::clone(&entry.subset));
        }

        let mut subset = build(self, glyphs)?;
        // Keep one small result with this font instance, without the encoder's spare
        // capacity. Subsetting runs outside the lock so unrelated renders can make progress.
        let keep = glyphs.num_gids() <= 1024 && subset.deflated.len() <= 64 * 1024;
        if keep {
            subset.deflated.shrink_to_fit();
        }
        let subset = Arc::new(subset);
        if keep {
            *cache() = Some(CachedSubset {
                mapping: glyphs.remapped_gids().collect(),
                subset: Arc::clone(&subset),
            });
        }
        Ok(subset)
    }

    pub(crate) fn postscript_name(&self) -> Option<&str> {
        self.0.font_info.postscript_name.as_deref()
    }

    pub(crate) fn is_last_resort(&self) -> bool {
        self.0.font_info.is_last_resort
    }

    /// Whether all glyphs have outlines and none has colour: the font can be a CID font alone.
    pub(crate) fn is_pure_cid(&self) -> bool {
        self.0.font_info.can_be_cid_font() && !self.0.font_info.has_color_tables
    }

    pub(crate) fn is_apple_color_emoji(&self) -> bool {
        self.0.font_info.is_apple_color_emoji
    }

    pub(crate) fn index(&self) -> u32 {
        self.0.font_info.index
    }

    pub(crate) fn font_info(&self) -> &FontInfo {
        &self.0.font_info
    }

    pub(crate) fn cap_height(&self) -> Option<f32> {
        self.0.font_info.cap_height.map(FiniteF32::get)
    }

    pub(crate) fn ascent(&self) -> f32 {
        self.0.font_info.ascent.get()
    }

    pub(crate) fn weight(&self) -> f32 {
        self.0.font_info.weight.get()
    }

    pub(crate) fn stretch(&self) -> f32 {
        self.0.font_info.stretch.get()
    }

    pub(crate) fn descent(&self) -> f32 {
        self.0.font_info.descent.get()
    }

    /// Whether some glyphs may be colour or bitmap glyphs. A font without such tables draws
    /// every glyph from its outline.
    pub(crate) fn has_color_tables(&self) -> bool {
        self.0.color_tables
    }

    pub(crate) fn num_glyphs(&self) -> u32 {
        self.0.font_info.num_glyphs
    }

    pub(crate) fn is_monospaced(&self) -> bool {
        self.0.font_info.is_monospaced
    }

    pub(crate) fn italic_angle(&self) -> f32 {
        self.0.font_info.italic_angle.get()
    }

    /// The units per em of the font.
    pub fn units_per_em(&self) -> f32 {
        f32::from(self.0.font_info.units_per_em)
    }

    pub(crate) fn bbox(&self) -> Bounds {
        self.0.font_info.global_bbox
    }

    /// The location of the font in its design space.
    pub(crate) fn location(&self) -> &sfnt::Location {
        &self.0.font_info.location
    }

    /// The location of the font for the readers that are still `skrifa`'s (colour, SVG and
    /// CFF glyphs).
    pub(crate) fn location_ref(&self) -> LocationRef<'_> {
        (&self.0.font_info.skrifa_location).into()
    }

    /// The font tables. Reading the table directory again is cheap; it cannot fail for a
    /// font that was created, so `None` is only a defensive answer.
    pub(crate) fn font_ref(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(self.0.font_data.as_ref(), self.0.font_info.index).ok()
    }

    /// The font tables, read by [`sfnt`]; `None` only as [`Font::font_ref`] is.
    pub(crate) fn tables(&self) -> Option<sfnt::FontRef<'_>> {
        sfnt::FontRef::from_index(self.0.font_data.as_ref(), self.0.font_info.index).ok()
    }

    pub(crate) fn font_data(&self) -> &Data {
        &self.0.font_data
    }

    /// The advance width of a glyph in font units, at the location of the font.
    ///
    /// Text drawing asks for every glyph it places, so each width is read from the font once
    /// and kept with the font, which documents share.
    pub(crate) fn advance_width(&self, glyph_id: GlyphId) -> Option<f32> {
        let advances = self.0.advances.get_or_init(|| {
            (0..self.num_glyphs())
                .map(|_| AtomicU32::new(UNREAD_ADVANCE))
                .collect()
        });
        let Some(slot) = usize::try_from(glyph_id.to_u32())
            .ok()
            .and_then(|index| advances.get(index))
        else {
            return self.read_advance_width(glyph_id);
        };
        match slot.load(Ordering::Relaxed) {
            UNREAD_ADVANCE => {
                let advance = self
                    .read_advance_width(glyph_id)
                    .filter(|advance| !advance.is_nan());
                let bits = advance.map_or(NO_ADVANCE, f32::to_bits);
                slot.store(bits, Ordering::Relaxed);
                advance
            }
            NO_ADVANCE => None,
            bits => Some(f32::from_bits(bits)),
        }
    }

    pub(super) fn read_advance_width(&self, glyph_id: GlyphId) -> Option<f32> {
        self.tables()?
            .glyph_metrics(self.location())
            .advance_width(glyph_id)
    }
}

impl Debug for Font {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font")
            .field("postscript_name", &self.postscript_name())
            .field("index", &self.index())
            .finish_non_exhaustive()
    }
}

/// What distinguishes a font from others, and what the embedding needs to know about it.
#[derive(Debug, Hash, Eq, PartialEq)]
pub(crate) struct FontInfo {
    index: u32,
    checksum: u32,
    data_len: usize,
    // `location` derives from `var_coords`, which is kept so that equal fonts compare equal.
    var_coords: Vec<(Tag, FiniteF32)>,
    location: sfnt::Location,
    /// The same location for `skrifa`.
    skrifa_location: skrifa::instance::Location,
    units_per_em: u16,
    global_bbox: Bounds,
    num_glyphs: u32,
    postscript_name: Option<String>,
    is_apple_color_emoji: bool,
    ascent: FiniteF32,
    descent: FiniteF32,
    cap_height: Option<FiniteF32>,
    is_monospaced: bool,
    italic_angle: FiniteF32,
    weight: FiniteF32,
    has_glyf: bool,
    has_cff: bool,
    has_cff2: bool,
    has_color_tables: bool,
    is_last_resort: bool,
    stretch: FiniteF32,
}

impl FontInfo {
    fn new(
        font_ref: &FontRef<'_>,
        tables: &sfnt::FontRef<'_>,
        var_coords: &[(Tag, f32)],
    ) -> Option<Self> {
        let index = tables.collection_index().unwrap_or_default();
        let location = tables.location(var_coords.iter().copied());
        let mut skrifa_location = skrifa::instance::Location::new(location.coords().len());
        for (coord, source) in skrifa_location
            .coords_mut()
            .iter_mut()
            .zip(location.coords())
        {
            *coord = skrifa::raw::types::F2Dot14::from_bits(source.to_bits());
        }
        let data_len = tables.data().len();
        let checksum = tables.head().ok()?.checksum_adjustment();
        let num_glyphs = tables.num_glyphs();

        let metrics = tables.metrics(&location);
        let os_2 = tables.os2().ok();
        let ascent = FiniteF32::new(
            os_2.as_ref()
                .map_or(metrics.ascent, |s| f32::from(s.s_typo_ascender())),
        )?;
        let descent = FiniteF32::new(
            os_2.as_ref()
                .map_or(metrics.descent, |s| f32::from(s.s_typo_descender())),
        )?;
        let is_monospaced = metrics.is_monospace;
        let cap_height = match metrics.cap_height {
            Some(height) => Some(FiniteF32::new(height)?),
            None => None,
        };
        let italic_angle = FiniteF32::new(metrics.italic_angle)?;
        let attributes = sfnt::Attributes::new(tables);
        let weight = FiniteF32::new(attributes.weight)?;
        let stretch = FiniteF32::new(attributes.stretch)?;
        let units_per_em = metrics.units_per_em;

        let upem = f32::from(units_per_em);
        let global_bbox = metrics
            .bounds
            .and_then(|b| checked_bounds(b.x_min, b.y_min, b.x_max, b.y_max))
            .unwrap_or(Bounds::from_ltrb(0.0, 0.0, upem, upem));

        // The first PostScript name that lies within the table.
        let postscript_name = tables.name().ok().and_then(|name| {
            name.records()
                .filter(|record| record.name_id == sfnt::POSTSCRIPT_NAME)
                .find_map(|record| name.string(&record))
                .map(|string| string.to_string())
        });
        let strikes = BitmapStrikes::new(tables);
        let is_apple_color_emoji = strikes.as_ref().is_some_and(BitmapStrikes::is_sbix)
            && tables
                .names(sfnt::POSTSCRIPT_NAME)
                .any(|name| name.chars().eq("AppleColorEmoji".chars()));

        let has_glyf = tables.table_data(Tag::new(b"glyf")).is_some();
        let has_cff = font_ref.cff().is_ok();
        let has_cff2 = font_ref.cff2().is_ok();
        let has_color_tables =
            super::colr::has_colr_table(tables) || Svg::new(tables).is_some() || strikes.is_some();
        let is_last_resort = postscript_name.as_deref() == Some("LastResort");

        Some(FontInfo {
            index,
            data_len,
            checksum,
            var_coords: var_coords
                .iter()
                .map(|(tag, value)| (*tag, FiniteF32::new(*value).unwrap_or(FiniteF32(0.0))))
                .collect(),
            location,
            skrifa_location,
            num_glyphs,
            units_per_em,
            postscript_name,
            is_apple_color_emoji,
            ascent,
            cap_height,
            has_glyf,
            has_cff,
            has_cff2,
            has_color_tables,
            is_last_resort,
            descent,
            is_monospaced,
            weight,
            stretch,
            italic_angle,
            global_bbox,
        })
    }

    pub(crate) fn can_be_cid_font(&self) -> bool {
        self.has_cff || self.has_glyf || self.has_cff2
    }
}

/// The box if the corners are finite and ordered.
fn checked_bounds(left: f32, top: f32, right: f32, bottom: f32) -> Option<Bounds> {
    let finite = [left, top, right, bottom]
        .iter()
        .all(|value| value.is_finite());
    (finite && left <= right && top <= bottom)
        .then_some(Bounds::from_ltrb(left, top, right, bottom))
}
