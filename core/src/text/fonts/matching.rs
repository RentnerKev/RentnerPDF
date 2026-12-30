//! CSS font matching (CSS Fonts 4, §5.2): family names, then
//! `font-stretch`, `font-style` and `font-weight`. A variable font matches
//! every value its axes cover and becomes an instance at those values.
//! Synthetic bold and oblique for a missing face are applied when painting.

use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::sync::Arc;

use super::variation::{ITALIC, SLANT, WEIGHT};
use super::{
    Face, Family, FontId, FontInstance, FontOrigin, FontRegistry, FontSnapshot, GlyphColor,
    Variation,
};
use crate::ir::FontSynthesis;
use crate::text::analysis::ScriptTag;
use crate::text::style::{FontStyle, FontVariation, ParagraphStyle};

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

// A small hot set covers repeated table/body styles without retaining arbitrary
// user input or sharing a cache lock between render threads.
const MAX_CHAINS: usize = 16;
const MAX_CACHED_FAMILIES: usize = 64;

thread_local! {
    static FONT_CHAINS: RefCell<ChainCache> = const { RefCell::new(ChainCache {
        snapshot: None,
        entries: Vec::new(),
    }) };
}

struct ChainCache {
    snapshot: Option<FontSnapshot>,
    entries: Vec<(ChainStyle, Arc<FontChain>)>,
}

struct ChainStyle {
    families: Vec<String>,
    variations: Vec<FontVariation>,
    size: u32,
    stretch: u32,
    weight: u16,
    slant: FontStyle,
}

impl ChainStyle {
    fn new(style: &ParagraphStyle) -> Self {
        Self {
            families: style
                .font_family
                .iter()
                .map(|name| name.trim().to_ascii_lowercase())
                .collect(),
            variations: style.font_variations.clone(),
            size: style.font_size.to_bits(),
            stretch: style.font_stretch.to_bits(),
            weight: style.font_weight,
            slant: style.font_style,
        }
    }

    fn matches(&self, style: &ParagraphStyle) -> bool {
        self.size == style.font_size.to_bits()
            && self.stretch == style.font_stretch.to_bits()
            && self.weight == style.font_weight
            && self.slant == style.font_style
            && self.families.len() == style.font_family.len()
            && self
                .families
                .iter()
                .zip(&style.font_family)
                .all(|(stored, name)| stored.eq_ignore_ascii_case(name.trim()))
            && self.variations.len() == style.font_variations.len()
            && self
                .variations
                .iter()
                .zip(&style.font_variations)
                .all(|(a, b)| a.tag == b.tag && a.value.to_bits() == b.value.to_bits())
    }
}

pub(crate) struct FontChain {
    pub(in crate::text) faces: Vec<FontInstance>,
    /// The faces supplied by `font-family`, ahead of the implicit fallback.
    explicit: usize,
}

impl FontChain {
    pub(crate) fn primary(&self) -> Option<&FontInstance> {
        self.faces.first()
    }
}

impl Face {
    pub(in crate::text) fn synthesis(&self, style: &ParagraphStyle) -> FontSynthesis {
        let allowed = style.font_synthesis;
        if allowed == FontSynthesis::None || self.color != GlyphColor::None {
            return FontSynthesis::None;
        }

        // Explicit settings still win when the face has those axes.
        let axis_override = |tag| {
            style
                .font_variations
                .iter()
                .any(|setting| setting.tag == tag)
                && self.axes.iter().any(|axis| axis.tag == tag)
        };
        let bold = allowed.weight()
            && style.font_weight >= 600
            && self.capabilities.weight.1 < 600.0
            && !axis_override(WEIGHT);
        let oblique = allowed.style()
            && style.font_style != FontStyle::Normal
            && !self.capabilities.italic
            && !self.capabilities.oblique
            && !axis_override(ITALIC)
            && !axis_override(SLANT);
        match (bold, oblique) {
            (false, false) => FontSynthesis::None,
            (true, false) => FontSynthesis::Weight,
            (false, true) => FontSynthesis::Style,
            (true, true) => FontSynthesis::WeightStyle,
        }
    }
}

