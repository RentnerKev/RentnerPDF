//! CSS font matching (CSS Fonts 4, §5.2): family names, then
//! `font-stretch`, `font-style` and `font-weight`. A variable font matches
//! every value its axes cover and becomes an instance at those values.
//! Synthetic bold and oblique for a missing face are applied when painting.

use std::cell::RefCell;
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
    /// Each family contributes the face (or variable font instance) that
    /// matches the style's stretch, slant and weight. Empty when no font is
    /// registered.
    fn build_font_chain(&self, style: &ParagraphStyle) -> FontChain {
        let mut faces: Vec<FontInstance> = Vec::new();
        let push = |faces: &mut Vec<FontInstance>, family: Option<&Family>| {
            if let Some((id, face, slant)) =
                family.and_then(|family| self.match_face(family, style))
                && !faces.iter().any(|known| known.id == id)
            {
                faces.push(FontInstance {
                    id,
                    variation: Variation::for_style(&face.axes, style, slant),
                });
            }
        };
        let default = self.default_family();
        for name in &style.font_family {
            let name = name.trim();
            if GENERIC_FAMILIES
                .iter()
                .any(|generic| generic.eq_ignore_ascii_case(name))
            {
                push(&mut faces, default);
            } else {
                push(&mut faces, self.family(name));
            }
        }
        let explicit = faces.len();
        push(&mut faces, default);
        for family in self.visible_families() {
            push(&mut faces, Some(family));
        }
        FontChain { faces, explicit }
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
            .filter_map(|family| {
                chain.faces[chain.explicit..]
                    .iter()
                    .find(|face| family.faces.contains(&face.id))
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
    fn family(&self, key: &str) -> Option<&Family> {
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

    /// The family of the first registered font, by name: a user family of
    /// that name replaces a default one. Engines register user fonts before
    /// the bundled defaults, so this is the first user font's family, else
    /// the bundled family; fonts registered later never change it.
    fn default_family(&self) -> Option<&Family> {
        self.family(&self.families.first()?.key)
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

    /// CSS font matching within one family: the closest stretch first, then
    /// the closest slant, then the closest weight; the first registered face
    /// wins a tie. The chosen slant is used to instantiate variable axes.
    fn match_face(
        &self,
        family: &Family,
        style: &ParagraphStyle,
    ) -> Option<(FontId, &Face, FontStyle)> {
        let slant_order = match style.font_style {
            FontStyle::Normal => [FontStyle::Normal, FontStyle::Oblique, FontStyle::Italic],
            FontStyle::Italic => [FontStyle::Italic, FontStyle::Oblique, FontStyle::Normal],
            FontStyle::Oblique => [FontStyle::Oblique, FontStyle::Italic, FontStyle::Normal],
        };
        let (_, _, _, id, face, slant) = family
            .faces
            .iter()
            .filter_map(|&id| {
                let face = self.face(id)?;
                let caps = &face.capabilities;
                let slant_rank = slant_order
                    .iter()
                    .position(|&slant| caps.has_slant(slant))?;
                Some((
                    stretch_rank(style.font_stretch, caps.stretch),
                    slant_rank,
                    weight_rank(style.font_weight, caps.weight),
                    id,
                    face,
                    slant_order[slant_rank],
                ))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| (a.1, a.2, a.3).cmp(&(b.1, b.2, b.3)))
            })?;
        Some((id, face, slant))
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
mod tests {
    use std::sync::Arc;

    use super::MAX_CHAINS;
    use crate::text::FontRegistry;
    use crate::text::style::ParagraphStyle;

    #[test]
    fn chain_cache_evicts_the_least_recently_used_style() {
        let mut fonts = FontRegistry::default();
        // No engine has this id, so the thread's cache starts empty.
        fonts.publish_snapshot(u64::MAX, 0);
        let style = |index: usize| ParagraphStyle {
            font_size: 1.0 + index as f32,
            ..ParagraphStyle::default()
        };
        let chains: Vec<_> = (0..MAX_CHAINS)
            .map(|index| fonts.font_chain(&style(index)))
            .collect();
        // A hit makes the style the most recently used.
        assert!(Arc::ptr_eq(&fonts.font_chain(&style(5)), &chains[5]));
        // Two misses evict the two least recently used styles, 0 and 1.
        fonts.font_chain(&style(MAX_CHAINS));
        fonts.font_chain(&style(MAX_CHAINS + 1));
        for index in [5, 2, MAX_CHAINS - 1] {
            assert!(
                Arc::ptr_eq(&fonts.font_chain(&style(index)), &chains[index]),
                "style {index}"
            );
        }
        assert!(!Arc::ptr_eq(&fonts.font_chain(&style(0)), &chains[0]));
    }
}
