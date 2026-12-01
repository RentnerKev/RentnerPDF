//! A subset of CSS font matching (CSS Fonts 4, §5.2): family names, then
//! `font-style`, then `font-weight`. Stretch, `unicode-range`, variable axes
//! and synthetic bold/italic are not supported yet.

use std::sync::Arc;

use super::{Family, FontId, FontOrigin, FontRegistry};
use crate::text::style::{FontStyle, ParagraphStyle};

/// CSS generic family names. Without system fonts they all resolve to the
/// default family.
const GENERIC_FAMILIES: [&str; 13] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
    "math",
    "emoji",
    "fangsong",
];

impl FontRegistry {
    /// The faces to try for every grapheme, in priority order: the style's
    /// families (unknown names skipped, generic names as the default family),
    /// the default family, then every other family. Each family contributes
    /// the face that matches the style's weight and slant. Empty when no font
    /// is registered.
    pub(crate) fn font_chain(&self, style: &ParagraphStyle) -> Vec<FontId> {
        let mut chain = Vec::new();
        let mut push = |family: Option<&Family>| {
            if let Some(face) = family.and_then(|family| self.match_face(family, style))
                && !chain.contains(&face)
            {
                chain.push(face);
            }
        };
        let default = self.default_family();
        for name in &style.font_family {
            let name = name.trim();
            if GENERIC_FAMILIES
                .iter()
                .any(|generic| generic.eq_ignore_ascii_case(name))
            {
                push(default);
            } else {
                push(self.family(name));
            }
        }
        push(default);
        for family in self.visible_families() {
            push(Some(family));
        }
        chain
    }

    /// The family a name selects: a user family wins over a default family
    /// with the same name.
    fn family(&self, name: &str) -> Option<&Family> {
        let key = name.to_ascii_lowercase();
        let mut candidates = self.families.iter().filter(|family| family.key == key);
        let first = candidates.next()?;
        if first.origin == FontOrigin::User {
            return Some(first);
        }
        candidates
            .find(|family| family.origin == FontOrigin::User)
            .or(Some(first))
    }

    /// What SVG text can use: the files of every face a family name can
    /// select, in registration order, and the default family's name.
    pub(crate) fn selectable_faces(&self) -> (Vec<Arc<Vec<u8>>>, Option<&str>) {
        let faces = self
            .visible_families()
            .flat_map(|family| &family.faces)
            .filter_map(|id| self.face(*id))
            .map(|face| Arc::clone(&face.data))
            .collect();
        let default = self
            .default_family()
            .and_then(|family| family.faces.first())
            .and_then(|id| self.face(*id))
            .map(|face| face.info.family.as_str());
        (faces, default)
    }

    /// The first user font's family, else the first default font's family.
    fn default_family(&self) -> Option<&Family> {
        self.families
            .iter()
            .find(|family| family.origin == FontOrigin::User)
            .or_else(|| self.families.first())
    }

    /// Families in registration order, without default families that a user
    /// family of the same name replaces.
    fn visible_families(&self) -> impl Iterator<Item = &Family> {
        self.families.iter().filter(|family| {
            family.origin == FontOrigin::User
                || !self
                    .families
                    .iter()
                    .any(|other| other.origin == FontOrigin::User && other.key == family.key)
        })
    }

    /// CSS font matching within one family: the closest slant first, then the
    /// closest weight; the first registered face wins a tie.
    fn match_face(&self, family: &Family, style: &ParagraphStyle) -> Option<FontId> {
        let slant_order = match style.font_style {
            FontStyle::Normal => [FontStyle::Normal, FontStyle::Oblique, FontStyle::Italic],
            FontStyle::Italic => [FontStyle::Italic, FontStyle::Oblique, FontStyle::Normal],
            FontStyle::Oblique => [FontStyle::Oblique, FontStyle::Italic, FontStyle::Normal],
        };
        let slant = slant_order.into_iter().find(|&slant| {
            family
                .faces
                .iter()
                .any(|&id| self.face(id).is_some_and(|face| face.info.style == slant))
        })?;
        family
            .faces
            .iter()
            .filter_map(|&id| {
                let info = &self.face(id)?.info;
                (info.style == slant).then_some((weight_rank(style.font_weight, info.weight), id))
            })
            .min()
            .map(|(_, id)| id)
    }
}

/// Orders available weights for a desired weight (CSS Fonts 4, §5.2 step 4):
/// an exact match first; for 400–500 heavier weights up to 500, then lighter,
/// then heavier; below 400 lighter weights first; above 500 heavier first.
/// Within each group the closer weight wins.
fn weight_rank(desired: u16, available: u16) -> (u8, u16) {
    let distance = desired.abs_diff(available);
    let group = if available == desired {
        0
    } else if (400..=500).contains(&desired) {
        if available > desired && available <= 500 {
            1
        } else if available < desired {
            2
        } else {
            3
        }
    } else if desired < 400 {
        if available < desired { 1 } else { 2 }
    } else if available > desired {
        1
    } else {
        2
    };
    (group, distance)
}
