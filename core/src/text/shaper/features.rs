use std::sync::Arc;

#[cfg(test)]
use crate::fonts::sfnt::FontRef;
#[cfg(test)]
use crate::fonts::sfnt::layout::GlyphDefinitions;
use crate::fonts::sfnt::layout::{Layout, Script};
use crate::fonts::sfnt::{F2Dot14, Location};

#[cfg(test)]
use super::accel::compile_lookup;
use super::accel::{CompiledLookup, CompiledPairLookup, ShapingFace};
use super::matching::Joiners;
#[cfg(test)]
use super::broken_definitions;
use super::scripts::{Form, ScriptKind};
use super::{RunKey, i16_at, offset32, u16_at, u32_at};

const MAX_STEPS: usize = 4096;

pub(super) struct LookupStep {
    pub(super) index: u16,
    pub(super) stage: u8,
    /// Zero permits every glyph. A nonzero value selects the applicable forms.
    pub(super) forms: u16,
    /// The joiners that the features of the lookup leave to the font.
    pub(super) joiners: Joiners,
    /// Whether the lookups stay in the syllable of the glyph that they start
    /// at, as those of the features from `locl` to `cjct` of the Universal
    /// Shaping Engine do. Those of a required feature never do.
    pub(super) syllables: bool,
    /// Whether alternate substitutions apply. HarfRust takes the alternate by
    /// the bits that the features of a lookup set on a glyph, which gives
    /// none if a feature for some forms shares the lookup with one for all
    /// glyphs in a stage.
    pub(super) alternates: bool,
    pub(super) starts: Option<Arc<CompiledLookup>>,
    pub(super) pairs: Option<Arc<CompiledPairLookup>>,
}

#[derive(Default)]
pub(in crate::text) struct Plan {
    pub(super) gsub: Vec<LookupStep>,
    pub(super) gpos: Vec<LookupStep>,
    pub(super) has_kern: bool,
    /// Whether the language system of `GSUB` lists `rphf`. HarfRust records
    /// the glyph that `rphf` replaces as a repha only then, and not for a
    /// required feature with that tag alone.
    pub(super) repha: bool,
    /// The shaper, which can depend on the scripts of the font.
    pub(super) kind: ScriptKind,
}

impl Plan {
    #[cfg(test)]
    pub(in crate::text) fn new(font: &FontRef<'_>, location: &Location, key: &RunKey<'_>) -> Self {
        let has_gdef_classes = broken_definitions::read(font)
            .and_then(GlyphDefinitions::glyph_classes)
            .is_some();
        let kind = kind(font.gsub().ok(), key);
        let mut repha = false;
        let gsub = font.gsub().ok().map_or_else(Vec::new, |layout| {
            let (mut steps, listed) = plan(layout, location, key, kind, true);
            repha = listed.rphf;
            for step in &mut steps {
                if let Some(lookup) = layout.lookup(step.index) {
                    step.starts = Some(Arc::new(compile_lookup(lookup, true, has_gdef_classes)));
                }
            }
            steps
        });
        let (gpos, has_kern) = font.gpos().ok().map_or_else(
            || (Vec::new(), false),
            |layout| {
                let (mut steps, listed) = plan(layout, location, key, kind, false);
                for step in &mut steps {
                    if let Some(lookup) = layout.lookup(step.index) {
                        let compiled = Arc::new(compile_lookup(lookup, false, has_gdef_classes));
                        if !key.vertical {
                            step.pairs = compiled.pairs.clone();
                        }
                        step.starts = Some(compiled);
                    }
                }
                (steps, listed.kern)
            },
        );
        Self {
            gsub,
            gpos,
            has_kern,
            repha,
            kind,
        }
    }

