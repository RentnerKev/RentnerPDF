//! A reader for SFNT fonts (TrueType and OpenType, alone or in a
//! collection) and the tables that the engine and `interpreter`
//! read.
//!
//! The reader follows the reading model of fontations' `read-fonts` and the
//! font metadata, unhinted TrueType outlines, variation locations and metrics
//! of `skrifa`, which it replaces (#269), so that fonts read the same way,
//! malformed ones included:
//! - Opening a font checks the table directory, and reading a table checks
//!   the table's fixed header.
//! - Every read is bounded. An array that a font declares longer than its
//!   table reads as empty, and a field past the end reads as absent.

pub mod layout;

mod attributes;
mod avar;
pub(crate) mod bitmap;
mod cmap;
mod fixed;
mod fvar;
mod glyf;
#[cfg(test)]
mod glyph_image_tests;
mod gvar;
mod head;
mod hhea;
mod hinting;
mod hmtx;
pub(crate) mod hvar;
mod maxp;
mod metrics;
mod mvar;
mod name;
mod os2;
mod outline;
mod post;
pub(crate) mod read;
pub(crate) mod svg;
#[cfg(test)]
mod tests;
mod varc;
#[cfg(test)]
mod variation_tests;
pub(crate) mod variations;

use std::fmt::{self, Display, Formatter};

pub use attributes::{Attributes, Style};
pub use cmap::{Cmap, CmapSubtable, EncodingRecord, PlatformId, UnicodeMap};
pub use fixed::{F2Dot14, Fixed};
pub use fvar::{Axis as VariationAxis, Location};
pub use head::Head;
pub use hhea::Hhea;
pub use hinting::{HintError, Hinting};
pub use hmtx::Hmtx;
pub use maxp::Maxp;
pub use metrics::{BoundingBox, Decoration, GlyphMetrics, Metrics};
pub use name::{Name, NameRecord, NameString, POSTSCRIPT_NAME, mac_roman_decode, mac_roman_encode};
pub use os2::Os2;
pub use outline::{DrawError, GlyfOutline, GlyfOutlines};
pub use post::{Post, STANDARD_GLYPH_NAMES};
pub use varc::{VarcError, VarcOutline, VarcOutlines};

use read::{Records, field, read};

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

/// The index of a glyph in a font.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct GlyphId(u32);

impl GlyphId {
    /// A glyph id.
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// The glyph id as a number.
    pub const fn to_u32(self) -> u32 {
        self.0
    }
}

/// Why a font or one of its tables cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The data ends before a structure that it declares.
    OutOfBounds,
    /// The data starts with neither a font nor a font collection.
    InvalidFont,
    /// The collection has no font at this index, or the data is a single
    /// font and the index is not 0.
    InvalidCollectionIndex(u32),
    /// The font has no table with this tag.
    MissingTable(Tag),
    /// A table or subtable has a format the reader does not know.
    UnknownFormat(u16),
    /// An offset is 0, which marks a missing subtable.
    NullOffset,
}

impl Display for ReadError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBounds => f.write_str("the font data ends early"),
            Self::InvalidFont => f.write_str("not a TrueType or OpenType font"),
            Self::InvalidCollectionIndex(index) => write!(f, "no font at index {index}"),
            Self::MissingTable(tag) => {
                write!(f, "missing table `{}`", String::from_utf8_lossy(tag.get()))
            }
            Self::UnknownFormat(format) => write!(f, "unknown format {format}"),
            Self::NullOffset => f.write_str("a subtable offset is 0"),
        }
    }
}

impl std::error::Error for ReadError {}

/// The `sfntVersion` of TrueType outlines.
const TRUETYPE: u32 = 0x0001_0000;
/// The `sfntVersion` of CFF outlines.
const OPENTYPE: u32 = u32::from_be_bytes(*b"OTTO");
/// The `sfntVersion` of Apple's TrueType fonts.
const APPLE_TRUETYPE: u32 = u32::from_be_bytes(*b"true");
/// The tag of a font collection.
const COLLECTION: u32 = u32::from_be_bytes(*b"ttcf");

/// The size of a table record in the table directory.
const TABLE_RECORD: usize = 16;

/// A font in memory: its data and its table directory.
#[derive(Clone, Copy)]
pub struct FontRef<'a> {
    data: &'a [u8],
    records: Records<'a>,
    /// Whether the tags are strictly ascending, so a binary search finds them.
    sorted: bool,
    collection_index: Option<u32>,
}