impl FontRegistry {
    pub(crate) fn font_chain(&self, style: &ParagraphStyle) -> Arc<FontChain> {
        let uncached = || Arc::new(self.build_font_chain(style));
        let Some(snapshot) = self.snapshot() else {
            return uncached();
        };
        if self.families.len() > MAX_CACHED_FAMILIES
            || style.font_family.len() > 16
            || style.font_variations.len() > 16
            || style.font_family.iter().any(|name| name.len() > 128)
        {
            return uncached();
        }
        FONT_CHAINS.with(|local| {
            let mut cache = local.borrow_mut();
            if cache.snapshot != Some(snapshot) {
                cache.snapshot = Some(snapshot);
                cache.entries.clear();
            }
            // Entries stay in order of use, the least recently used first.
            if let Some(index) = cache
                .entries
                .iter()
                .rposition(|(key, _)| key.matches(style))
            {
                let entry = cache.entries.remove(index);
                let chain = Arc::clone(&entry.1);
                cache.entries.push(entry);
                return chain;
            }
            let chain = uncached();
            if cache.entries.len() == MAX_CHAINS {
                cache.entries.remove(0);
            }
            cache
                .entries
                .push((ChainStyle::new(style), Arc::clone(&chain)));
            chain
        })
    }

    /// The base fallback chain: the style's families (unknown names skipped,
    /// generic names as the default family), the default family, then every
    /// other family in registration order, user fonts before bundled fonts.
    /// Each family contributes the faces (or variable font instances) that
    /// match the style's stretch, slant and weight best: several files can
    /// split the characters of one face. Empty when no font is registered.
    fn build_font_chain(&self, style: &ParagraphStyle) -> FontChain {
        let mut faces: Vec<FontInstance> = Vec::new();
        let push = |faces: &mut Vec<FontInstance>, family: Option<&[FontId]>| {
            let candidates = family.unwrap_or_default();
            for (id, face, slant) in self.match_faces(candidates, style) {
                if !faces.iter().any(|known| known.id == id) {
                    faces.push(FontInstance {
                        id,
                        variation: Variation::for_style(&face.axes, style, slant),
                    });
                }
            }
        };
        let default = self
            .default_family()
            .map(|family| self.family_faces(family));
        let default = default.as_deref();
        for name in &style.font_family {
            let name = name.trim();
            if GENERIC_FAMILIES
                .iter()
                .any(|generic| generic.eq_ignore_ascii_case(name))
            {
                push(&mut faces, default);
            } else {
                let named = self.family(name).map(|family| self.family_faces(family));
                push(&mut faces, named.as_deref());
            }
        }
        let explicit = faces.len();
        push(&mut faces, default);
        for family in self.visible_families() {
            let all = self.family_faces(family);
            push(&mut faces, Some(&all));
            for part in self.own_families(&all) {
                push(&mut faces, Some(&part));
            }
        }
        FontChain { faces, explicit }
    }

    /// The faces of a family by the family names in their files, if there are
    /// several. A file with another weight can have characters that the best
    /// match lacks.
    fn own_families(&self, faces: &[FontId]) -> Vec<Vec<FontId>> {
        let mut parts: Vec<(Option<&str>, Vec<FontId>)> = Vec::new();
        for &id in faces {
            let own = self.face(id).and_then(|face| face.own_family.as_deref());
            match parts.iter_mut().find(|(name, _)| *name == own) {
                Some((_, faces)) => faces.push(id),
                None => parts.push((own, vec![id])),
            }
        }
        if parts.len() < 2 {
            return Vec::new();
        }
        parts.into_iter().map(|(_, faces)| faces).collect()
    }

