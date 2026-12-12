//! CFF (version 1) fonts, as PDFs embed them, following read-fonts'
//! `CffFontRef`.

use std::ops::Range;

use super::charset::Charset;
use super::charstring::{self, Context};
use super::dict::{self, Entry};
use super::encoding::PredefinedEncoding;
use super::fd_select::FdSelect;
use super::fixed::Fixed;
use super::index::{CffTable, Index};
use super::tables::STANDARD_ENCODING;
use super::transform::{self, ScaledFontMatrix, Transform};
use super::{Error, GlyphId, Sid};
use crate::fonts::pen::OutlinePen;

/// A font of a CFF FontSet.
#[derive(Clone)]
pub struct CffFont<'a> {
    data: &'a [u8],
    /// The units per em that the Top DICT's FontMatrix implies, else 1000.
    upem: i32,
    global_subrs: Index<'a>,
    top_dict: TopDict<'a>,
}

impl<'a> CffFont<'a> {
    /// The font at `index` of the CFF data.
    pub fn new(data: &'a [u8], index: u32) -> Result<Self, Error> {
        let cff = CffTable::read(data)?;
        let top_dict_data = cff.top_dicts.get(index as usize)?;
        u16::try_from(index).map_err(|_| Error::OutOfBounds)?;
        let top_dict = TopDict::new(data, top_dict_data, Index::Objects(cff.strings))?;
        let upem = top_dict.matrix.map_or(1000, |matrix| matrix.scale);
        Ok(Self {
            data,
            upem,
            global_subrs: Index::Objects(cff.global_subrs),
            top_dict,
        })
    }

    /// Whether the font is CID-keyed: its charset maps glyphs to CIDs.
    pub fn is_cid(&self) -> bool {
        matches!(self.top_dict.kind, Kind::Cid { .. })
    }

    /// The number of glyphs (charstrings).
    pub fn num_glyphs(&self) -> u32 {
        self.top_dict.charstrings.count()
    }

