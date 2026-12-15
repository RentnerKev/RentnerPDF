//! CID-keyed fonts: the glyphs of a font as one Type 0 font with a TrueType or CFF
//! descendant, in the `Identity-H` encoding.
//!
//! The glyphs that a document uses are renumbered consecutively (`GlyphRemapper`), and the
//! number is the CID: `CIDToGIDMap` of TrueType fonts is the identity, and the CID-keyed CFF
//! program that the subsetter writes is ordered by CID.

use std::hash::Hash;
use std::sync::Arc;

use super::font::{Font, FontSubset};
use super::outline::{GlyphOutlines, OutlineBuilder};
use super::subset::{GlyphRemapper, SubsetFont, subset};
use super::{CidIdentifier, FontIdentifier, GlyphId, PDF_UNITS_PER_EM};
use crate::deflate::encode_zlib;
use crate::fonts::ps;
use crate::fonts::sfnt::Tag;
use crate::geometry::matrix::Bounds;
use crate::hash::stable_hash128;
use crate::pdf::configure::ValidationError;
use crate::pdf::error::Error;
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::surface::Location;
use crate::pdf::writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap, WMode};
use crate::pdf::writer::{Finish, Name, Ref, Str};

const SUBSET_TAG_LEN: usize = 6;
pub(crate) const IDENTITY_H: &str = "Identity-H";
pub(crate) const CMAP_NAME: Name = Name(b"Custom");
pub(crate) const SYSTEM_INFO: SystemInfo = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

pub(crate) type Cid = u16;

/// Direct-indexed single-byte ASCII cache length on [`CidFont`].
const FAST_ASCII_LEN: usize = 512;

/// What a glyph of a font stands for: the text it was drawn for and where it was drawn.
pub(crate) type CmapEntry = (String, Option<Location>);

/// Writes the ToUnicode entry of a glyph and registers the validation errors about it. It is
/// shared by CID fonts and Type 3 fonts.
pub(crate) fn write_cmap_entry<G>(
    font: &Font,
    entry: Option<&CmapEntry>,
    ser: &mut Serializer,
    cmap: &mut UnicodeCmap<G>,
    glyph: G,
) where
    G: crate::pdf::writer::types::GlyphId + Into<u32> + Copy,
{
    let glyph_id = GlyphId::new(glyph.into());
    let Some((text, location)) = entry else {
        ser.register_validation_error(ValidationError::NoCodepointMapping(
            font.clone(),
            glyph_id,
            None,
        ));
        return;
    };

    let mut invalid_codepoint = text.is_empty();
    let mut invalid_code = None;
    let mut private_unicode = None;

    for c in text.chars() {
        if matches!(c as u32, 0x0 | 0xFEFF | 0xFFFE) {
            invalid_code = Some(c);
            invalid_codepoint = true;
        }
        if matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD) {
            private_unicode = Some(c);
        }
    }

    match invalid_code {
        Some(c) => ser.register_validation_error(ValidationError::InvalidCodepointMapping(
            font.clone(),
            glyph_id,
            c,
            *location,
        )),
        None if invalid_codepoint => ser.register_validation_error(
            ValidationError::NoCodepointMapping(font.clone(), glyph_id, *location),
        ),
        None => {}
    }

    if let Some(code) = private_unicode {
        ser.register_validation_error(ValidationError::UnicodePrivateArea(
            font.clone(),
            glyph_id,
            code,
            *location,
        ));
    }

    if !text.is_empty() {
        cmap.pair_with_multiple(glyph, text.chars());
    }
}

/// A CID-keyed font.
#[derive(Debug)]
pub(crate) struct CidFont {
    /// The font that the glyphs come from.
    font: Font,
    /// Maps the glyph ids of the font to CIDs, the ids of the glyphs in the subset.
    glyph_remapper: GlyphRemapper,
    /// The text of the glyphs, indexed by CID.
    cmap_entries: Vec<Option<CmapEntry>>,
    /// Single non-NUL ASCII byte mapped to each CID (`0` = unset or non-ASCII /
    /// multi-byte), avoiding heap `String` dereferences in `map_cid_run`.
    fast_ascii: Box<[u8; FAST_ASCII_LEN]>,
    /// The advance widths in font units, indexed by CID.
    widths: Vec<f32>,
    /// The advance widths in PDF units (a thousandth of an em), or `NaN` where the font has
    /// no advance for the glyph.
    pdf_advances: Vec<f32>,
    /// The reference of the font object, once it is used in a resource dictionary.
    font_ref: Option<Ref>,
    is_last_resort: bool,
    is_empty: bool,
}