    pub(in crate::text) fn from_face(
        face: &ShapingFace,
        data: &[u8],
        location: &Location,
        key: &RunKey<'_>,
    ) -> Self {
        let kind = kind(face.gsub(data), key);
        let mut repha = false;
        let gsub = face.gsub(data).map_or_else(Vec::new, |layout| {
            let (mut steps, listed) = plan(layout, location, key, kind, true);
            repha = listed.rphf;
            for step in &mut steps {
                step.starts = face.compiled_gsub(data, step.index);
            }
            steps
        });
        let (gpos, has_kern) = face.gpos(data).map_or_else(
            || (Vec::new(), false),
            |layout| {
                let (mut steps, listed) = plan(layout, location, key, kind, false);
                for step in &mut steps {
                    if let Some(compiled) = face.compiled_gpos(data, step.index) {
                        if !key.vertical {
                            step.pairs = compiled.pairs.clone();
                        }
                        step.starts = Some(compiled);
                    }
                }
                (steps, listed.kern)
            },
        );
        Self {
            gsub,
            gpos,
            has_kern,
            repha,
            kind,
        }
    }
}

/// The shaper of a run, which depends on the script that the font's `GSUB`
/// table has for it.
fn kind(gsub: Option<Layout<'_>>, key: &RunKey<'_>) -> ScriptKind {
    let chosen = gsub.and_then(|layout| select_script(layout, key.script));
    ScriptKind::of(key, chosen.map(|(tag, _)| tag))
}

/// The script of the layout table for the run, or the fallback that the table
/// has for other scripts.
fn select_script(layout: Layout<'_>, script: [u8; 4]) -> Option<([u8; 4], Script<'_>)> {
    let [new, old] = script_tags(script);
    let select = |name: &[u8; 4]| {
        layout
            .scripts()
            .find(|(tag, _)| tag.get() == name)
            .map(|(_, script)| (*name, script))
    };
    select(&new)
        .or_else(|| select(&old))
        .or_else(|| select(b"DFLT"))
        .or_else(|| select(b"dflt"))
        .or_else(|| select(b"latn"))
}

fn plan(
    layout: Layout<'_>,
    location: &Location,
    key: &RunKey<'_>,
    kind: ScriptKind,
    substitution: bool,
) -> (Vec<LookupStep>, Listed) {
    let script = select_script(layout, key.script).map(|(_, script)| script);
    let language = script.and_then(|script| {
        let tag = key
            .language
            .and_then(|language| language_tag(language.as_str()));
        tag.and_then(|tag| {
            script
                .languages()
                .find_map(|(name, sys)| (name.get() == &tag).then_some(sys))
        })
        .or_else(|| script.default_language())
    });
    let variations = layout
        .feature_variations()
        .and_then(|data| active_variations(data, location));
    // The features of the language system, and whether each is the required
    // one. That can also be in the list, and then counts twice, like in
    // HarfRust.
    let mut features = Vec::new();
    if let Some(language) = language {
        features.extend(language.feature_indices().map(|index| (index, false)));
        if let Some(required) = language.required_feature() {
            features.push((required, true));
        }
    }
    let missing_vert = key.vertical
        && substitution
        && !features.iter().any(|&(index, _)| {
            layout
                .feature(index)
                .is_some_and(|(tag, _)| tag.get() == b"vert")
        });
    if missing_vert
        && let Some(index) = (0..layout.feature_count()).find_map(|index| {
            let index = u16::try_from(index).ok()?;
            (layout.feature(index)?.0.get() == b"vert").then_some(index)
        })
    {
        features.push((index, false));
    }
    let mut steps = Vec::new();
    let mut listed = Listed::default();
    for (index, required) in features {
        let Some((tag, feature)) = layout.feature(index) else {
            continue;
        };
        listed.rphf |= substitution && !required && tag.get() == b"rphf";
        let mut stage = stage(*tag.get(), substitution, key, kind);
        if required {
            // A language system always needs this feature, even if the text
            // turns features with the same tag off, and for every glyph. The
            // specification does not say when. Like in HarfRust, it comes
            // first, unless the shaper has a stage for the tag.
            stage = Some((stage.map_or(0, |(stage, _)| stage), 0));
        }
        let Some((stage, forms)) = stage else {
            continue;
        };
        listed.kern |= !substitution && tag.get() == b"kern";
        let syllables = kind == ScriptKind::Universal && (2..=5).contains(&stage) && !required;
        let joiners = if required {
            Joiners::default()
        } else {
            joiners(tag.get(), substitution, kind)
        };
        let alternate = variations.and_then(|data| changed_feature(data, index));
        let mut add = |lookup| {
            if steps.len() < MAX_STEPS {
                steps.push(LookupStep {
                    index: lookup,
                    stage,
                    forms,
                    joiners,
                    syllables,
                    alternates: true,
                    starts: None,
                    pairs: None,
                });
            }
        };
        if let Some(data) = alternate {
            if let Some(count) = u16_at(data, 2) {
                for j in 0..usize::from(count) {
                    if let Some(lookup) = u16_at(data, 4 + j * 2) {
                        add(lookup);
                    }
                }
            }
        } else {
            for lookup in feature.lookup_indices() {
                add(lookup);
            }
        }
        if steps.len() >= MAX_STEPS {
            break;
        }
    }
    // A lookup that several features of a stage share keeps whether it stays
    // in syllables from the one that comes first in this order, like in
    // HarfRust: those that leave joiners to the font, those for some forms,
    // and those that do not stay in syllables, such as a required feature.
    steps.sort_unstable_by_key(|step| {
        (
            step.stage,
            step.index,
            !step.joiners.zwnj,
            !step.joiners.zwj,
            step.forms == 0,
            step.syllables,
        )
    });
    steps.dedup_by(|b, a| {
        if a.stage == b.stage && a.index == b.index {
            a.alternates &= b.alternates && (a.forms == 0) == (b.forms == 0);
            if a.forms == 0 || b.forms == 0 {
                a.forms = 0;
            } else {
                a.forms |= b.forms;
            }
            a.joiners = a.joiners.merge(b.joiners);
            true
        } else {
            false
        }
    });
    (steps, listed)
}