    /// The string of `sid`: a standard string or one of the String INDEX.
    /// `None` for CID-keyed fonts, whose SIDs are only standard strings.
    pub fn string(&self, sid: Sid) -> Option<&'a [u8]> {
        match sid.resolve_standard() {
            Ok(string) => Some(string.as_bytes()),
            Err(index) => match &self.top_dict.kind {
                Kind::Sid { strings, .. } => strings.get(index).ok(),
                Kind::Cid { .. } => None,
            },
        }
    }

    /// The charset: glyphs to SIDs, or to CIDs in a CID-keyed font.
    pub fn charset(&self) -> Option<Charset<'a>> {
        Charset::new(
            self.data,
            self.top_dict.charset_offset.get()?,
            self.top_dict.charstrings.count(),
        )
        .ok()
    }

    /// The encoding: character codes to glyphs.
    pub fn encoding(&self) -> Option<CffEncoding<'a>> {
        let charset = self.charset()?;
        let encoding = RawEncoding::new(self.data, self.top_dict.encoding_offset.get()?).ok()?;
        Some(CffEncoding { encoding, charset })
    }

    /// The index of the subfont (Font DICT) of `glyph`: 0 unless the font
    /// is CID-keyed; `None` if the FDSelect does not cover the glyph.
    pub fn subfont_index(&self, glyph: GlyphId) -> Option<u16> {
        match &self.top_dict.kind {
            Kind::Sid { .. } => Some(0),
            Kind::Cid { fd_select, .. } => fd_select
                .as_ref()
                .map_or(Some(0), |fd_select| fd_select.font_index(glyph)),
        }
    }

    /// The subfont at `index`: the Private DICT values that charstrings
    /// need. For a CID-keyed font, the Font DICT at `index`.
    pub fn subfont(&self, index: u16) -> Result<Subfont, Error> {
        match &self.top_dict.kind {
            Kind::Sid { private_dict, .. } => Subfont::new(
                self.data,
                private_dict.start as usize..private_dict.end as usize,
                None,
            ),
            Kind::Cid { fd_array, .. } => {
                let font_dict = FontDict::new(fd_array.get(usize::from(index))?)?;
                Subfont::new(self.data, font_dict.private_dict_range, font_dict.matrix)
            }
        }
    }

    /// Draws `glyph` of `subfont` to `pen`: unscaled in font units, or at
    /// `ppem` pixels per em. Returns the advance width if the charstring or
    /// the Private DICT states one.
    pub fn draw(
        &self,
        subfont: &Subfont,
        glyph: GlyphId,
        ppem: Option<f32>,
        pen: &mut impl OutlinePen,
    ) -> Result<Option<f32>, Error> {
        let transform = self.transform(subfont, ppem);
        let subrs = if subfont.subrs_offset != 0 {
            let data = self
                .data
                .get(subfont.subrs_offset as usize..)
                .ok_or(Error::OutOfBounds)?;
            Index::new(data)?
        } else {
            Index::Empty
        };
        let charstrings = &self.top_dict.charstrings;
        let charstring = charstrings.get(glyph.to_u32() as usize)?;
        let context = CffContext {
            cff1_data: Some(self.data),
            charstrings,
            global_subrs: &self.global_subrs,
            subrs: &subrs,
        };
        let width = match charstring::draw(&context, charstring, transform, None, pen)? {
            Some(width) => Some(width + subfont.nominal_width),
            None => subfont.default_width,
        };
        Ok(width.map(|width| transform.transform_h_metric(width).to_f32().max(0.0)))
    }

    /// The matrix and scale for a subfont at `ppem`, as FreeType combines
    /// the matrices of the Top DICT and the Font DICT.
    fn transform(&self, subfont: &Subfont, ppem: Option<f32>) -> Transform {
        let mut scale = ppem.map(|ppem| Transform::compute_scale(ppem, self.upem));
        let matrix = combined_matrix(self.top_dict.matrix, subfont.matrix);
        if let Some(matrix) = &matrix {
            // A matrix whose units per em differ from the font's forces a
            // scale, also for unscaled outlines.
            if matrix.scale != self.upem {
                let original = scale.unwrap_or(Fixed::from_i32(64));
                scale = Some(
                    original.mul_div(Fixed::from_bits(self.upem), Fixed::from_bits(matrix.scale)),
                );
            }
        }
        Transform {
            matrix: matrix.map(|matrix| matrix.matrix).unwrap_or_default(),
            scale,
        }
    }
}

/// The FontMatrix of a glyph from the normalized one of the Top DICT and
/// the one of its Font DICT, as FreeType's `cff_face_init` combines them.
pub(crate) fn combined_matrix(
    top: Option<ScaledFontMatrix>,
    font_dict: Option<ScaledFontMatrix>,
) -> Option<ScaledFontMatrix> {
    match (top, font_dict) {
        (Some(top), Some(sub)) => {
            let scaling = if top.scale > 1 && sub.scale > 1 {
                top.scale.min(sub.scale)
            } else {
                1
            };
            let matrix = transform::combine_scaled(&top.matrix, &sub.matrix, scaling);
            let scale = Fixed::from_bits(sub.scale)
                .mul_div(Fixed::from_bits(top.scale), Fixed::from_bits(scaling));
            Some(
                ScaledFontMatrix {
                    matrix,
                    scale: scale.to_bits(),
                }
                .normalize(),
            )
        }
        // The Top DICT's matrix was normalized when it was read.
        (Some(top), None) => Some(top),
        (None, sub) => sub.map(|matrix| matrix.normalize()),
    }
}

/// The values of a Private DICT (and Font DICT) that charstrings need.
#[derive(Clone, Copy, Debug, Default)]
pub struct Subfont {
    /// The offset of the local subroutines from the start of the CFF data;
    /// 0 for none.
    pub(super) subrs_offset: u32,
    pub(super) default_width: Option<Fixed>,
    pub(super) nominal_width: Fixed,
    pub(super) matrix: Option<ScaledFontMatrix>,
}