impl CidFont {
    pub(crate) fn new(font: Font) -> Self {
        // `.notdef` is always part of the subset.
        let notdef_advance = font.advance_width(GlyphId::new(0));
        let font_upem = font.units_per_em();
        let widths = vec![notdef_advance.unwrap_or(0.0)];
        let pdf_advances =
            vec![notdef_advance.map_or(f32::NAN, |advance| advance / font_upem * PDF_UNITS_PER_EM)];
        let is_last_resort = font.is_last_resort();
        Self {
            glyph_remapper: GlyphRemapper::new(),
            cmap_entries: vec![None],
            fast_ascii: Box::new([0; FAST_ASCII_LEN]),
            widths,
            pdf_advances,
            font_ref: None,
            is_last_resort,
            font,
            is_empty: true,
        }
    }

    /// Whether no glyph was added.
    pub(crate) fn is_empty(&self) -> bool {
        self.is_empty
    }

    pub(crate) fn font(&self) -> Font {
        self.font.clone()
    }

    pub(crate) fn is_last_resort(&self) -> bool {
        self.is_last_resort
    }

    /// The advance in PDF text units (1000 per em), if the font has one.
    #[cfg(feature = "viewer")]
    #[inline]
    pub(crate) fn pdf_advance(&self, cid: Cid) -> Option<f32> {
        let value = self.pdf_advances.get(usize::from(cid)).copied()?;
        (!value.is_nan()).then_some(value)
    }

    /// The advances in PDF text units (1000 per em), indexed by CID (`NaN` if absent).
    #[inline(always)]
    pub(crate) fn pdf_advances(&self) -> &[f32] {
        &self.pdf_advances
    }

    /// Cached single non-NUL ASCII byte for `cid`, or `0` if unset or non-ASCII.
    #[inline(always)]
    pub(crate) fn fast_ascii_byte(&self, cid: Cid) -> u8 {
        let index = usize::from(cid);
        if index < FAST_ASCII_LEN {
            self.fast_ascii[index]
        } else {
            0
        }
    }

    /// The reference of the font object, which is the same for the whole document.
    pub(crate) fn font_object(&mut self, ser: &mut Serializer) -> Ref {
        if let Some(reference) = self.font_ref {
            return reference;
        }
        let reference = ser.register_font_identifier(self.identifier());
        self.font_ref = Some(reference);
        reference
    }

    /// The units per em of the PDF font, which is always 1000 for CID fonts.
    pub(crate) fn units_per_em(&self) -> f32 {
        PDF_UNITS_PER_EM
    }

    #[inline]
    pub(crate) fn get_cid(&self, glyph: GlyphId) -> Option<Cid> {
        self.glyph_remapper.get(u16::try_from(glyph.to_u32()).ok()?)
    }

    /// Adds a glyph if it is new and returns its CID. A glyph id beyond 65535 is `.notdef`.
    #[inline]
    pub(crate) fn add_glyph(&mut self, glyph: GlyphId) -> Cid {
        self.is_empty = false;
        let new_id = self
            .glyph_remapper
            .remap(u16::try_from(glyph.to_u32()).unwrap_or(0));

        // A new CID needs its width.
        if usize::from(new_id) >= self.widths.len() {
            let advance = self.font.advance_width(glyph);
            let font_upem = self.font.units_per_em();
            self.widths.push(advance.unwrap_or(0.0));
            self.pdf_advances
                .push(advance.map_or(f32::NAN, |n| n / font_upem * PDF_UNITS_PER_EM));
            self.cmap_entries.push(None);
        }
        new_id
    }

    #[inline]
    pub(crate) fn get_codepoints(&self, cid: Cid) -> Option<&str> {
        self.cmap_entries
            .get(usize::from(cid))
            .and_then(Option::as_ref)
            .map(|entry| entry.0.as_str())
    }

