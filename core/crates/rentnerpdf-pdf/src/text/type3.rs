//! Type 3 fonts: glyphs that are drawn with content streams. Colour glyphs, bitmap glyphs and
//! SVG glyphs are embedded this way.
//!
//! A Type 3 font has at most 256 glyphs, so a font that needs more is split into several
//! Type 3 fonts, which `Type3FontMapper` keeps together.

use rustc_hash::FxHashMap;

use super::cid::{CMAP_NAME, CmapEntry, IDENTITY_H, SYSTEM_INFO, truncate, write_cmap_entry};
use super::font::Font;
use super::{FontIdentifier, GlyphId, Type3Identifier, drawing, outline};
use crate::color::rgb;
use crate::configure::PdfVersion;
use crate::matrix::{Bounds, Matrix};
use crate::paint::Fill;
use crate::resource::{ResourceDictionaryBuilder, ResourceKind};
use crate::serialize::{Section, Serializer};
use crate::stream::StreamBuilder;
use crate::surface::Location;
use crate::writer::types::{FontFlags, FontStretch, UnicodeCmap, WMode};
use crate::writer::{Content, Finish, Name, Ref, Str};
use crate::xobject::XObject;

/// The code of a glyph in a Type 3 font.
pub(crate) type Gid = u8;

/// A glyph with the colour it is drawn in.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub(crate) struct ColoredGlyph {
    pub(crate) glyph_id: GlyphId,
    // `COLR` and SVG glyphs can use the colour of the text, so the same glyph in a different
    // colour is a different Type 3 glyph.
    pub(crate) context_color: rgb::Color,
}

impl ColoredGlyph {
    pub(crate) fn new(glyph_id: GlyphId, context_color: rgb::Color) -> Self {
        Self {
            glyph_id,
            context_color,
        }
    }
}

const MAX_GLYPHS: usize = 256;

#[derive(Debug)]
pub(crate) struct Type3Font {
    font: Font,
    glyphs: Vec<ColoredGlyph>,
    widths: Vec<f32>,
    cmap_entries: FxHashMap<Gid, CmapEntry>,
    codes: FxHashMap<ColoredGlyph, Gid>,
    index: usize,
}

impl Type3Font {
    pub(crate) fn new(font: Font, index: usize) -> Self {
        Self {
            font,
            glyphs: Vec::new(),
            widths: Vec::new(),
            cmap_entries: FxHashMap::default(),
            codes: FxHashMap::default(),
            index,
        }
    }

    /// Unlike CID fonts, Type 3 fonts keep the units per em of their font.
    pub(crate) fn units_per_em(&self) -> f32 {
        self.font.units_per_em()
    }

    pub(crate) fn is_full(&self) -> bool {
        self.glyphs.len() >= MAX_GLYPHS
    }

    pub(crate) fn covers(&self, glyph: &ColoredGlyph) -> bool {
        self.codes.contains_key(glyph)
    }

    pub(crate) fn get_gid(&self, glyph: &ColoredGlyph) -> Option<Gid> {
        self.codes.get(glyph).copied()
    }

    /// Adds a glyph if it is new and returns its code. The font must not be full.
    pub(crate) fn add_glyph(&mut self, glyph: ColoredGlyph) -> Gid {
        if let Some(code) = self.get_gid(&glyph) {
            return code;
        }
        let code = u8::try_from(self.glyphs.len()).unwrap_or(u8::MAX);
        self.codes.insert(glyph, code);
        self.glyphs.push(glyph);
        self.widths
            .push(self.font.advance_width(glyph.glyph_id).unwrap_or(0.0));
        code
    }

    pub(crate) fn get_codepoints(&self, gid: Gid) -> Option<&str> {
        self.cmap_entries.get(&gid).map(|entry| entry.0.as_str())
    }

    pub(crate) fn set_codepoints(&mut self, gid: Gid, text: String, location: Option<Location>) {
        self.cmap_entries.insert(gid, (text, location));
    }

    pub(crate) fn font(&self) -> Font {
        self.font.clone()
    }

    pub(crate) fn identifier(&self) -> FontIdentifier {
        FontIdentifier::Type3(Type3Identifier(self.font.clone(), self.index))
    }