impl Subfont {
    fn new(
        data: &[u8],
        range: Range<usize>,
        matrix: Option<ScaledFontMatrix>,
    ) -> Result<Self, Error> {
        let mut subfont = Self {
            matrix,
            ..Self::default()
        };
        let dict_data = data.get(range.clone()).ok_or(Error::OutOfBounds)?;
        for entry in dict::entries(dict_data).filter_map(Result::ok) {
            match entry {
                Entry::SubrsOffset(offset) => {
                    subfont.subrs_offset =
                        range.start.checked_add(offset).ok_or(Error::OutOfBounds)? as u32;
                }
                // FreeType truncates the widths to integers.
                Entry::DefaultWidthX(width) => subfont.default_width = Some(width.floor()),
                Entry::NominalWidthX(width) => subfont.nominal_width = width.floor(),
                _ => {}
            }
        }
        Ok(subfont)
    }
}

/// The mapping of a CFF font from character codes to glyphs.
#[derive(Clone, Copy)]
pub struct CffEncoding<'a> {
    encoding: RawEncoding<'a>,
    charset: Charset<'a>,
}

impl CffEncoding<'_> {
    /// The glyph of the character code `code`.
    pub fn map(&self, code: u8) -> Option<GlyphId> {
        match &self.encoding {
            RawEncoding::Predefined(predefined) => {
                self.charset.glyph_id(predefined.sid(code)?).ok()
            }
            RawEncoding::Custom(custom) => custom.map(&self.charset, code),
        }
    }
}

#[derive(Clone, Copy)]
enum RawEncoding<'a> {
    Predefined(PredefinedEncoding),
    Custom(CustomEncoding<'a>),
}

impl<'a> RawEncoding<'a> {
    /// The encoding at `offset`; offsets 0 and 1 select the Standard and
    /// Expert encodings.
    fn new(data: &'a [u8], offset: usize) -> Result<Self, Error> {
        match offset {
            0 => Ok(Self::Predefined(PredefinedEncoding::Standard)),
            1 => Ok(Self::Predefined(PredefinedEncoding::Expert)),
            _ => {
                CustomEncoding::new(data.get(offset..).ok_or(Error::OutOfBounds)?).map(Self::Custom)
            }
        }
    }
}

/// A custom encoding with its supplements: (code, SID) records of 3 bytes.
#[derive(Clone, Copy)]
enum CustomEncoding<'a> {
    /// Format 0: the codes of glyphs 1 and up.
    Format0(&'a [u8], &'a [u8]),
    /// Format 1: ranges of a first code and a count, for glyphs 1 and up.
    Format1(&'a [u8], &'a [u8]),
}

impl<'a> CustomEncoding<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Error> {
        let mut cursor = super::cursor::Cursor::new(data);
        let header = cursor.read::<u8>()?;
        let has_supplement = header & 0x80 != 0;
        let format = header & 0x7F;
        let record_size = match format {
            0 => 1,
            1 => 2,
            _ => return Err(Error::InvalidFormat(format)),
        };
        let count = cursor.read::<u8>()?;
        let records = cursor.read_bytes(usize::from(count) * record_size)?;
        let supplements = if has_supplement {
            let count = cursor.read::<u8>()?;
            cursor.read_bytes(usize::from(count) * 3)?
        } else {
            &[]
        };
        Ok(if format == 0 {
            Self::Format0(records, supplements)
        } else {
            Self::Format1(records, supplements)
        })
    }

    fn map(&self, charset: &Charset<'_>, code: u8) -> Option<GlyphId> {
        // A supplement for the code takes precedence.
        let supplement = |supplements: &[u8]| {
            let (supplements, _) = supplements.as_chunks::<3>();
            supplements
                .iter()
                .find(|[supplement_code, ..]| *supplement_code == code)
                .and_then(|&[_, high, low]| {
                    let sid = u16::from_be_bytes([high, low]);
                    charset.glyph_id(Sid::new(sid)).ok()
                })
        };
        match *self {
            Self::Format0(codes, supplements) => supplement(supplements).or_else(|| {
                // .notdef is implicit, so codes map from glyph 1.
                codes
                    .iter()
                    .position(|&c| c == code)
                    .map(|index| GlyphId::new(index as u32 + 1))
            }),
            Self::Format1(ranges, supplements) => supplement(supplements).or_else(|| {
                let mut gid = 1u32;
                for &[first, n_left] in ranges.as_chunks::<2>().0 {
                    if (first..=first.saturating_add(n_left)).contains(&code) {
                        return Some(GlyphId::new(gid + u32::from(code - first)));
                    }
                    gid += u32::from(n_left) + 1;
                }
                None
            }),
        }
    }
}

