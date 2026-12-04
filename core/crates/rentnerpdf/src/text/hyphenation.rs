//! Hyphenation (CSS `hyphens`) on the paragraph model.
//!
//! After shaping, soft hyphens (U+00AD) become hyphenation points
//! (`manual`, `auto`) or lose their break opportunity (`none`), and `auto`
//! adds the points that the Knuth–Liang patterns ([`patterns`]) find in
//! the words of the paragraph's language. Breaking treats a point like any other
//! opportunity, with the width of the hyphen added to the line.
//!
//! Points on cluster boundaries use the original glyphs. A short Latin word
//! in its own shaping run can also have one discretionary point inside a
//! ligature. Right-to-left runs and fonts without a hyphen glyph get no
//! hyphen; their soft hyphens stay plain break opportunities.

mod patterns;

use patterns::Language;

use super::fonts::{FontId, FontRegistry};
use super::model::{Cluster, Glyph, ShapedParagraph};
use super::style::{Hyphens, ParagraphStyle};

const SOFT_HYPHEN: &str = "\u{AD}";
/// The shortest word hyphenated automatically, in characters: the value
/// browsers pick for CSS `hyphenate-limit-chars: auto`.
const MIN_WORD: usize = 5;
/// The fewest characters before and after a hyphenation point; some
/// languages ask for more after it (English and Portuguese: three).
const MIN_SIDE: usize = 2;
/// The hyphen glyph comes from the first character the font maps.
const HYPHENS: [char; 2] = ['\u{2010}', '-'];

/// The languages with embedded patterns, for messages.
#[cfg(not(feature = "hyphenation-dutch"))]
pub(crate) const LANGUAGES: &str = "de, en, es, fr, it";
#[cfg(feature = "hyphenation-dutch")]
pub(crate) const LANGUAGES: &str = "de, en, es, fr, it, nl";

/// The patterns for a BCP 47 language tag, chosen by its primary language
/// subtag: `de-CH` and `de-1996` use German, `en-GB` the (American) English
/// patterns, the only English ones embedded.
pub(crate) fn patterns(tag: &str) -> Option<Language> {
    let primary = tag.split(['-', '_']).next()?;
    let code: [u8; 2] = primary.as_bytes().try_into().ok()?;
    Language::from_code(code.map(|byte| byte.to_ascii_lowercase()))
}

/// Marks the hyphenation points of a shaped paragraph for `style.hyphens`
/// and looks up the hyphen glyph of every run when there are any.
pub(crate) fn prepare(
    paragraph: &mut ShapedParagraph,
    fonts: &FontRegistry,
    style: &ParagraphStyle,
) -> Vec<(std::ops::Range<usize>, usize)> {
    let ShapedParagraph {
        text,
        runs,
        clusters,
        hyphens,
        ..
    } = paragraph;
    let mut points = false;
    for index in 1..clusters.len() {
        if !clusters[index].break_before || !is_soft_hyphen(text, &clusters[index - 1]) {
            continue;
        }
        match style.hyphens {
            Hyphens::None => clusters[index].break_before = false,
            Hyphens::Manual | Hyphens::Auto => {
                clusters[index].hyphen = true;
                points = true;
            }
        }
    }
    let mut interior = Vec::new();
    if style.hyphens == Hyphens::Auto
        && let Some(lang) = style.language.as_deref().and_then(patterns)
    {
        points |= hyphenate_words(text, clusters, lang, &mut interior);
    }
    if !points {
        return interior;
    }

    let mut glyphs: Vec<(FontId, Option<Glyph>)> = Vec::new();
    hyphens.clear();
    hyphens.extend(runs.iter().map(|run| {
        if run.is_rtl() {
            return None;
        }
        if let Some(&(_, glyph)) = glyphs.iter().find(|(font, _)| *font == run.font) {
            return glyph;
        }
        let glyph = hyphen_glyph(fonts, run.font);
        glyphs.push((run.font, glyph));
        glyph
    }));
    // Without a hyphen glyph, a soft hyphen stays a plain opportunity and an
    // automatic point disappears.
    for index in 1..clusters.len() {
        if clusters[index].hyphen && hyphens[clusters[index - 1].run].is_none() {
            clusters[index].hyphen = false;
            if !is_soft_hyphen(text, &clusters[index - 1]) {
                clusters[index].break_before = false;
            }
        }
    }
    interior
}

fn is_soft_hyphen(text: &str, cluster: &Cluster) -> bool {
    text.get(cluster.text.clone()) == Some(SOFT_HYPHEN)
}

/// The hyphen glyph of a font, with its advance per em.
pub(super) fn hyphen_character(fonts: &FontRegistry, font: FontId) -> Option<(char, Glyph)> {
    let face = fonts.face(font)?;
    let charmap = face.shaper.charmap();
    let (character, id) = HYPHENS
        .iter()
        .find_map(|&c| charmap.map_unicode(c).map(|id| (c, id)))?;
    Some((
        character,
        Glyph {
            id: id.to_u32(),
            advance: face.shaper.glyph_metrics().h_advance(id) / face.units_per_em,
            x_offset: 0.0,
            y_offset: 0.0,
        },
    ))
}

fn hyphen_glyph(fonts: &FontRegistry, font: FontId) -> Option<Glyph> {
    hyphen_character(fonts, font).map(|(_, glyph)| glyph)
}

/// Adds the pattern hyphenation points of every word: the letters between
/// white space, split at other characters (`E-Mail`, `l'information`). A
/// word with a soft hyphen breaks only there (CSS Text 3, `hyphens: auto`).
fn hyphenate_words(
    text: &str,
    clusters: &mut [Cluster],
    lang: Language,
    interior: &mut Vec<(std::ops::Range<usize>, usize)>,
) -> bool {
    let mut added = false;
    let mut word_start = None;
    for (offset, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if !c.is_whitespace() {
            word_start.get_or_insert(offset);
            continue;
        }
        let Some(start) = word_start.take() else {
            continue;
        };
        let word = &text[start..offset];
        if word.contains(SOFT_HYPHEN) {
            continue;
        }
        let mut letters_start = None;
        for (index, c) in word.char_indices().chain([(word.len(), ' ')]) {
            if c.is_alphabetic() {
                letters_start.get_or_insert(index);
            } else if let Some(letters) = letters_start.take() {
                let part = start + letters..start + index;
                let only_word = part == (start..offset);
                added |= hyphenate(text, clusters, lang, part, only_word, interior);
            }
        }
    }
    added
}

/// Marks cluster-boundary points and keeps a lone interior point of a word
/// for discretionary shaping.
fn hyphenate(
    text: &str,
    clusters: &mut [Cluster],
    lang: Language,
    range: std::ops::Range<usize>,
    only_word: bool,
    interior: &mut Vec<(std::ops::Range<usize>, usize)>,
) -> bool {
    let letters = &text[range.clone()];
    if letters.chars().nth(MIN_WORD - 1).is_none() {
        return false;
    }
    let mut added = false;
    let points = lang.points(letters, lang.left.max(MIN_SIDE), lang.right.max(MIN_SIDE));
    for &point in &points {
        let split = range.start + point;
        let Ok(index) = clusters.binary_search_by_key(&split, |cluster| cluster.text.start) else {
            if only_word && points.len() == 1 {
                interior.push((range.clone(), split));
            }
            continue;
        };
        let cluster = &mut clusters[index];
        if index > 0 && !cluster.break_before {
            cluster.break_before = true;
            cluster.hyphen = true;
            added = true;
        }
    }
    added
}