impl<'a> FontRef<'a> {
    /// The font that `data` holds; `data` must not be a collection.
    pub fn new(data: &'a [u8]) -> Result<Self, ReadError> {
        Self::with_directory(data, data, None)
    }

    /// The font at `index` of a collection, or the font of a file that holds
    /// one font when `index` is 0.
    pub fn from_index(data: &'a [u8], index: u32) -> Result<Self, ReadError> {
        match collection_offsets(data) {
            Some(offsets) => {
                let offset = offsets
                    .get(index as usize)
                    .ok_or(ReadError::InvalidCollectionIndex(index))?;
                let directory = data.get(offset as usize..).ok_or(ReadError::OutOfBounds)?;
                Self::with_directory(data, directory, Some(index))
            }
            None => {
                let font = Self::new(data)?;
                if index == 0 {
                    Ok(font)
                } else {
                    Err(ReadError::InvalidCollectionIndex(index))
                }
            }
        }
    }

    fn with_directory(
        data: &'a [u8],
        directory: &'a [u8],
        collection_index: Option<u32>,
    ) -> Result<Self, ReadError> {
        // sfntVersion, numTables, searchRange, entrySelector, rangeShift.
        if directory.len() < 12 {
            return Err(ReadError::OutOfBounds);
        }
        let version: u32 = field(directory, 0);
        if ![TRUETYPE, OPENTYPE, APPLE_TRUETYPE].contains(&version) {
            return Err(ReadError::InvalidFont);
        }
        let num_tables: u16 = field(directory, 4);
        let records = Records::new(directory, 12, usize::from(num_tables), TABLE_RECORD);
        let mut previous = [0; 4];
        let sorted = records.iter().all(|record| {
            let tag = record_tag(record);
            let ascending = tag > previous;
            previous = tag;
            ascending
        });
        Ok(Self {
            data,
            records,
            sorted,
            collection_index,
        })
    }

    /// All data of the file, including other fonts of a collection.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// The index of the font in its collection; `None` for a single font.
    pub fn collection_index(&self) -> Option<u32> {
        self.collection_index
    }

