//! The CFF and CFF2 outlines of an OpenType font, drawn as skrifa
//! draws them unhinted.
//!
//! skrifa reads the table more strictly than read-fonts' `CffFontRef`: a
//! DICT entry that fails to parse fails the font or the subfont, the units
//! per em come from `head`, and advance widths fall back to `hmtx` and `HVAR`.

use std::ops::Range;

use super::blend::BlendState;
use super::cff::{CffContext, FontDict, combined_matrix};
use super::charstring;
use super::dict::{self, Entry};
use super::fd_select::FdSelect;
use super::fixed::{Fixed, Matrix};
use super::index::{CffTable, Index, cff2_header};
use super::transform::{ScaledFontMatrix, Transform};
use super::{Error, GlyphId};
use crate::fonts::pen::OutlinePen;
use crate::fonts::sfnt::hvar::Hvar;
use crate::fonts::sfnt::variations::ItemVariationStore;
use crate::fonts::sfnt::{F2Dot14, FontRef, Hmtx, Tag};

/// The CFF or CFF2 outlines of an OpenType font.
#[derive(Clone)]
pub struct CffOutlines<'a> {
    data: &'a [u8],
    cff2: bool,
    units_per_em: u16,
    hmtx: Hmtx<'a>,
    hvar: Option<Hvar<'a>>,
    global_subrs: Index<'a>,
    top_dict: TopDict<'a>,
}

impl<'a> CffOutlines<'a> {
    /// Reads the outlines from `CFF2` or `CFF `, in that order. Requires
    /// readable `head`, `hhea` and `hmtx` tables.
    pub fn new(font: &FontRef<'a>) -> Option<Self> {
        let units_per_em = font.head().ok()?.units_per_em();
        let hmtx = font.hmtx().ok()?;
        let hvar = font
            .table_data(Tag::new(b"HVAR"))
            .and_then(|data| Hvar::read(data).ok());
        let cff2 = font.table_data(Tag::new(b"CFF2")).and_then(|data| {
            let (top, global) = cff2_header(data).ok()?;
            Some((data, global, TopDict::new(data, top, true).ok()?))
        });
        let (data, global_subrs, top_dict, cff2) = match cff2 {
            Some((data, global, top)) => (data, global, top, true),
            None => {
                let data = font.table_data(Tag::new(b"CFF "))?;
                let cff = CffTable::read(data).ok()?;
                // An OpenType CFF table holds one font.
                let top = TopDict::new(data, cff.top_dicts.get(0).ok()?, false).ok()?;
                (data, Index::Objects(cff.global_subrs), top, false)
            }
        };
        Some(Self {
            data,
            cff2,
            units_per_em,
            hmtx,
            hvar,
            global_subrs,
            top_dict,
        })
    }

    /// The number of glyphs (charstrings).
    pub fn glyph_count(&self) -> u32 {
        self.top_dict.charstrings.count()
    }

    /// Draws `glyph` to `pen`: unscaled in font units, or at `ppem` pixels
    /// per em. Returns the advance width, from the charstring, the Private
    /// DICT or `hmtx`, unless it is negative.
    pub fn draw(
        &self,
        glyph: GlyphId,
        ppem: Option<f32>,
        pen: &mut impl OutlinePen,
    ) -> Result<Option<f32>, Error> {
        self.draw_at(glyph, ppem, &[], pen)
    }

    /// Draws at normalized variation coordinates. An empty slice selects
    /// the default instance. The result gives the optional advance width.
    pub fn draw_at(
        &self,
        glyph: GlyphId,
        ppem: Option<f32>,
        coords: &[F2Dot14],
        pen: &mut impl OutlinePen,
    ) -> Result<Option<f32>, Error> {
        let subfont = self.subfont(self.subfont_index(glyph), ppem, coords)?;
        let charstrings = &self.top_dict.charstrings;
        let charstring = charstrings.get(glyph.to_u32() as usize)?;
        let subrs = match subfont.subrs_offset {
            Some(offset) => read_index(self.data.get(offset..).unwrap_or_default(), self.cff2)?,
            None => Index::Empty,
        };
        let context = CffContext {
            cff1_data: (!self.cff2).then_some(self.data),
            charstrings,
            global_subrs: &self.global_subrs,
            subrs: &subrs,
        };
        let transform = Transform {
            matrix: subfont.matrix.unwrap_or_default(),
            scale: subfont.scale,
        };
        let blend = self.blend_state(coords, subfont.store_index)?;
        let width = charstring::draw(&context, charstring, transform, blend, pen)?;
        Ok(width
            .map(|width| width + subfont.nominal_width)
            .or(subfont.default_width)
            .or_else(|| Some(Fixed::from_i32(self.advance_width(glyph, coords))))
            .map(|width| transform.transform_h_metric(width).to_f32())
            // FreeType would wrap a negative advance to a huge one.
            .filter(|width| *width >= 0.0))
    }

    /// The index of the Font DICT of `glyph`; 0 without an FDSelect.
    fn subfont_index(&self, glyph: GlyphId) -> u32 {
        self.top_dict
            .fd_select
            .as_ref()
            .and_then(|fd_select| fd_select.font_index(glyph))
            .map_or(0, u32::from)
    }