    #[inline]
    pub(crate) fn set_codepoints(&mut self, cid: Cid, text: String, location: Option<Location>) {
        let index = usize::from(cid);
        if index < FAST_ASCII_LEN {
            let bytes = text.as_bytes();
            self.fast_ascii[index] = if bytes.len() == 1 && bytes[0] != 0 && bytes[0] < 128 {
                bytes[0]
            } else {
                0
            };
        }
        if index >= self.cmap_entries.len() {
            self.cmap_entries.resize(index + 1, None);
        }
        self.cmap_entries[index] = Some((text, location));
    }

    pub(crate) fn identifier(&self) -> FontIdentifier {
        FontIdentifier::Cid(CidIdentifier(self.font.clone()))
    }

    /// Serializes an embedded font independently of the rest of the output document.
    #[cfg(feature = "viewer")]
    pub(crate) fn form_objects(&self) -> Result<(Ref, crate::pdf::writer::Chunk), Error> {
        let mut serializer = Serializer::new(crate::pdf::SerializeSettings::default());
        let root = serializer.new_ref();
        self.serialize(&mut serializer, root)?;
        let mut objects = serializer.new_chunk();
        objects.extend(serializer.chunk(Section::Fonts));
        objects.extend(serializer.chunk(Section::FontStreams));
        Ok((root, objects))
    }