/// What the language system of a layout table lists besides lookups.
#[derive(Clone, Copy, Default)]
struct Listed {
    /// A feature `kern` with a stage, which replaces the `kern` table.
    kern: bool,
    /// A feature `rphf`, see [`Plan::repha`].
    rphf: bool,
}

/// The joiners that a feature of a shaper leaves to the font, as in HarfRust.
/// Its shapers for syllables and for Arabic match zero width joiners in some
/// features, those for Indic and Khmer also zero width non-joiners, and every
/// shaper matches both in `mark` and `mkmk`.
fn joiners(tag: &[u8; 4], substitution: bool, kind: ScriptKind) -> Joiners {
    if !substitution {
        return if matches!(tag, b"mark" | b"mkmk") {
            Joiners::BOTH
        } else {
            Joiners::default()
        };
    }
    let (listed, joiners) = match kind {
        ScriptKind::Joining => (
            matches!(
                tag,
                b"ccmp"
                    | b"locl"
                    | b"isol"
                    | b"fina"
                    | b"fin2"
                    | b"fin3"
                    | b"medi"
                    | b"med2"
                    | b"init"
                    | b"rlig"
                    | b"calt"
                    | b"liga"
                    | b"clig"
                    | b"mset"
            ),
            Joiners::ZWJ,
        ),
        ScriptKind::Indic => (
            matches!(
                tag,
                b"nukt"
                    | b"akhn"
                    | b"rphf"
                    | b"rkrf"
                    | b"pref"
                    | b"blwf"
                    | b"abvf"
                    | b"half"
                    | b"pstf"
                    | b"vatu"
                    | b"cjct"
                    | b"init"
                    | b"pres"
                    | b"abvs"
                    | b"blws"
                    | b"psts"
                    | b"haln"
            ),
            Joiners::BOTH,
        ),
        ScriptKind::Khmer => (
            matches!(
                tag,
                b"pref"
                    | b"blwf"
                    | b"abvf"
                    | b"pstf"
                    | b"cfar"
                    | b"pres"
                    | b"abvs"
                    | b"blws"
                    | b"psts"
            ),
            Joiners::BOTH,
        ),
        ScriptKind::Myanmar => (
            matches!(
                tag,
                b"rphf" | b"pref" | b"blwf" | b"pstf" | b"pres" | b"abvs" | b"blws" | b"psts"
            ),
            Joiners::ZWJ,
        ),
        ScriptKind::Universal => (
            matches!(
                tag,
                b"akhn"
                    | b"rphf"
                    | b"pref"
                    | b"rkrf"
                    | b"abvf"
                    | b"blwf"
                    | b"half"
                    | b"pstf"
                    | b"vatu"
                    | b"cjct"
                    | b"abvs"
                    | b"blws"
                    | b"haln"
                    | b"pres"
                    | b"psts"
            ),
            Joiners::ZWJ,
        ),
        _ => (false, Joiners::default()),
    };
    if listed { joiners } else { Joiners::default() }
}