    fn subfont(&self, index: u32, ppem: Option<f32>, coords: &[F2Dot14]) -> Result<Subfont, Error> {
        let font_dict = if self.top_dict.font_dicts.count() != 0 {
            FontDict::new(self.top_dict.font_dicts.get(index as usize)?)?
        } else {
            // A font without Font DICTs has its Private DICT in the Top DICT.
            let range = &self.top_dict.private_dict_range;
            FontDict {
                private_dict_range: range.start as usize..range.end as usize,
                matrix: None,
            }
        };
        let private_dict = PrivateDict::new(
            self.data,
            font_dict.private_dict_range,
            self.blend_state(coords, 0)?,
        )?;
        let upem = i32::from(self.units_per_em);
        let mut scale = match ppem {
            // An intermediate 26.6 value, as in FreeType.
            Some(ppem) if upem > 0 => {
                Some(Fixed::from_bits((ppem * 64.0) as i32) / Fixed::from_bits(upem))
            }
            _ => None,
        };
        let matrix = combined_matrix(self.top_dict.font_matrix, font_dict.matrix).map(|matrix| {
            // A matrix whose units per em differ from `head`'s forces a
            // scale, also for unscaled outlines.
            if matrix.scale != upem {
                let original = scale.unwrap_or(Fixed::from_i32(64));
                scale =
                    Some(original.mul_div(Fixed::from_bits(upem), Fixed::from_bits(matrix.scale)));
            }
            matrix.matrix
        });
        Ok(Subfont {
            scale,
            subrs_offset: private_dict.subrs_offset,
            matrix: matrix.filter(|matrix| *matrix != Matrix::IDENTITY),
            default_width: private_dict.default_width,
            nominal_width: private_dict.nominal_width,
            store_index: private_dict.store_index,
        })
    }

    fn blend_state<'s>(
        &'s self,
        coords: &'s [F2Dot14],
        index: u16,
    ) -> Result<Option<BlendState<'s>>, Error> {
        self.top_dict
            .var_store
            .map(|store| BlendState::new(store, coords, index))
            .transpose()
    }

    /// The advance from `hmtx`, using the last long metric for later glyphs,
    /// and adjusted by the `HVAR` delta if present.
    fn advance_width(&self, glyph: GlyphId, coords: &[F2Dot14]) -> i32 {
        let index = glyph.to_u32() as usize;
        let advance = self.hmtx.advance(index).or_else(|| {
            let last = self.hmtx.long_metric_count().checked_sub(1)?;
            self.hmtx.advance(last)
        });
        let delta = self
            .hvar
            .and_then(|hvar| hvar.advance_width_delta(glyph.to_u32(), coords).ok())
            .map_or(0, |delta| delta.to_i32());
        i32::from(advance.unwrap_or_default()) + delta
    }
}

/// The values that drawing a glyph needs from its Font and Private DICT.
struct Subfont {
    scale: Option<Fixed>,
    subrs_offset: Option<usize>,
    matrix: Option<Matrix>,
    default_width: Option<Fixed>,
    nominal_width: Fixed,
    store_index: u16,
}

#[derive(Default)]
struct PrivateDict {
    subrs_offset: Option<usize>,
    default_width: Option<Fixed>,
    nominal_width: Fixed,
    store_index: u16,
}

impl PrivateDict {
    /// Reads a Private DICT; an entry that fails to parse fails it.
    fn new(data: &[u8], range: Range<usize>, blend: Option<BlendState<'_>>) -> Result<Self, Error> {
        let dict_data = data.get(range.clone()).ok_or(Error::OutOfBounds)?;
        let mut dict = Self::default();
        for entry in dict::entries_with_blend(dict_data, blend) {
            match entry? {
                // FreeType truncates the widths to integers.
                Entry::DefaultWidthX(width) => dict.default_width = Some(width.floor()),
                Entry::NominalWidthX(width) => dict.nominal_width = width.floor(),
                Entry::VariationStoreIndex(index) => dict.store_index = index,
                // Relative to the Private DICT.
                Entry::SubrsOffset(offset) => {
                    dict.subrs_offset =
                        Some(range.start.checked_add(offset).ok_or(Error::OutOfBounds)?);
                }
                _ => {}
            }
        }
        Ok(dict)
    }
}

#[derive(Clone, Default)]
struct TopDict<'a> {
    charstrings: Index<'a>,
    font_dicts: Index<'a>,
    fd_select: Option<FdSelect<'a>>,
    private_dict_range: Range<u32>,
    font_matrix: Option<ScaledFontMatrix>,
    var_store: Option<ItemVariationStore<'a>>,
}

impl<'a> TopDict<'a> {
    /// Reads a Top DICT; an entry that fails to parse fails it.
    fn new(table_data: &'a [u8], top_dict_data: &[u8], cff2: bool) -> Result<Self, Error> {
        let mut top_dict = Self::default();
        let at = |offset: usize| table_data.get(offset..).unwrap_or_default();
        for entry in dict::entries(top_dict_data) {
            match entry? {
                Entry::CharstringsOffset(offset) => {
                    top_dict.charstrings = read_index(at(offset), cff2)?
                }
                Entry::FdArrayOffset(offset) => top_dict.font_dicts = read_index(at(offset), cff2)?,
                Entry::FdSelectOffset(offset) => {
                    top_dict.fd_select = Some(FdSelect::read(at(offset))?);
                }
                Entry::PrivateDictRange(range) => {
                    top_dict.private_dict_range = range.start as u32..range.end as u32;
                }
                // FreeType normalizes the Top DICT's matrix.
                Entry::FontMatrix(matrix) => top_dict.font_matrix = Some(matrix.normalize()),
                Entry::VariationStoreOffset(offset) if cff2 => {
                    // The item variation store follows a two-byte length.
                    let offset = offset.checked_add(2).ok_or(Error::OutOfBounds)?;
                    top_dict.var_store =
                        Some(ItemVariationStore::read(at(offset)).map_err(|_| Error::OutOfBounds)?);
                }
                _ => {}
            }
        }
        Ok(top_dict)
    }
}

fn read_index(data: &[u8], cff2: bool) -> Result<Index<'_>, Error> {
    if cff2 {
        Index::new_cff2(data)
    } else {
        Index::new(data)
    }
}