/// An offset that may be absent, with `u32::MAX` for absent as in
/// read-fonts: offsets are truncated to 32 bits, so an offset of -1 is
/// absent.
#[derive(Copy, Clone)]
struct MaybeOffset(u32);

impl MaybeOffset {
    fn get(self) -> Option<usize> {
        (self.0 != u32::MAX).then_some(self.0 as usize)
    }
}

#[derive(Clone)]
enum Kind<'a> {
    /// A font whose charset maps glyphs to SIDs.
    Sid {
        strings: Index<'a>,
        /// The Private DICT, from the start of the CFF data.
        private_dict: Range<u32>,
    },
    /// A CID-keyed font.
    Cid {
        fd_select: Option<FdSelect<'a>>,
        fd_array: Index<'a>,
    },
}

#[derive(Clone)]
struct TopDict<'a> {
    charstrings: Index<'a>,
    charset_offset: MaybeOffset,
    encoding_offset: MaybeOffset,
    matrix: Option<ScaledFontMatrix>,
    kind: Kind<'a>,
}

impl<'a> TopDict<'a> {
    /// Reads a Top DICT; entries that fail to parse are skipped.
    fn new(cff_data: &'a [u8], top_dict_data: &[u8], strings: Index<'a>) -> Result<Self, Error> {
        let mut has_ros = false;
        let mut charstrings = None;
        // The defaults select the standard charset and encoding.
        let mut charset_offset = MaybeOffset(0);
        let mut encoding_offset = MaybeOffset(0);
        let mut fd_array = None;
        let mut fd_select = None;
        let mut private_dict_range = 0..0;
        let mut matrix = None;
        for entry in dict::entries(top_dict_data).filter_map(Result::ok) {
            match entry {
                Entry::Ros => has_ros = true,
                Entry::CharstringsOffset(offset) => {
                    charstrings = cff_data
                        .get(offset..)
                        .and_then(|data| Index::new(data).ok());
                }
                Entry::Charset(offset) => charset_offset = MaybeOffset(offset as u32),
                Entry::Encoding(offset) => encoding_offset = MaybeOffset(offset as u32),
                Entry::FdArrayOffset(offset) => {
                    fd_array = cff_data
                        .get(offset..)
                        .and_then(|data| Index::new(data).ok());
                }
                Entry::FdSelectOffset(offset) => {
                    fd_select = cff_data
                        .get(offset..)
                        .and_then(|data| FdSelect::read(data).ok());
                }
                Entry::PrivateDictRange(range) => {
                    // A Private DICT out of bounds fails the font.
                    cff_data.get(range.clone()).ok_or(Error::OutOfBounds)?;
                    private_dict_range = range;
                }
                // FreeType normalizes the Top DICT's matrix.
                Entry::FontMatrix(font_matrix) => matrix = Some(font_matrix.normalize()),
                _ => {}
            }
        }
        let charstrings = charstrings.ok_or(Error::MissingCharstrings)?;
        let kind = match fd_array {
            Some(fd_array) => Kind::Cid {
                fd_select,
                fd_array,
            },
            // A CID-keyed font needs its Font DICTs.
            None if has_ros => return Err(Error::MissingFdArray),
            None => Kind::Sid {
                strings,
                private_dict: private_dict_range.start as u32..private_dict_range.end as u32,
            },
        };
        Ok(Self {
            charstrings,
            charset_offset,
            encoding_offset,
            matrix,
            kind,
        })
    }
}

