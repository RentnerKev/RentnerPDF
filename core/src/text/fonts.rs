//! Fonts registered from bytes: one parsed face per file, grouped into
//! families by the family name read from the font.
//!
//! The registry knows two origins. Fonts the caller passes are user fonts;
//! RentnerPDF's bundled default fonts (D-21) are registered as default fonts
//! and only serve families no user font defines. Registration only appends,
//! so a [`FontId`] names the same face for the registry's whole life and a
//! clone (which shares the parsed faces) can grow without touching the
//! original: the engine swaps in a grown clone when a font is registered
//! after creation. Matching faces to a style lives in [`matching`], variable
//! font instances in [`variation`].

mod checks;
mod fallback_rules;
mod matching;
mod variation;

use std::ops::Range;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use crate::fonts::sfnt::{Attributes, FontRef, GlyphId, Os2, POSTSCRIPT_NAME, Style, UnicodeMap};

use super::style::FontStyle;
use crate::error::{Error, ErrorCode};
pub use fallback_rules::FontFallbackRule;
pub(crate) use matching::FontChain;
pub(crate) use variation::Variation;
use variation::{Axis, Capabilities};

/// A registered font face: its index in registration order, user fonts and
/// default fonts counted together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontId(u32);

impl FontId {
    /// Position of the face in registration order.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }

    #[cfg(test)]
    pub(crate) fn from_index(index: usize) -> Self {
        Self(index as u32)
    }
}

/// A registered face at one position of its design space: the face itself
/// for a static font, an instance for a variable font.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FontInstance {
    pub(crate) id: FontId,
    pub(crate) variation: Variation,
}

#[cfg(all(
    feature = "viewer",
    any(not(target_arch = "wasm32"), rentnerpdf_layout_viewer)
))]
impl FontInstance {
    /// The position on the variation axes; empty for the face itself.
    pub(crate) fn coordinates(&self) -> Vec<(crate::fonts::sfnt::Tag, f32)> {
        if self.variation.is_default() {
            return Vec::new();
        }
        self.variation.table_coordinates().collect()
    }
}

/// Family, weight and style the engine read from a registered font.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceInfo {
    family: String,
    weight: u16,
    style: FontStyle,
    stretch: f32,
    variable: bool,
    color: bool,
}

impl FaceInfo {
    /// Typographic family name (name ID 16), else the family name (ID 1).
    #[must_use]
    pub fn family(&self) -> &str {
        &self.family
    }

    /// `usWeightClass` from the OS/2 table, 1–1000.
    #[must_use]
    pub fn weight(&self) -> u16 {
        self.weight
    }

    /// Italic or oblique from the OS/2 selection flags and the italic angle.
    #[must_use]
    pub fn style(&self) -> FontStyle {
        self.style
    }

    /// Width as a `font-stretch` percentage from `usWidthClass`; 100 is
    /// normal.
    #[must_use]
    pub fn stretch(&self) -> f32 {
        self.stretch
    }

    /// Whether the font has variation axes (`fvar`). Weight, style and
    /// stretch are then those of its default instance; text selects other
    /// instances by `font-weight`, `font-stretch` and `font-style`.
    #[must_use]
    pub fn is_variable(&self) -> bool {
        self.variable
    }

    /// Whether the font has color glyphs (a `COLR`, `CBDT`, `sbix` or
    /// `SVG ` table), such as an emoji font.
    #[must_use]
    pub fn is_color(&self) -> bool {
        self.color
    }
}

/// Who registered a font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontOrigin {
    /// Passed by the caller; defines families.
    User,
    /// Bundled with RentnerPDF; used for families no user font defines.
    Default,
}

/// Color tables available to the PDF writer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GlyphColor {
    None,
    Supported,
    /// SVG without another color format, after existing color and outline faces.
    SvgOnly,
}