    /// Writes the font, its descriptor (PDF 1.5 and newer), the glyph procedures and the
    /// ToUnicode CMap.
    pub(crate) fn serialize(&self, ser: &mut Serializer, root: Ref) {
        let mut chunk = ser.new_chunk();
        let mut stream_chunk = ser.new_chunk();

        let mut resources = ResourceDictionaryBuilder::new();
        let mut font_bbox = Bounds::UNIT;

        let mut glyph_streams = Vec::with_capacity(self.glyphs.len());
        for (index, glyph) in self.glyphs.iter().enumerate() {
            let mut stream_builder = StreamBuilder::new(ser, Matrix::IDENTITY);
            let mut surface = stream_builder.surface();

            // If no colour glyph was drawn, the surface is still empty: the glyph is either
            // one without an outline (`.notdef`), or the font has no usable colour table.
            let drawn = drawing::draw_color_glyph(
                &self.font,
                glyph.context_color,
                glyph.glyph_id,
                Matrix::IDENTITY,
                &mut surface,
            );
            if drawn.is_none() {
                // Then the outline is drawn in black. Type 3 can paint with the colour of the
                // text (`d1`), but viewers support that badly: gradients break and strokes
                // do not work consistently.
                if let Some(path) = outline::glyph_path(&self.font, glyph.glyph_id) {
                    surface.set_fill(Some(Fill::default()));
                    surface.set_stroke(None);
                    surface.draw_path(&path.to_bez_path());
                }
            }
            surface.finish();
            let stream = stream_builder.finish();
            let empty = stream.content.is_empty();

            let mut content = Content::with_settings(ser.chunk_settings);
            // The glyph is drawn through a form XObject and not directly into the procedure,
            // because many viewers draw emoji wrongly otherwise.
            content.start_color_glyph(self.widths.get(index).copied().unwrap_or(0.0));
            if !empty {
                let x_object = XObject::new(stream, false, None, None);
                font_bbox.expand(&x_object.bbox());
                let object = ser.register(x_object);
                let name = resources.register(ResourceKind::XObject, object);
                content.x_object(Name(name.as_bytes()));
            }
            let procedure = content.finish();

            let filtered = ser.filter_stream_content(procedure.as_slice());
            let stream_ref = ser.new_ref();
            let mut procedure_stream = stream_chunk.stream(stream_ref, filtered.data());
            filtered.write_filters(&mut procedure_stream);
            procedure_stream.finish();
            glyph_streams.push(stream_ref);
        }

        let resources = resources.finish();
        let descriptor_ref =
            (ser.settings.pdf_version() >= PdfVersion::Pdf15).then(|| ser.new_ref());
        let cmap_ref = ser.new_ref();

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

        let italic_angle = self.font.italic_angle();
        let ascender = font_bbox.bottom;
        let descender = font_bbox.top;
        let base_font = base_font_name(&self.font);

        if let Some(descriptor_ref) = descriptor_ref {
            let mut descriptor = chunk.font_descriptor(descriptor_ref);
            descriptor
                .name(Name(base_font.as_bytes()))
                .flags(flags)
                .bbox(font_bbox.pdf_rect())
                .italic_angle(italic_angle)
                .ascent(ascender)
                .descent(descender)
                // Adobe recommends the family, stretch and weight for tagged PDF from 1.5 on
                // (descriptors of Type 3 fonts are only written then). The family name is
                // not known, so the next best thing is written.
                .family(Str(base_font.as_bytes()))
                .stretch(font_stretch(self.font.stretch()))
                .weight(font_weight(self.font.weight()));
            descriptor.finish();
        }

        let mut type3 = chunk.type3_font(root);
        resources.write_to(&mut type3, ser);
        // See https://github.com/typst/typst/issues/5067 for why the name is written.
        type3.name(Name(base_font.as_bytes()));
        type3.bbox(font_bbox.pdf_rect());
        type3.to_unicode(cmap_ref);
        let scale = 1.0 / self.font.units_per_em();
        type3.matrix(Matrix::from_scale(scale, scale).pdf());
        type3.first_char(0);
        type3.last_char(u8::try_from(self.glyphs.len().saturating_sub(1)).unwrap_or(u8::MAX));
        type3.widths(self.widths.iter().copied());
        if let Some(descriptor_ref) = descriptor_ref {
            type3.font_descriptor(descriptor_ref);
        }

        let mut char_procs = type3.char_procs();
        for (gid, reference) in glyph_streams.iter().enumerate() {
            let name = format!("g{gid}");
            char_procs.pair(Name(name.as_bytes()), *reference);
        }
        char_procs.finish();

        let names: Vec<String> = (0..self.glyphs.len())
            .map(|gid| format!("g{gid}"))
            .collect();
        type3
            .encoding_custom()
            .differences()
            .consecutive(0, names.iter().map(|name| Name(name.as_bytes())));
        type3.finish();

        let mut cmap = UnicodeCmap::<u8>::new(CMAP_NAME, SYSTEM_INFO);
        for code in 0..self.glyphs.len() {
            let code = u8::try_from(code).unwrap_or(u8::MAX);
            write_cmap_entry(
                &self.font,
                self.cmap_entries.get(&code),
                ser,
                &mut cmap,
                code,
            );
        }
        let cmap_bytes = cmap.finish().into_vec();
        let cmap_stream = ser.filter_stream_content(&cmap_bytes);
        let mut cmap = stream_chunk.cmap(cmap_ref, cmap_stream.data());
        cmap_stream.write_filters(&mut cmap);
        cmap.writing_mode(WMode::Horizontal);
        cmap.finish();

        ser.chunk(Section::Fonts).extend(&chunk);
        ser.chunk(Section::FontStreams).extend(&stream_chunk);
    }
}