    /// Writes the Type 0 font, its descendant, the descriptor, the ToUnicode CMap, the
    /// `CIDSet` and the font program.
    pub(crate) fn serialize(&self, ser: &mut Serializer, root: Ref) -> Result<(), Error> {
        let mut chunk = ser.new_chunk();
        let mut stream_chunk = ser.new_chunk();

        let cid_ref = ser.new_ref();
        let descriptor_ref = ser.new_ref();
        let cmap_ref = ser.new_ref();
        let cid_set_ref = ser.new_ref();
        let data_ref = ser.new_ref();

        let tables = self
            .font
            .tables()
            .ok_or_else(|| Error::Font(self.font.clone(), "font cannot be read".to_string()))?;
        let is_glyf = tables.table_data(Tag::new(b"glyf")).is_some();
        let is_cff = ps::has_cff(&tables);
        let is_cff2 = ps::has_cff2(&tables);
        if !is_glyf && !is_cff && !is_cff2 {
            return Err(Error::Font(
                self.font.clone(),
                "font is missing an outline table".to_string(),
            ));
        }

        // OS/2 fsType has a few bits that describe which kind of license the font has. Bit 2,
        // "Restricted License embedding", places restrictions on font embedding that some PDF
        // standards cannot accept. The OpenType specification intends the bits to be mutually
        // exclusive, but some fonts set several. The specification therefore requires that
        // "for Restricted License embedding to take effect, the Embedding permissions
        // sub-field must have the value 2 (that is, only bit 1 is set)". Hence the check is
        // `fsType & 0xF == 2` and not `fsType & 2 != 0`.
        let os2 = tables.os2().ok();
        if os2.is_some_and(|os2| os2.fs_type() & 0xF == 2) {
            ser.register_validation_error(ValidationError::RestrictedLicense(self.font.clone()));
        }

        let subset = self
            .font
            .subset(&self.glyph_remapper, subset_font)
            .map_err(|message| Error::Font(self.font.clone(), message))?;
        let global_bbox = subset.bbox;
        let num_glyphs = subset.glyph_count;
        let font_stream = ser.filter_stream_deflated(&subset.deflated);

        let base_font = base_font_name(&self.font, &self.glyph_remapper);
        let base_font_type0 = if is_cff {
            format!("{base_font}-{IDENTITY_H}")
        } else {
            base_font.clone()
        };

        chunk
            .type0_font(root)
            .base_font(Name(base_font_type0.as_bytes()))
            .encoding_predefined(Name(IDENTITY_H.as_bytes()))
            .descendant_font(cid_ref)
            .to_unicode(cmap_ref);

        let mut cid = chunk.cid_font(cid_ref);
        cid.subtype(if is_cff {
            CidFontType::Type0
        } else {
            CidFontType::Type2
        });
        cid.base_font(Name(base_font.as_bytes()));
        cid.system_info(SYSTEM_INFO);
        cid.font_descriptor(descriptor_ref);
        cid.default_width(0.0);
        if !is_cff {
            cid.cid_to_gid_map_predefined(Name(b"Identity"));
        }

        // The widths of CID fonts are in units of a thousandth of an em.
        let to_pdf_units = |v: f32| v / self.font.units_per_em() * self.units_per_em();

        let mut width_writer = cid.widths();
        let mut first = 0;
        while first < self.widths.len() {
            let width = self.widths[first];
            let mut end = first + 1;
            while end < self.widths.len() && self.widths[end] == width {
                end += 1;
            }
            if width != 0.0 {
                width_writer.same(first as u16, (end - 1) as u16, to_pdf_units(width));
            }
            first = end;
        }
        width_writer.finish();
        cid.finish();

        // PDF/A-1 requires a CIDSet, which newer versions deprecate.
        let write_cid_set = !ser.settings.pdf_version().deprecates_cid_set();
        if write_cid_set {
            // The subsetter numbers the glyphs consecutively from 0, so every bit up to the
            // number of glyphs is set.
            let mut bytes = vec![0xFFu8; (num_glyphs / 8) as usize];
            let padding = num_glyphs % 8;
            if padding != 0 {
                bytes.push(!(0xFF_u8 >> padding));
            }
            let cid_stream = ser.filter_stream_binary(&bytes);
            let mut cid_set = stream_chunk.stream(cid_set_ref, cid_stream.data());
            cid_stream.write_filters(&mut cid_set);
            cid_set.finish();
        }

        let mut flags = FontFlags::empty();
        flags.set(
            FontFlags::SERIF,
            self.font
                .postscript_name()
                .is_some_and(|name| name.contains("Serif")),
        );
        flags.set(FontFlags::FIXED_PITCH, self.font.is_monospaced());
        flags.set(FontFlags::ITALIC, self.font.italic_angle() != 0.0);
        flags.insert(FontFlags::SYMBOLIC);
        flags.insert(FontFlags::SMALL_CAP);

        let bbox = Bounds::from_ltrb(
            to_pdf_units(global_bbox.left),
            to_pdf_units(global_bbox.top),
            to_pdf_units(global_bbox.right),
            to_pdf_units(global_bbox.bottom),
        )
        .pdf_rect();

        let italic_angle = self.font.italic_angle();
        let ascender = to_pdf_units(self.font.ascent());
        let descender = to_pdf_units(self.font.descent());
        let cap_height = self.font.cap_height().map_or(ascender, to_pdf_units);
        let stem_v = 10.0 + 0.244 * (self.font.weight() - 50.0);

        let mut font_descriptor = chunk.font_descriptor(descriptor_ref);
        font_descriptor
            .name(Name(base_font.as_bytes()))
            .flags(flags)
            .bbox(bbox)
            .italic_angle(italic_angle)
            .ascent(ascender)
            .descent(descender)
            .cap_height(cap_height)
            .stem_v(stem_v);
        if write_cid_set {
            font_descriptor.cid_set(cid_set_ref);
        }
        if is_cff {
            font_descriptor.font_file3(data_ref);
        } else {
            font_descriptor.font_file2(data_ref);
        }
        font_descriptor.finish();

        let mut cmap = UnicodeCmap::new(CMAP_NAME, SYSTEM_INFO);
        // `.notdef` needs no mapping: it is part of the subset whether the text used it or not.
        for glyph in 1..self.glyph_remapper.num_gids() {
            let entry = self
                .cmap_entries
                .get(usize::from(glyph))
                .and_then(Option::as_ref);
            write_cmap_entry(&self.font, entry, ser, &mut cmap, glyph);
        }
        let cmap_bytes = cmap.finish().into_vec();
        let cmap_stream = ser.filter_stream_content(&cmap_bytes);
        let mut cmap = stream_chunk.cmap(cmap_ref, cmap_stream.data());
        cmap_stream.write_filters(&mut cmap);
        cmap.writing_mode(WMode::Horizontal);
        cmap.finish();

        let mut stream = stream_chunk.stream(data_ref, font_stream.data());
        font_stream.write_filters(&mut stream);
        if is_cff {
            stream.pair(Name(b"Subtype"), Name(b"CIDFontType0C"));
        }
        stream.finish();

        ser.chunk(Section::Fonts).extend(&chunk);
        ser.chunk(Section::FontStreams).extend(&stream_chunk);
        Ok(())
    }
}