fn stage(
    tag: [u8; 4],
    substitution: bool,
    key: &RunKey<'_>,
    kind: ScriptKind,
) -> Option<(u8, u16)> {
    if !substitution {
        let common = matches!(&tag, b"abvm" | b"blwm" | b"mark" | b"mkmk");
        return (common
            || (!key.vertical && matches!(&tag, b"kern" | b"curs" | b"dist"))
            || key.numeric.features().any(|name| name == &tag))
        .then_some((0, 0));
    }
    if &tag == b"rvrn" {
        return Some((0, 0));
    }
    if kind == ScriptKind::Khmer && matches!(&tag, b"liga" | b"clig") {
        // The Khmer shaping specification asks for `clig` for correct text.
        // Like HarfRust, it is on in both directions and whatever the text
        // asks for, and `liga` is off.
        return (&tag == b"clig").then_some((11, 0));
    }
    if !key.ligatures && matches!(&tag, b"liga" | b"clig" | b"dlig" | b"hlig") {
        return None;
    }
    match kind {
        ScriptKind::Joining => {
            let form = match &tag {
                b"isol" => (2, Form::Isolated),
                b"fina" | b"fin2" | b"fin3" => (3, Form::Final),
                b"medi" | b"med2" => (4, Form::Medial),
                b"init" => (5, Form::Initial),
                _ => (0, Form::None),
            };
            if form.0 != 0 {
                return Some((form.0, form.1.bit()));
            }
            if matches!(&tag, b"locl" | b"ccmp") {
                return Some((1, 0));
            }
            if &tag == b"rlig" {
                return Some((6, 0));
            }
        }
        ScriptKind::Universal => {
            // The stages of the Universal Shaping Engine. Its specification
            // leaves open when the features of the direction come; like in
            // HarfRust, they come before those of the shaper.
            let form = match &tag {
                b"isol" => Form::Isolated,
                b"init" => Form::Initial,
                b"medi" => Form::Medial,
                b"fina" => Form::Final,
                _ => Form::None,
            };
            if form != Form::None {
                return Some((10, form.bit()));
            }
            match &tag {
                b"ltra" | b"ltrm" if !key.rtl => return Some((1, 0)),
                b"rtla" | b"rtlm" if key.rtl => return Some((1, 0)),
                b"locl" | b"ccmp" | b"nukt" | b"akhn" => return Some((2, 0)),
                b"rphf" => return Some((3, Form::Reph.bit())),
                b"pref" => return Some((4, 0)),
                b"rkrf" | b"abvf" | b"blwf" | b"half" | b"pstf" | b"vatu" | b"cjct" => {
                    return Some((5, 0));
                }
                b"abvs" | b"blws" | b"haln" | b"pres" | b"psts" => return Some((11, 0)),
                _ => {}
            }
        }
        ScriptKind::Indic | ScriptKind::Khmer | ScriptKind::Myanmar => match &tag {
            b"locl" | b"ccmp" | b"nukt" | b"akhn" => return Some((1, 0)),
            b"rphf" => return Some((2, Form::Reph.bit())),
            b"rkrf" => return Some((3, 0)),
            b"pref" => return Some((4, 0)),
            b"blwf" => return Some((5, 0)),
            b"half" => return Some((6, Form::Half.bit())),
            b"abvf" => return Some((7, 0)),
            b"pstf" => return Some((8, 0)),
            b"vatu" | b"cjct" => return Some((9, 0)),
            b"init" | b"pres" | b"abvs" | b"blws" | b"psts" | b"haln" | b"cfar" | b"isol"
            | b"fina" | b"medi" => return Some((10, 0)),
            _ => {}
        },
        ScriptKind::Hangul => {
            let form = match &tag {
                b"ljmo" => Form::JamoL,
                b"vjmo" => Form::JamoV,
                b"tjmo" => Form::JamoT,
                _ => Form::None,
            };
            if form != Form::None {
                return Some((2, form.bit()));
            }
        }
        _ => {}
    }
    let common = matches!(&tag, b"ccmp" | b"locl" | b"rlig" | b"abvm" | b"blwm");
    let directional = if key.vertical {
        &tag == b"vert"
    } else {
        matches!(&tag, b"calt" | b"clig" | b"liga" | b"rclt" | b"dist")
    };
    let direction_alternate = if key.rtl {
        matches!(&tag, b"rtla" | b"rtlm")
    } else {
        matches!(&tag, b"ltra" | b"ltrm")
    };
    (common
        || directional
        || direction_alternate
        || key.numeric.features().any(|name| name == &tag))
    .then_some((
        if matches!(
            kind,
            ScriptKind::Joining
                | ScriptKind::Indic
                | ScriptKind::Universal
                | ScriptKind::Khmer
                | ScriptKind::Myanmar
        ) {
            11
        } else {
            1
        },
        0,
    ))
}