    /// The tags of the tables, in directory order.
    pub fn table_tags(self) -> impl Iterator<Item = Tag> + 'a {
        self.records
            .iter()
            .map(|record| Tag::new(&record_tag(record)))
    }

    /// The data of the table with `tag`; `None` if the font has no such
    /// table or the table lies outside the data.
    pub fn table_data(&self, tag: Tag) -> Option<&'a [u8]> {
        self.data.get(self.table_range(tag)?)
    }

    /// The table's byte range within the source file.
    pub fn table_range(&self, tag: Tag) -> Option<std::ops::Range<usize>> {
        let tag = *tag.get();
        let index = if self.sorted {
            binary_search(self.records, tag)
        } else {
            self.records
                .iter()
                .position(|record| record_tag(record) == tag)
        }?;
        let record = self.records.get(index)?;
        let offset: u32 = field(record, 8);
        let length: u32 = field(record, 12);
        // An offset of 0 marks a missing table.
        if offset == 0 {
            return None;
        }
        let start = offset as usize;
        let end = start.checked_add(length as usize)?;
        (end <= self.data.len()).then_some(start..end)
    }

    fn expect_table(&self, tag: &[u8; 4]) -> Result<&'a [u8], ReadError> {
        let tag = Tag::new(tag);
        self.table_data(tag).ok_or(ReadError::MissingTable(tag))
    }

    /// The `head` table.
    pub fn head(&self) -> Result<Head<'a>, ReadError> {
        Head::read(self.expect_table(b"head")?)
    }

    /// The `hhea` table.
    pub fn hhea(&self) -> Result<Hhea<'a>, ReadError> {
        Hhea::read(self.expect_table(b"hhea")?)
    }

    /// The `hmtx` table, with as many long metrics as `hhea` states.
    pub fn hmtx(&self) -> Result<Hmtx<'a>, ReadError> {
        let long_metrics = self.hhea()?.number_of_h_metrics();
        Ok(Hmtx::read(self.expect_table(b"hmtx")?, long_metrics))
    }

    /// The `maxp` table.
    pub fn maxp(&self) -> Result<Maxp<'a>, ReadError> {
        Maxp::read(self.expect_table(b"maxp")?)
    }

    /// The `OS/2` table.
    pub fn os2(&self) -> Result<Os2<'a>, ReadError> {
        Os2::read(self.expect_table(b"OS/2")?)
    }

    /// The `post` table.
    pub fn post(&self) -> Result<Post<'a>, ReadError> {
        Post::read(self.expect_table(b"post")?)
    }

    /// The `name` table.
    pub fn name(&self) -> Result<Name<'a>, ReadError> {
        Name::read(self.expect_table(b"name")?)
    }

    /// The `cmap` table.
    pub fn cmap(&self) -> Result<Cmap<'a>, ReadError> {
        Cmap::read(self.expect_table(b"cmap")?)
    }

    /// The number of glyphs that `maxp` states, or 0 without one.
    pub fn num_glyphs(&self) -> u32 {
        self.maxp().map_or(0, |maxp| u32::from(maxp.num_glyphs()))
    }

    /// Variation axes in font order. Static fonts have no axes.
    pub fn variation_axes(&self) -> impl Iterator<Item = VariationAxis> + 'a {
        self.fvar().into_iter().flat_map(fvar::Fvar::axes)
    }

    /// The location of the user coordinates of `settings` (an axis tag and
    /// a value, such as `wght` and 700) in the design space of the font:
    /// one normalized coordinate per axis of `fvar`, mapped by `avar`.
    /// Values are clamped to the axis range; a setting applies to every
    /// axis with its tag, and a later setting for an axis wins. Without
    /// `fvar` the location has no coordinates.
    pub fn location(&self, settings: impl IntoIterator<Item = (Tag, f32)>) -> Location {
        let avar = self
            .table_data(Tag::new(b"avar"))
            .and_then(|data| avar::Avar::read(data).ok());
        fvar::location(self.fvar(), avar, settings)
    }

    fn fvar(&self) -> Option<fvar::Fvar<'a>> {
        self.table_data(Tag::new(b"fvar"))
            .and_then(|data| fvar::Fvar::read(data).ok())
    }

    /// The metrics of the font at `location`, in font units.
    pub fn metrics(&self, location: &Location) -> Metrics {
        Metrics::new(self, location)
    }

    /// The advance widths and left side bearings of the glyphs at
    /// `location`, in font units.
    pub fn glyph_metrics<'l>(&self, location: &'l Location) -> GlyphMetrics<'l>
    where
        'a: 'l,
    {
        GlyphMetrics::new(self, location)
    }

    /// The TrueType outlines of the font: `None` if it lacks a `head`,
    /// `loca`, `glyf` or `hmtx` (with `hhea`) table that can be read.
    pub fn glyf_outlines(&self) -> Option<GlyfOutlines<'a>> {
        GlyfOutlines::new(self)
    }

    /// The variable composite data and base outlines of the font.
    pub fn varc_outlines(&self) -> Option<VarcOutlines<'a>> {
        VarcOutlines::new(self)
    }

    /// The strings of the `name` table with the name ID `name_id`, in
    /// table order. A string that lies outside the table is empty.
    pub fn names(self, name_id: u16) -> impl Iterator<Item = NameString<'a>> + 'a {
        let name = self.name().ok();
        name.into_iter().flat_map(move |name| {
            name.records()
                .filter(move |record| record.name_id == name_id)
                .map(move |record| name.string(&record).unwrap_or_default())
        })
    }
}

/// The offsets of the table directories of a collection; `None` if `data`
/// is not a collection.
fn collection_offsets(data: &[u8]) -> Option<read::Array<'_, u32>> {
    // ttcTag, majorVersion, minorVersion, numFonts.
    if data.len() < 12 || read::<u32>(data, 0)? != COLLECTION {
        return None;
    }
    let num_fonts: u32 = field(data, 8);
    Some(read::Array::new(data, 12, num_fonts as usize))
}

fn record_tag(record: &[u8]) -> [u8; 4] {
    record
        .get(..4)
        .and_then(|tag| tag.try_into().ok())
        .unwrap_or_default()
}

fn binary_search(records: Records<'_>, tag: [u8; 4]) -> Option<usize> {
    let (mut low, mut high) = (0, records.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let found = record_tag(records.get(middle)?);
        match found.cmp(&tag) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => return Some(middle),
        }
    }
    None
}