/// One parsed font: the shaping view and the PDF writer's view share the bytes.
pub(crate) struct Face {
    pub(super) latin1_coverage: [u64; 4],
    pub(crate) pdf: crate::pdf::text::Font,
    charmap: UnicodeMap,
    shaping: OnceLock<Option<super::shaper::ShapingFace>>,
    pdf_instances: RwLock<Vec<(Variation, crate::pdf::text::Font)>>,
    /// The font file, shared with both views (and with SVG text).
    data: Arc<Vec<u8>>,
    pub(crate) units_per_em: f32,
    /// Ascender and descender per em, both positive.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    /// The underline (`post`) and strikeout (`OS/2`) the font suggests:
    /// the top of the line above the baseline and its thickness, per em.
    pub(crate) underline: Option<(f32, f32)>,
    pub(crate) strikeout: Option<(f32, f32)>,
    pub(super) color: GlyphColor,
    svg_glyphs: bool,
    info: FaceInfo,
    /// Variation axes; empty for a static font.
    axes: Vec<Axis>,
    /// The weights, widths and slants font matching can select.
    capabilities: Capabilities,
}

/// The faces of one family from one origin.
#[derive(Clone)]
struct Family {
    /// ASCII-lowercased family name.
    key: String,
    origin: FontOrigin,
    faces: Vec<FontId>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct FontSnapshot {
    engine: u64,
    generation: u64,
}

/// A clone shares everything until one of the two registers a font.
#[derive(Clone, Default)]
pub(crate) struct FontRegistry {
    snapshot: Option<FontSnapshot>,
    /// Never removed or reordered.
    faces: Arc<Vec<Arc<Face>>>,
    /// In registration order of each family's first face.
    families: Arc<Vec<Family>>,
    fallback: Arc<[FontFallbackRule]>,
}

impl FontRegistry {
    pub(crate) fn publish_snapshot(&mut self, engine: u64, generation: u64) {
        self.snapshot = Some(FontSnapshot { engine, generation });
    }

    pub(super) fn snapshot(&self) -> Option<FontSnapshot> {
        self.snapshot
    }

    pub(crate) fn with_fallback(rules: Vec<FontFallbackRule>) -> Result<Self, Error> {
        Ok(Self {
            fallback: FontFallbackRule::compile(rules)?,
            ..Self::default()
        })
    }

    pub(super) fn has_fallback_rules(&self) -> bool {
        !self.fallback.is_empty()
    }

    /// Parses and registers a TrueType or OpenType font (first face of a
    /// collection). A variable font is registered once and serves every
    /// weight, width and slant its axes cover.
    pub(crate) fn register(&mut self, data: Vec<u8>, origin: FontOrigin) -> Result<FontId, Error> {
        let id =
            FontId(u32::try_from(self.faces.len()).map_err(|_| {
                Error::new(ErrorCode::LimitExceeded, "too many registered font faces")
            })?);
        let invalid = || {
            Error::new(
                ErrorCode::UnsupportedFont,
                format!("font {} is not a valid TrueType or OpenType font", id.0),
            )
        };
        let unsupported = |detail: std::fmt::Arguments<'_>| {
            Error::new(
                ErrorCode::UnsupportedFont,
                format!("font {}: {detail}", id.0),
            )
        };
        let tables = checks::TableDirectory::new(&data);
        if let Some(units) = tables
            .as_ref()
            .and_then(checks::TableDirectory::units_per_em)
            && !checks::UNITS_PER_EM.contains(&units)
        {
            return Err(unsupported(format_args!(
                "{units} units per em are outside OpenType's 16 to 16384"
            )));
        }
        if let Some(glyph) = tables
            .as_ref()
            .and_then(checks::contourless_glyph_with_points)
        {
            return Err(unsupported(format_args!(
                "glyph {glyph} has no contours but point data, which the PDF writer cannot read"
            )));
        }
        if let Some(problem) = tables
            .as_ref()
            .and_then(checks::TableDirectory::name_table_problem)
        {
            return Err(unsupported(format_args!(
                "its name table {problem}, which the PDF writer cannot subset"
            )));
        }
        let color = tables.map_or((GlyphColor::None, false), |tables| tables.glyph_color());
        let data = Arc::new(data);
        let sfnt = FontRef::from_index(&data, 0).map_err(|_| invalid())?;
        // The PDF writer expects the OpenType PostScript name to be ASCII.
        if sfnt
            .names(POSTSCRIPT_NAME)
            .any(|name| name.chars().any(|character| !character.is_ascii()))
        {
            return Err(unsupported(format_args!(
                "its name table has a non-ASCII PostScript name"
            )));
        }
        let pdf_data = crate::data::Data::from(Arc::clone(&data));
        let charmap = UnicodeMap::new(pdf_data.clone(), 0).map_err(|_| invalid())?;
        let pdf = crate::pdf::text::Font::new(pdf_data, 0).ok_or_else(invalid)?;
        let face = Face::new(pdf, charmap, &sfnt, Arc::clone(&data), color);
        let key = face.info.family.to_ascii_lowercase();
        let families = Arc::make_mut(&mut self.families);
        match families
            .iter_mut()
            .find(|family| family.key == key && family.origin == origin)
        {
            Some(family) => family.faces.push(id),
            None => families.push(Family {
                key,
                origin,
                faces: vec![id],
            }),
        }
        Arc::make_mut(&mut self.faces).push(Arc::new(face));
        self.snapshot = None;
        Ok(id)
    }