    /// Promotes the rule families within the implicit part of the chain.
    /// The paragraph's primary face still supplies its line and decoration metrics.
    pub(in crate::text) fn script_chain(
        &self,
        chain: &FontChain,
        script: ScriptTag,
        language: Option<&str>,
    ) -> Option<Vec<FontInstance>> {
        let mut preferred = self
            .fallback
            .iter()
            .filter(|rule| rule.matches(script, language))
            .flat_map(|rule| &rule.families)
            .filter_map(|name| self.family(name))
            .flat_map(|family| {
                let faces = self.family_faces(family);
                chain.faces[chain.explicit..]
                    .iter()
                    .filter(move |face| faces.contains(&face.id))
            })
            .peekable();
        preferred.peek()?;
        let mut faces = Vec::with_capacity(chain.faces.len());
        faces.extend_from_slice(&chain.faces[..chain.explicit]);
        for face in preferred.chain(&chain.faces[chain.explicit..]) {
            if !faces.iter().any(|known| known.id == face.id) {
                faces.push(face.clone());
            }
        }
        Some(faces)
    }

    /// Family names match ASCII case-insensitively. A user family wins over a
    /// default family with the same key.
    pub(super) fn family(&self, key: &str) -> Option<&Family> {
        let mut candidates = self
            .families
            .iter()
            .filter(|family| family.key.eq_ignore_ascii_case(key));
        let first = candidates.next()?;
        if first.origin == FontOrigin::User {
            return Some(first);
        }
        candidates
            .find(|family| family.origin == FontOrigin::User)
            .or(Some(first))
    }

    /// The faces of a family. A user family that is only a part of the names
    /// in its files, such as `Noto Sans` for a file `Noto Sans SemiBold`,
    /// completes a default family of that name instead of replacing it.
    pub(super) fn family_faces<'a>(&self, family: &'a Family) -> Cow<'a, [FontId]> {
        let mut faces = Cow::Borrowed(family.faces.as_slice());
        if family.origin == FontOrigin::User && family.is_derived {
            let default = self
                .families
                .iter()
                .find(|other| other.origin == FontOrigin::Default && other.key == family.key);
            if let Some(default) = default {
                faces.to_mut().extend_from_slice(&default.faces);
            }
        }
        faces
    }

    /// The family of the first registered font, by name: a user family of
    /// that name replaces a default one. Engines register user fonts before
    /// the bundled defaults, so this is the first user font's family, else
    /// the bundled family.
    ///
    /// For a file `Poppins SemiBold`, it is `Poppins` with all its weights.
    /// It stays the family of the file if that has another width, or a style
    /// that the larger family lacks.
    pub(super) fn default_family(&self) -> Option<&Family> {
        match &self.default_family {
            Some(key) => self.family(key),
            None => self.first_family(),
        }
    }

    /// Keeps the default family that the fonts so far have, whatever fonts
    /// come later.
    pub(crate) fn keep_default_family(&mut self) {
        self.default_family = self.first_family().map(|family| family.key.as_str().into());
    }

    fn first_family(&self) -> Option<&Family> {
        let family = self.family(&self.families.first()?.key)?;
        let Some((face, name)) = self
            .faces
            .first()
            .and_then(|face| Some((face, face.own_family.as_deref()?)))
        else {
            return Some(family);
        };
        let own = self.family(name);
        let is_complete = own.is_none_or(|own| own.is_alias);
        if is_complete && face.info.stretch == 100.0 {
            Some(family)
        } else {
            own
        }
    }

    /// Families in registration order, without other names of their faces and
    /// without default families that a user family of the same name replaces.
    pub(super) fn visible_families(&self) -> impl Iterator<Item = &Family> {
        self.families.iter().filter(|family| {
            !family.is_alias
                && (family.origin == FontOrigin::User
                    || !self
                        .families
                        .iter()
                        .any(|other| other.origin == FontOrigin::User && other.key == family.key))
        })
    }

    /// CSS font matching within the faces of a family: the closest stretch
    /// first, then the closest slant, then the closest weight. Returns every
    /// face that matches equally well, in the order of registration, with the
    /// slant that instantiates its variable axes.
    fn match_faces<'a>(
        &'a self,
        family: &[FontId],
        style: &ParagraphStyle,
    ) -> impl Iterator<Item = (FontId, &'a Face, FontStyle)> {
        let slant_order = match style.font_style {
            FontStyle::Normal => [FontStyle::Normal, FontStyle::Oblique, FontStyle::Italic],
            FontStyle::Italic => [FontStyle::Italic, FontStyle::Oblique, FontStyle::Normal],
            FontStyle::Oblique => [FontStyle::Oblique, FontStyle::Italic, FontStyle::Normal],
        };
        let mut best: Option<MatchRank> = None;
        let mut matches = Vec::new();
        for &id in family {
            let Some(face) = self.face(id) else {
                continue;
            };
            let caps = &face.capabilities;
            let Some(slant) = slant_order.iter().position(|&slant| caps.has_slant(slant)) else {
                continue;
            };
            let rank = MatchRank {
                stretch: stretch_rank(style.font_stretch, caps.stretch),
                slant,
                weight: weight_rank(style.font_weight, caps.weight),
            };
            let order = best.map_or(Ordering::Less, |best| rank.compare(best));
            if order == Ordering::Less {
                best = Some(rank);
                matches.clear();
            }
            if order != Ordering::Greater {
                matches.push((id, face, slant_order[slant]));
            }
        }
        matches.into_iter()
    }
}