/// The tag of a font subset: six capital letters derived from the hash of `data`.
pub(crate) fn subset_tag<T: Hash>(data: &T) -> String {
    const BASE: u128 = 26;
    let mut hash = stable_hash128(data);
    let mut letters = [b'A'; SUBSET_TAG_LEN];
    for letter in &mut letters {
        *letter = b'A' + (hash % BASE) as u8;
        hash /= BASE;
    }
    letters.iter().map(|&letter| char::from(letter)).collect()
}

/// The tag, a plus sign and the PostScript name, cut so that the longest name derived from
/// it (with the encoding) stays within the 127 bytes of a PDF name.
pub(crate) fn base_font_name<T: Hash>(font: &Font, data: &T) -> String {
    const REST_LEN: usize = SUBSET_TAG_LEN + 1 + 1 + IDENTITY_H.len();

    let postscript_name = font.postscript_name().unwrap_or("unknown");
    let trimmed = truncate(postscript_name, 127 - REST_LEN);
    format!("{}+{trimmed}", subset_tag(data))
}

/// The longest prefix of at most `max` bytes that ends on a character boundary.
pub(crate) fn truncate(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Subsets a font: the font program, the box around all glyph outlines and the glyph count.
fn subset_font(font: &Font, glyph_remapper: &GlyphRemapper) -> Result<FontSubset, String> {
    let cannot_read = || "font cannot be read".to_string();
    let tables = font.tables().ok_or_else(cannot_read)?;
    let outline_glyphs = GlyphOutlines::new(font).ok_or_else(cannot_read)?;
    let glyph_metrics = tables.glyph_metrics(font.location());
    let source = SubsetFont::new(
        &tables,
        font.location(),
        &outline_glyphs,
        &glyph_metrics,
        font.num_glyphs(),
    );
    let data = subset(&source, glyph_remapper)
        .map_err(|error| format!("failed to subset font: {error}"))?;
    let subset_font =
        Font::new(Arc::new(data).into(), 0).ok_or_else(|| "failed to subset font".to_string())?;
    let global_bbox = subset_font.bbox();

    let subset_tables = subset_font
        .tables()
        .ok_or_else(|| "failed to subset font".to_string())?;
    // The subset is at its default location, where it is drawn.
    let subset_outlines =
        GlyphOutlines::new(&subset_font).ok_or_else(|| "failed to subset font".to_string())?;
    let is_cff = ps::has_cff(&subset_tables);
    let mut bbox: Option<Bounds> = None;
    for glyph in 0..subset_font.num_glyphs() {
        if let Some(glyph_bbox) = glyph_bbox(&subset_outlines, is_cff, glyph)? {
            match &mut bbox {
                Some(bbox) => bbox.expand(&glyph_bbox),
                None => bbox = Some(glyph_bbox),
            }
        }
    }

    // The standalone CFF program is embedded when the subset has one.
    let sfnt = subset_font.font_data();
    let program = subset_tables
        .table_data(Tag::new(b"CFF "))
        .unwrap_or(sfnt.as_ref());
    Ok(FontSubset {
        deflated: encode_zlib(program),
        bbox: bbox.unwrap_or(global_bbox),
        glyph_count: subset_font.num_glyphs(),
    })
}

/// The box around the outline of a glyph of a subset.
fn glyph_bbox(
    outline_glyphs: &GlyphOutlines<'_>,
    is_cff: bool,
    glyph: u32,
) -> Result<Option<Bounds>, String> {
    let Some(outline) = outline_glyphs.get(GlyphId::new(glyph)) else {
        return Ok(None);
    };
    let mut builder = OutlineBuilder::new();
    let drawn = outline.draw(&mut builder);
    if let Err(error) = drawn {
        // The subset of a CFF font keeps the original subroutines, so the charstrings must
        // still resolve with the font dictionary that is written.
        if is_cff {
            return Err(format!("failed to draw a subset CFF glyph: {error}"));
        }
    }
    Ok(builder.finish().and_then(|path| path.bounds()))
}