    pub(crate) fn face(&self, id: FontId) -> Option<&Face> {
        self.faces.get(id.index()).map(|face| &**face)
    }

    pub(crate) fn infos(&self) -> impl ExactSizeIterator<Item = &FaceInfo> {
        self.faces.iter().map(|face| &face.info)
    }

    /// Byte addresses that identify eligible fonts in the PDF output's SVG callback,
    /// which receives a slice of the same shared bytes but no font handle.
    pub(crate) fn svg_glyph_sources(&self) -> Vec<Range<usize>> {
        self.faces
            .iter()
            .filter(|face| face.svg_glyphs)
            .map(|face| {
                let bytes = face.data.as_ptr_range();
                bytes.start.addr()..bytes.end.addr()
            })
            .collect()
    }

    /// The PDF writer's font for an instance; a variable font at another
    /// position than its default gets a font of its own, which the PDF output
    /// instances when it subsets.
    pub(crate) fn pdf_font(&self, instance: &FontInstance) -> Option<crate::pdf::text::Font> {
        const MAX_INSTANCES: usize = 16;
        let face = self.face(instance.id)?;
        if instance.variation.is_default() {
            return Some(face.pdf.clone());
        }
        let cached = |instances: &[(Variation, crate::pdf::text::Font)]| {
            instances
                .iter()
                .find(|(variation, _)| variation == &instance.variation)
                .map(|(_, font)| font.clone())
        };
        if let Some(font) = cached(
            &face
                .pdf_instances
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        ) {
            return Some(font);
        }
        let coordinates: Vec<_> = instance.variation.table_coordinates().collect();
        let font = crate::pdf::text::Font::new_variable(
            crate::data::Data::from(Arc::clone(&face.data)),
            0,
            &coordinates,
        )?;
        let mut instances = face
            .pdf_instances
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = cached(&instances) {
            return Some(cached);
        }
        if instances.len() == MAX_INSTANCES {
            instances.remove(0);
        }
        instances.push((instance.variation.clone(), font.clone()));
        Some(font)
    }
}

impl Face {
    fn new(
        pdf: crate::pdf::text::Font,
        charmap: UnicodeMap,
        tables: &FontRef<'_>,
        data: Arc<Vec<u8>>,
        color: (GlyphColor, bool),
    ) -> Self {
        let (color, svg_glyphs) = color;
        let os2 = tables.os2().ok();
        let post = tables.post().ok();
        let typo_line = os2.map(|os2| (os2.s_typo_ascender(), os2.s_typo_descender()));
        let hhea_line = tables
            .hhea()
            .ok()
            .map(|hhea| (hhea.ascender(), hhea.descender()));
        let line = if os2.is_some_and(|os2| os2.fs_selection() & Os2::USE_TYPO_METRICS != 0) {
            typo_line.or(hhea_line)
        } else {
            hhea_line.or(typo_line)
        };
        let units_per_em = tables
            .head()
            .ok()
            .map(|head| head.units_per_em())
            .filter(|&units| checks::UNITS_PER_EM.contains(&usize::from(units)))
            .map_or(1000.0, f32::from);
        let (ascent, descent) = line.map_or((0.8, 0.2), |(ascent, descent)| {
            (
                f32::from(ascent).abs() / units_per_em,
                f32::from(descent).abs() / units_per_em,
            )
        });
        let decoration = |(offset, thickness): (i16, i16)| {
            (thickness > 0).then_some((
                f32::from(offset) / units_per_em,
                f32::from(thickness) / units_per_em,
            ))
        };
        let underline = post
            .and_then(|post| decoration((post.underline_position(), post.underline_thickness())));
        let strikeout =
            os2.and_then(|os2| decoration((os2.y_strikeout_position(), os2.y_strikeout_size())));
        let attributes = Attributes::new(tables);
        // usWeightClass is 1–1000; clamp broken fonts into CSS's range.
        let weight = attributes.weight.round().clamp(1.0, 1000.0) as u16;
        let style = match attributes.style {
            Style::Normal => FontStyle::Normal,
            Style::Italic => FontStyle::Italic,
            Style::Oblique(_) => FontStyle::Oblique,
        };
        let stretch = attributes.stretch * 100.0;
        let axes = variation::axes(tables);
        let capabilities = Capabilities::new(f32::from(weight), stretch, style, &axes);
        let info = FaceInfo {
            family: family_name(tables),
            weight,
            style,
            stretch,
            variable: !axes.is_empty(),
            color: color != GlyphColor::None,
        };
        let latin1_coverage = {
            let mut bits = [0_u64; 4];
            for index in 0..=u8::MAX {
                if charmap.map(char::from(index)).is_some() {
                    bits[usize::from(index) / 64] |= 1_u64 << (index % 64);
                }
            }
            bits
        };
        Self {
            latin1_coverage,
            pdf,
            charmap,
            shaping: OnceLock::new(),
            pdf_instances: RwLock::default(),
            data,
            units_per_em,
            ascent,
            descent,
            underline,
            strikeout,
            color,
            svg_glyphs,
            info,
            axes,
            capabilities,
        }
    }

