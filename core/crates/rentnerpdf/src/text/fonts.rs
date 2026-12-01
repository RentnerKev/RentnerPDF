//! Fonts registered from bytes: one parsed face per file, grouped into
//! families by the family name read from the font.
//!
//! The registry knows two origins. Fonts the caller passes are user fonts;
//! RentnerPDF's bundled default fonts (D-21) are registered as default fonts
//! and only serve families no user font defines. Matching faces to a style
//! lives in [`matching`].

mod matching;

use std::sync::Arc;

use harfrust::Font;
use harfrust::font::attribute::Style;
use harfrust::font::name::NameId;

use super::style::FontStyle;
use crate::error::{Error, ErrorCode};

/// A registered font face: its index in registration order, user fonts and
/// default fonts counted together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontId(usize);

impl FontId {
    /// Position of the face in registration order.
    #[must_use]
    pub fn index(self) -> usize {
        self.0
    }

    #[cfg(test)]
    pub(crate) fn from_index(index: usize) -> Self {
        Self(index)
    }
}

/// Family, weight and style the engine read from a registered font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceInfo {
    family: String,
    weight: u16,
    style: FontStyle,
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
}

/// Who registered a font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontOrigin {
    /// Passed by the caller; defines families.
    User,
    /// Bundled with RentnerPDF; used for families no user font defines.
    Default,
}

/// One parsed font: the shaping view and the PDF writer's view share the bytes.
pub(crate) struct Face {
    pub(crate) shaper: Font,
    pub(crate) pdf: krilla::text::Font,
    /// The font file, shared with both views (and with SVG text).
    data: Arc<Vec<u8>>,
    pub(crate) units_per_em: f32,
    /// Ascender and descender per em, both positive.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    info: FaceInfo,
}

/// The faces of one family from one origin.
struct Family {
    /// ASCII-lowercased family name.
    key: String,
    origin: FontOrigin,
    faces: Vec<FontId>,
}

#[derive(Default)]
pub(crate) struct FontRegistry {
    faces: Vec<Face>,
    /// In registration order of each family's first face.
    families: Vec<Family>,
}

impl FontRegistry {
    /// Parses and registers a TrueType or OpenType font (first face of a
    /// collection; the default instance of a variable font).
    pub(crate) fn register(&mut self, data: Vec<u8>, origin: FontOrigin) -> Result<FontId, Error> {
        let id = FontId(self.faces.len());
        let invalid = || {
            Error::new(
                ErrorCode::UnsupportedFont,
                format!("font {} is not a valid TrueType or OpenType font", id.0),
            )
        };
        let data = Arc::new(data);
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = data.clone();
        let shaper = Font::new(shared, 0).ok_or_else(invalid)?;
        let pdf = krilla::text::Font::new(krilla::Data::from(Arc::clone(&data)), 0)
            .ok_or_else(invalid)?;
        let face = Face::new(shaper, pdf, data);
        let key = face.info.family.to_ascii_lowercase();
        match self
            .families
            .iter_mut()
            .find(|family| family.key == key && family.origin == origin)
        {
            Some(family) => family.faces.push(id),
            None => self.families.push(Family {
                key,
                origin,
                faces: vec![id],
            }),
        }
        self.faces.push(face);
        Ok(id)
    }

    pub(crate) fn face(&self, id: FontId) -> Option<&Face> {
        self.faces.get(id.0)
    }

    pub(crate) fn infos(&self) -> impl ExactSizeIterator<Item = &FaceInfo> {
        self.faces.iter().map(|face| &face.info)
    }
}

impl Face {
    fn new(shaper: Font, pdf: krilla::text::Font, data: Arc<Vec<u8>>) -> Self {
        let metrics = shaper.metrics();
        let line = if metrics.use_typo_metrics {
            metrics.typo_line.or(metrics.hhea_line)
        } else {
            metrics.hhea_line.or(metrics.typo_line)
        };
        let units_per_em = f32::from(metrics.units_per_em.max(1));
        let (ascent, descent) = line.map_or((0.8, 0.2), |line| {
            (
                line.ascender.to_f32() / units_per_em,
                line.descender.to_f32().abs() / units_per_em,
            )
        });
        let attributes = shaper.default_attributes();
        // usWeightClass is 1–1000; clamp broken fonts into CSS's range.
        let weight = attributes.weight.value().round().clamp(1.0, 1000.0) as u16;
        let style = match attributes.style {
            Style::Normal => FontStyle::Normal,
            Style::Italic => FontStyle::Italic,
            Style::Oblique(_) => FontStyle::Oblique,
        };
        let info = FaceInfo {
            family: family_name(&shaper),
            weight,
            style,
        };
        Self {
            shaper,
            pdf,
            data,
            units_per_em,
            ascent,
            descent,
            info,
        }
    }

    /// Whether the font maps every character; joiners, variation selectors
    /// and other default-ignorable characters do not count.
    pub(crate) fn covers(&self, chars: &[char]) -> bool {
        let charmap = self.shaper.charmap();
        chars
            .iter()
            .filter(|&&c| !super::analysis::is_default_ignorable(c))
            .all(|&c| charmap.map_unicode(c).is_some())
    }
}

fn family_name(font: &Font) -> String {
    let names = font.names();
    [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME]
        .into_iter()
        .filter_map(|id| names.get(id)?.english_or_first())
        .map(|name| name.name().chars().collect::<String>())
        .find(|name| !name.trim().is_empty())
        .unwrap_or_default()
}