fn script_tags(script: [u8; 4]) -> [[u8; 4]; 2] {
    match &script {
        b"Deva" => [*b"dev2", *b"deva"],
        b"Beng" => [*b"bng2", *b"beng"],
        b"Gujr" => [*b"gjr2", *b"gujr"],
        b"Guru" => [*b"gur2", *b"guru"],
        b"Knda" => [*b"knd2", *b"knda"],
        b"Mlym" => [*b"mlm2", *b"mlym"],
        b"Orya" => [*b"ory2", *b"orya"],
        b"Taml" => [*b"tml2", *b"taml"],
        b"Telu" => [*b"tel2", *b"telu"],
        b"Mymr" => [*b"mym2", *b"mymr"],
        b"Hira" | b"Kana" | b"Hrkt" => [*b"kana"; 2],
        b"Laoo" => [*b"lao "; 2],
        b"Yiii" => [*b"yi  "; 2],
        b"Nkoo" => [*b"nko "; 2],
        b"Vaii" => [*b"vai "; 2],
        b"Zyyy" | b"Zinh" | b"Zzzz" => [*b"DFLT"; 2],
        _ => [script.map(|byte| byte.to_ascii_lowercase()); 2],
    }
}

fn language_tag(language: &str) -> Option<[u8; 4]> {
    let primary = language.split('-').next()?;
    let tag = match primary {
        "ar" => *b"ARA ",
        "az" => *b"AZE ",
        "bg" => *b"BGR ",
        "bn" => *b"BEN ",
        "bo" => *b"TIB ",
        "bs" => *b"BOS ",
        "ca" => *b"CAT ",
        "cs" => *b"CSY ",
        "da" => *b"DAN ",
        "de" => *b"DEU ",
        "dv" => *b"DIV ",
        "el" => *b"ELL ",
        "en" => *b"ENG ",
        "es" => *b"ESP ",
        "fa" => *b"FAR ",
        "fi" => *b"FIN ",
        "fr" => *b"FRA ",
        "gu" => *b"GUJ ",
        "he" | "iw" => *b"IWR ",
        "hi" => *b"HIN ",
        "hr" => *b"HRV ",
        "hu" => *b"HUN ",
        "hy" => *b"HYE ",
        "id" => *b"IND ",
        "it" => *b"ITA ",
        "ja" => *b"JAN ",
        "ka" => *b"KAT ",
        "km" => *b"KHM ",
        "kn" => *b"KAN ",
        "ko" => *b"KOR ",
        "ks" => *b"KSH ",
        "lo" => *b"LAO ",
        "lt" => *b"LTH ",
        "mk" => *b"MKD ",
        "ml" => *b"MAL ",
        "mn" => *b"MNG ",
        "mr" => *b"MAR ",
        "ms" => *b"MLY ",
        "my" => *b"BRM ",
        "ne" => *b"NEP ",
        "nl" => *b"NLD ",
        "no" => *b"NOR ",
        "or" => *b"ORI ",
        "pa" => *b"PAN ",
        "pl" => *b"PLK ",
        "ps" => *b"PAS ",
        "pt" => *b"PTG ",
        "ro" => *b"ROM ",
        "ru" => *b"RUS ",
        "sa" => *b"SAN ",
        "sd" => *b"SND ",
        "si" => *b"SNH ",
        "sk" => *b"SKY ",
        "sr" => *b"SRB ",
        "sv" => *b"SVE ",
        "ta" => *b"TAM ",
        "te" => *b"TEL ",
        "th" => *b"THA ",
        "tr" => *b"TRK ",
        "uk" => *b"UKR ",
        "ur" => *b"URD ",
        "vi" => *b"VIT ",
        "yi" => *b"JII ",
        "zh" if language.contains("-hk") || language.contains("-mo") => *b"ZHH ",
        "zh" if language.contains("-tw") || language.contains("-hant") => *b"ZHT ",
        "zh" => *b"ZHS ",
        _ => {
            let code = <[u8; 3]>::try_from(primary.as_bytes()).ok()?;
            if !code.iter().all(u8::is_ascii_alphabetic) {
                return None;
            }
            let [a, b, c] = code.map(|byte| byte.to_ascii_uppercase());
            [a, b, c, b' ']
        }
    };
    Some(tag)
}