    pub(super) fn shaping_tables(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(&self.data, 0).ok()
    }

    pub(super) fn shaping_face(&self) -> Option<(&super::shaper::ShapingFace, &[u8])> {
        let face = self
            .shaping
            .get_or_init(|| super::shaper::ShapingFace::new(&self.data))
            .as_ref()?;
        Some((face, &self.data))
    }

    pub(super) fn charmap(&self) -> &UnicodeMap {
        &self.charmap
    }

    #[cfg(test)]
    pub(super) fn reference_font(&self) -> Option<harfrust::Font> {
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = self.data.clone();
        harfrust::Font::new(data, 0)
    }

    pub(super) fn data_len(&self) -> usize {
        self.data.len()
    }

    /// Whether the font maps every character; joiners, variation selectors
    /// and other default-ignorable characters do not count.
    pub(crate) fn covers(&self, chars: &[char]) -> bool {
        chars
            .iter()
            .filter(|&&c| !super::unicode::is_default_ignorable(c))
            .all(|&c| self.covers_char(c))
    }

    pub(crate) fn covers_char(&self, c: char) -> bool {
        if c <= '\u{00ff}' {
            let index = c as usize;
            return self.latin1_coverage[index / 64] & (1_u64 << (index % 64)) != 0;
        }
        self.charmap.map(c).is_some()
    }

    pub(crate) fn covers_variant(&self, base: char, selector: char) -> bool {
        self.charmap.map_variant(base, selector).is_some()
    }

    pub(super) fn glyph_for(&self, character: char) -> Option<GlyphId> {
        self.charmap.map(character)
    }
}