/// How far a face is from a style; lower is better.
#[derive(Clone, Copy)]
struct MatchRank {
    stretch: f32,
    slant: usize,
    weight: (u8, u32),
}

impl MatchRank {
    fn compare(self, other: Self) -> Ordering {
        self.stretch
            .total_cmp(&other.stretch)
            .then_with(|| (self.slant, self.weight).cmp(&(other.slant, other.weight)))
    }
}

/// Orders available widths for a desired `font-stretch` percentage (CSS
/// Fonts 4, §5.2 step 4a): a covered value first; at or below 100 % the
/// narrower widths by closeness, then the wider ones; above 100 % the
/// other way round. Lower is better.
fn stretch_rank(desired: f32, (min, max): (f32, f32)) -> f32 {
    if (min..=max).contains(&desired) {
        return 0.0;
    }
    // Distances stay below 10,000 % for any sane font.
    const SECOND: f32 = 10_000.0;
    let narrower = max < desired;
    let distance = if narrower {
        desired - max
    } else {
        min - desired
    };
    let preferred = narrower == (desired <= 100.0);
    if preferred {
        distance
    } else {
        SECOND + distance
    }
}

/// Orders available weights for a desired weight (CSS Fonts 4, §5.2 step 4):
/// a covered weight first; for 400–500 heavier weights up to 500, then
/// lighter, then heavier; below 400 lighter weights first; above 500 heavier
/// first. Within each group the closer weight wins. A variable face's range
/// counts with its closest end.
fn weight_rank(desired: u16, (min, max): (f32, f32)) -> (u8, u32) {
    let wanted = f32::from(desired);
    if (min..=max).contains(&wanted) {
        return (0, 0);
    }
    let available = if wanted < min { min } else { max };
    // Ranks compare in hundredths of a weight unit.
    let distance = ((available - wanted).abs() * 100.0).round() as u32;
    let group = if (400.0..=500.0).contains(&wanted) {
        if available > wanted && available <= 500.0 {
            1
        } else if available < wanted {
            2
        } else {
            3
        }
    } else if wanted < 400.0 {
        if available < wanted { 1 } else { 2 }
    } else if available > wanted {
        1
    } else {
        2
    };
    (group, distance)
}

#[cfg(test)]
mod tests;