fn active_variations<'a>(data: &'a [u8], location: &Location) -> Option<&'a [u8]> {
    if u32_at(data, 0)? != 0x0001_0000 {
        return None;
    }
    let count = u32_at(data, 4)? as usize;
    let end = data.len().saturating_sub(8) / 8;
    for i in 0..count.min(end).min(256) {
        let offset = 8 + 8 * i;
        let conditions = offset32(data, offset)?;
        let count = usize::from(u16_at(conditions, 0)?);
        if count <= 64
            && (0..count).all(|i| {
                offset32(conditions, 2 + i * 4)
                    .is_some_and(|condition| matches_range(condition, location))
            })
        {
            return offset32(data, offset + 4);
        }
    }
    None
}

fn matches_range(data: &[u8], location: &Location) -> bool {
    let coordinate = || -> Option<_> {
        if u16_at(data, 0)? != 1 {
            return None;
        }
        let axis = usize::from(u16_at(data, 2)?);
        let value = location
            .coords()
            .get(axis)
            .copied()
            .unwrap_or(F2Dot14::ZERO)
            .to_bits();
        Some(value >= i16_at(data, 4)? && value <= i16_at(data, 6)?)
    };
    coordinate().unwrap_or(false)
}

fn changed_feature(data: &[u8], feature: u16) -> Option<&[u8]> {
    if u32_at(data, 0)? != 0x0001_0000 {
        return None;
    }
    let count = usize::from(u16_at(data, 4)?);
    let entries = count.min(data.len().saturating_sub(6) / 6);
    let mut left = 0;
    let mut right = entries;
    while left < right {
        let middle = left + (right - left) / 2;
        let offset = 6 + middle * 6;
        match u16_at(data, offset)?.cmp(&feature) {
            std::cmp::Ordering::Less => left = middle + 1,
            std::cmp::Ordering::Greater => right = middle,
            std::cmp::Ordering::Equal => return offset32(data, offset + 2),
        }
    }
    None
}