/// The entries of a Font DICT.
pub(crate) struct FontDict {
    pub(crate) private_dict_range: Range<usize>,
    pub(crate) matrix: Option<ScaledFontMatrix>,
}

impl FontDict {
    /// Reads a Font DICT; an entry that fails to parse fails it.
    pub(crate) fn new(dict_data: &[u8]) -> Result<Self, Error> {
        let mut range = None;
        let mut matrix = None;
        for entry in dict::entries(dict_data) {
            match entry? {
                Entry::PrivateDictRange(dict_range) => range = Some(dict_range),
                // Unnormalized: FreeType combines it with the Top DICT's.
                Entry::FontMatrix(font_matrix) => matrix = Some(font_matrix),
                _ => {}
            }
        }
        Ok(Self {
            private_dict_range: range.ok_or(Error::MissingPrivateDict)?,
            matrix,
        })
    }
}

/// The charstrings that a CFF charstring can call.
pub(crate) struct CffContext<'a> {
    /// The CFF data, for the charset of `seac`.
    pub(crate) cff1_data: Option<&'a [u8]>,
    pub(crate) charstrings: &'a Index<'a>,
    pub(crate) global_subrs: &'a Index<'a>,
    pub(crate) subrs: &'a Index<'a>,
}

impl Context for CffContext<'_> {
    fn is_type1(&self) -> bool {
        false
    }

    fn seac_components(&self, base_code: i32, accent_code: i32) -> Result<[&[u8]; 2], Error> {
        // As read-fonts does, the charset is read again, from the first
        // Top DICT; ISOAdobe if it has none.
        let data = self.cff1_data.ok_or(Error::MissingCharset)?;
        let cff = CffTable::read(data)?;
        let charset = match first_charset(&cff, data)? {
            Some(charset) => Some(charset),
            None => Charset::new(&[], 0, self.charstrings.count()).ok(),
        }
        .ok_or(Error::MissingCharset)?;
        let seac_to_gid = |code: i32| {
            let code = u8::try_from(code).ok()?;
            let sid = *STANDARD_ENCODING.get(usize::from(code))?;
            charset.glyph_id(Sid::new(sid.into())).ok()
        };
        let accent = seac_to_gid(accent_code).ok_or(Error::InvalidSeacCode(accent_code))?;
        let base = seac_to_gid(base_code).ok_or(Error::InvalidSeacCode(base_code))?;
        let accent = self.charstrings.get(accent.to_u32() as usize)?;
        let base = self.charstrings.get(base.to_u32() as usize)?;
        Ok([base, accent])
    }

    fn global_subr(&self, index: i32) -> Result<&[u8], Error> {
        let index = index.wrapping_add(self.global_subrs.subr_bias());
        self.global_subrs.get(index as usize)
    }

    fn subr(&self, index: i32) -> Result<&[u8], Error> {
        let index = index.wrapping_add(self.subrs.subr_bias());
        self.subrs.get(index as usize)
    }
}

/// The charset of the first Top DICT, as read-fonts' `Cff::charset` reads
/// it; `None` for a CID-keyed font or one without a charset or charstrings
/// entry.
fn first_charset<'a>(cff: &CffTable<'a>, data: &'a [u8]) -> Result<Option<Charset<'a>>, Error> {
    let top_dict = cff.top_dicts.get(0)?;
    let mut charset_offset = None;
    let mut num_glyphs = None;
    for entry in dict::entries(top_dict) {
        match entry {
            Ok(Entry::Charset(offset)) => charset_offset = Some(offset),
            Ok(Entry::CharstringsOffset(offset)) => {
                let index = data.get(offset..).ok_or(Error::OutOfBounds)?;
                num_glyphs = Some(super::index::IndexData::read(index, false)?.count());
            }
            Ok(Entry::Ros) => return Ok(None),
            _ => {}
        }
    }
    match (charset_offset, num_glyphs) {
        (Some(offset), Some(num_glyphs)) => Ok(Some(Charset::new(data, offset, num_glyphs)?)),
        _ => Ok(None),
    }
}