fn font_stretch(ratio: f32) -> FontStretch {
    use skrifa::attribute::Stretch;
    match Stretch::new(ratio) {
        Stretch::ULTRA_CONDENSED => FontStretch::UltraCondensed,
        Stretch::EXTRA_CONDENSED => FontStretch::ExtraCondensed,
        Stretch::CONDENSED => FontStretch::Condensed,
        Stretch::SEMI_CONDENSED => FontStretch::SemiCondensed,
        Stretch::NORMAL => FontStretch::Normal,
        Stretch::SEMI_EXPANDED => FontStretch::SemiExpanded,
        Stretch::EXPANDED => FontStretch::Expanded,
        Stretch::EXTRA_EXPANDED => FontStretch::ExtraExpanded,
        Stretch::ULTRA_EXPANDED => FontStretch::UltraExpanded,
        _ => FontStretch::Normal,
    }
}

/// The weight rounded to a hundred, as PDF has it.
fn font_weight(weight: f32) -> u16 {
    match weight as i32 {
        150..250 => 200,
        250..350 => 300,
        350..450 => 400,
        450..550 => 500,
        550..650 => 600,
        650..750 => 700,
        750..850 => 800,
        other if other < 150 => 100,
        _ => 900,
    }
}

/// The Type 3 fonts of a font: a new one is started when the last one is full.
#[derive(Debug)]
pub(crate) struct Type3FontMapper {
    font: Font,
    fonts: Vec<Type3Font>,
}

impl Type3FontMapper {
    pub(crate) fn new(font: Font) -> Self {
        Self {
            font,
            fonts: Vec::new(),
        }
    }

    pub(crate) fn font_from_id(&self, identifier: &FontIdentifier) -> Option<&Type3Font> {
        let FontIdentifier::Type3(Type3Identifier(_, index)) = identifier else {
            return None;
        };
        self.fonts.get(*index).filter(|font| font.index == *index)
    }

    pub(crate) fn font_mut_from_id(
        &mut self,
        identifier: &FontIdentifier,
    ) -> Option<&mut Type3Font> {
        let FontIdentifier::Type3(Type3Identifier(_, index)) = identifier else {
            return None;
        };
        self.fonts
            .get_mut(*index)
            .filter(|font| font.index == *index)
    }

    pub(crate) fn fonts(&self) -> &[Type3Font] {
        &self.fonts
    }

    /// Adds a glyph if it is new; returns the font that has it and its code there.
    pub(crate) fn add_glyph(&mut self, glyph: ColoredGlyph) -> (FontIdentifier, Gid) {
        if let Some(font) = self.fonts.iter().find(|font| font.covers(&glyph)) {
            let code = font.get_gid(&glyph).unwrap_or(0);
            return (font.identifier(), code);
        }
        if self.fonts.last().is_none_or(Type3Font::is_full) {
            let font = Type3Font::new(self.font.clone(), self.fonts.len());
            self.fonts.push(font);
        }
        // The last font exists and has room.
        let last = self.fonts.len() - 1;
        let font = &mut self.fonts[last];
        let identifier = font.identifier();
        let code = font.add_glyph(glyph);
        (identifier, code)
    }
}

/// The PostScript name, cut so that it stays within the 127 bytes of a PDF name.
pub(crate) fn base_font_name(font: &Font) -> String {
    const REST_LEN: usize = 1 + 1 + IDENTITY_H.len();
    let postscript_name = font.postscript_name().unwrap_or("unknown");
    truncate(postscript_name, 127 - REST_LEN).to_string()
}