fn family_name(font: &FontRef<'_>) -> String {
    let Ok(names) = font.name() else {
        return String::new();
    };
    const TYPOGRAPHIC_FAMILY: u16 = 16;
    const FAMILY: u16 = 1;
    [TYPOGRAPHIC_FAMILY, FAMILY]
        .into_iter()
        .filter_map(|id| names.english_or_first(id))
        .map(|name| name.to_string())
        .find(|name| !name.trim().is_empty())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{FontOrigin, FontRegistry};

    #[test]
    #[allow(clippy::expect_used, reason = "the licensed font fixtures register")]
    fn default_face_metadata_matches_the_original_reader() {
        use super::FontStyle;
        use harfrust::font::{attribute::Style, name::NameId};

        let fixtures = [
            include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").as_slice(),
            include_bytes!("../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
            include_bytes!("../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf").as_slice(),
            include_bytes!("../../../fixtures/fonts/OpenSans-Variable-Subset.ttf").as_slice(),
        ];
        let mut registry = FontRegistry::default();
        for bytes in fixtures {
            let id = registry
                .register(bytes.to_vec(), FontOrigin::User)
                .expect("font fixture");
            let face = registry.face(id).expect("registered face");
            let font = face.reference_font().expect("reference face");
            let attributes = font.default_attributes();
            let style = match attributes.style {
                Style::Normal => FontStyle::Normal,
                Style::Italic => FontStyle::Italic,
                Style::Oblique(_) => FontStyle::Oblique,
            };
            let names = font.names();
            let family = [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME]
                .into_iter()
                .filter_map(|id| names.get(id)?.english_or_first())
                .map(|name| name.name().to_string())
                .find(|name| !name.trim().is_empty())
                .unwrap_or_default();
            let metrics = font.metrics();
            let advance = f32::from(metrics.units_per_em);
            let selected_line = if metrics.use_typo_metrics {
                metrics.typo_line.or(metrics.hhea_line)
            } else {
                metrics.hhea_line.or(metrics.typo_line)
            };
            let (ascent, descent) = selected_line.map_or((0.8, 0.2), |line| {
                (
                    line.ascender.to_f32() / advance,
                    line.descender.to_f32().abs() / advance,
                )
            });
            let decoration = |line: harfrust::font::metrics::Decoration| {
                let thickness = line.thickness.to_f64() as f32 / advance;
                (thickness > 0.0).then_some((line.position.to_f64() as f32 / advance, thickness))
            };
            let style_metrics = font.style_metrics();
            assert_eq!(face.info.family(), family);
            assert_eq!(face.info.style(), style);
            assert_eq!(
                face.info.weight(),
                attributes.weight.value().clamp(1.0, 1000.0) as u16
            );
            assert_eq!(face.info.stretch(), attributes.width.percentage());
            assert_eq!(face.units_per_em, advance);
            assert_eq!((face.ascent, face.descent), (ascent, descent));
            assert_eq!(face.underline, style_metrics.underline.and_then(decoration));
            assert_eq!(
                face.strikeout,
                style_metrics.strike_through.and_then(decoration)
            );
        }
    }

    #[test]
    #[allow(clippy::expect_used, reason = "the licensed variable font shapes")]
    fn variable_font_bytes_are_released_when_the_engine_drops() {
        use crate::text::ParagraphStyle;
        use crate::{Engine, EngineOptions};
        use std::sync::Arc;

        let engine = Engine::new(EngineOptions {
            fonts: vec![
                include_bytes!("../../../fixtures/fonts/OpenSans-Variable-Subset.ttf").to_vec(),
            ],
            ..EngineOptions::default()
        })
        .expect("engine");
        let fonts = engine.fonts();
        let face = fonts
            .registry()
            .face(super::FontId(0))
            .expect("registered variable face");
        let source = Arc::downgrade(&face.data);
        engine
            .layout_paragraph(
                "office",
                &ParagraphStyle {
                    font_weight: 700,
                    ..ParagraphStyle::default()
                },
            )
            .expect("variable shaping");
        drop(fonts);
        drop(engine);
        assert!(source.upgrade().is_none());
    }

    #[test]
    #[allow(clippy::expect_used, reason = "both font fixtures register")]
    fn coverage_matches_the_original_character_map() {
        let fixtures = [
            include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").as_slice(),
            include_bytes!("../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf").as_slice(),
            include_bytes!("../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
            include_bytes!("../../../fixtures/fonts/NotoColorEmoji-CBDT-Subset.ttf").as_slice(),
        ];
        let mut registry = FontRegistry::default();
        for bytes in fixtures {
            let id = registry
                .register(bytes.to_vec(), FontOrigin::User)
                .expect("licensed font fixture");
            let face = registry.face(id).expect("newly registered face");
            let reference = face.reference_font().expect("reference face");
            let original = reference.charmap();
            for byte in 0..=u8::MAX {
                let c = char::from(byte);
                assert_eq!(
                    face.covers_char(c),
                    original.map_unicode(c).is_some(),
                    "{c:?}"
                );
            }
            for (code, glyph) in original.unicodes() {
                if let Some(character) = char::from_u32(code) {
                    assert_eq!(
                        face.glyph_for(character).map(|id| id.to_u32()),
                        Some(glyph.to_u32())
                    );
                }
            }
            for (code, selector, glyph) in original.unicode_variants() {
                if let (Some(character), Some(selector)) =
                    (char::from_u32(code), char::from_u32(selector))
                {
                    assert_eq!(
                        face.charmap
                            .map_variant(character, selector)
                            .map(|id| id.to_u32()),
                        Some(glyph.to_u32())
                    );
                }
            }
        }
    }
}
