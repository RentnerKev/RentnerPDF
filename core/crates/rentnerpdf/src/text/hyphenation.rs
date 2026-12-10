//! Hyphenation (CSS `hyphens`) on the paragraph model.
//!
//! After shaping, soft hyphens (U+00AD) become hyphenation points
//! (`manual`, `auto`) or lose their break opportunity (`none`), and `auto`
//! adds the points that the Knuth–Liang patterns ([`patterns`]) find in
//! the words of the paragraph's language, or of the inline run's language
//! for words inside an inline run. A letter with a combining mark
//! (decomposed text) counts as the composed letter. Breaking treats a
//! point like any other opportunity, with the width of the hyphen added to
//! the line.
//!
//! Points on cluster boundaries use the original glyphs. A short Latin word
//! in its own shaping run can also have one discretionary point inside a
//! ligature. Arabic and Hebrew runs also use standalone soft-hyphen
//! clusters between letters at the default font instance, with the
//! original joining forms. A font without a hyphen glyph leaves them as
//! plain break opportunities.

mod options;
mod patterns;

use std::ops::Range;

use harfrust::ShaperFont;
pub(crate) use options::HyphenationRules;
use options::{CharacterLimits, is_word_mark};
use patterns::Language;

use super::StyledTextRun;
use super::analysis::Analysis;

use super::fonts::{FontInstance, FontRegistry};
use super::model::{Cluster, ClusterFlags, Glyph, ShapedParagraph};
use super::style::{Hyphens, ParagraphStyle};

/// U+00AD SOFT HYPHEN. It is also the text of an inserted hyphen: PDF
/// represents a hyphen added at a line break as U+00AD SOFT HYPHEN, so text
/// extraction can join the word.
pub(super) const SOFT_HYPHEN: char = '\u{AD}';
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
/// and looks up the hyphen glyph of every run when there are any. The
/// words of each of `inline_runs` use the run's language.
pub(crate) fn prepare(
    paragraph: &mut ShapedParagraph,
    fonts: &FontRegistry,
    style: &ParagraphStyle,
    inline_runs: &[StyledTextRun<'_>],
    analysis: &Analysis,
    rules: Option<&HyphenationRules>,
) -> Vec<(Range<usize>, usize)> {
    // Text that never wraps has no use for hyphenation points.
    if !analysis.wraps_anywhere() {
        return Vec::new();
    }
    let ShapedParagraph {
        text,
        runs,
        clusters,
        hyphens,
        ..
    } = paragraph;
    let mut points = false;
    let hyphenation = style.wrapping_hyphens();
    if !analysis.ascii && text.contains(SOFT_HYPHEN) {
        for index in 1..clusters.len() {
            if !is_soft_hyphen(text, &clusters[index - 1]) {
                continue;
            }
            match hyphenation {
                Hyphens::None => clusters[index].set_flag(ClusterFlags::BREAK_BEFORE, false),
                Hyphens::Manual | Hyphens::Auto => {
                    let run = &runs[clusters[index - 1].run()];
                    let can_break = clusters[index].break_before();
                    let eligible = if run.is_rtl() {
                        // ICU's baked rules can suppress SHY between Hebrew
                        // letters. A standalone author-supplied SHY is an
                        // explicit opportunity inside such a word (UAX #14 §5.4).
                        let script =
                            run.script == *b"Hebr" || (run.script == *b"Arab" && can_break);
                        script
                            && run.variation.is_default()
                            && is_within_rtl_word(text, clusters, index)
                    } else {
                        can_break
                    };
                    if !eligible || !analysis.wraps_at(clusters[index].text().start) {
                        continue;
                    }
                    clusters[index].set_flag(ClusterFlags::HYPHEN, true);
                    points = true;
                }
            }
        }
    }
    let mut interior = Vec::new();
    // The paragraph decides whether words hyphenate; the `lang` of each
    // inline run picks the patterns for its words, as for shaping.
    let language = |style: &ParagraphStyle| style.language.as_deref().and_then(patterns);
    if hyphenation == Hyphens::Auto
        && (language(style).is_some()
            || inline_runs.iter().any(|run| language(run.style).is_some()))
    {
        let mut run = 0;
        let language_at = |offset: usize| {
            while inline_runs
                .get(run)
                .is_some_and(|inline| inline.end <= offset)
            {
                run += 1;
            }
            language(inline_runs.get(run).map_or(style, |inline| inline.style))
        };
        points |= hyphenate_words(text, clusters, language_at, analysis, rules, &mut interior);
    }
    if !points {
        return interior;
    }

    let mut glyphs: Vec<(FontInstance, Option<Glyph>)> = Vec::new();
    hyphens.clear();
    hyphens.extend(runs.iter().map(|run| {
        if let Some(&(_, glyph)) = glyphs
            .iter()
            .find(|(font, _)| font.id == run.font && font.variation == run.variation)
        {
            return glyph;
        }
        let font = run.instance();
        let glyph = hyphen_character(fonts, &font).map(|(_, glyph)| glyph);
        glyphs.push((font, glyph));
        glyph
    }));
    // Automatic points in right-to-left runs are unsupported. Without a
    // hyphen glyph, a soft hyphen stays a plain opportunity and an automatic
    // point disappears.
    for index in 1..clusters.len() {
        if !clusters[index].is_hyphenation_point() {
            continue;
        }
        let run = clusters[index - 1].run();
        let manual = is_soft_hyphen(text, &clusters[index - 1]);
        if hyphens[run].is_none() || (runs[run].is_rtl() && !manual) {
            clusters[index].set_flag(ClusterFlags::HYPHEN, false);
            if !manual {
                clusters[index].set_flag(ClusterFlags::BREAK_BEFORE, false);
            }
        } else {
            clusters[index].set_flag(ClusterFlags::BREAK_BEFORE, true);
        }
    }
    interior
}

/// Replacing the standalone soft-hyphen cluster must leave a letter on each
/// side in the same shaped run, with no change to the original joining.
fn is_within_rtl_word(text: &str, clusters: &[Cluster], index: usize) -> bool {
    let Some(before) = index.checked_sub(2).and_then(|before| clusters.get(before)) else {
        return false;
    };
    let after = &clusters[index];
    let run = clusters[index - 1].run();
    [before, after].iter().all(|cluster| {
        cluster.run() == run && text[cluster.text()].starts_with(char::is_alphabetic)
    })
}

/// Whether the text of `cluster` is exactly one soft hyphen.
pub(super) fn is_soft_hyphen(text: &str, cluster: &Cluster) -> bool {
    text.get(cluster.text())
        .and_then(|text| text.strip_prefix(SOFT_HYPHEN))
        .is_some_and(str::is_empty)
}

/// The hyphen glyph of a font instance, with its advance per em at that
/// instance. A malformed cmap (format 12 or 13) can map to a glyph id
/// beyond 16 bits, which the PDF writer cannot draw; such a font has no
/// hyphen glyph.
pub(super) fn hyphen_character(fonts: &FontRegistry, font: &FontInstance) -> Option<(char, Glyph)> {
    let face = fonts.face(font.id)?;
    let charmap = face.shaper.charmap();
    let (character, id) = HYPHENS.iter().find_map(|&c| {
        charmap
            .map_unicode(c)
            .filter(|id| id.to_u32() <= u32::from(u16::MAX))
            .map(|id| (c, id))
    })?;
    let advance = if font.variation.is_default() {
        face.shaper.glyph_metrics().h_advance(id)
    } else {
        // In whole font units, as shaping the instance measures it.
        let instance = font.variation.instance(&face.shaper);
        ShaperFont::new(&instance).glyph_h_advance(id) as f32
    };
    Some((
        character,
        Glyph {
            id: id.to_u32(),
            advance: advance / face.units_per_em,
            x_offset: 0.0,
            y_offset: 0.0,
        },
    ))
}

/// Adds automatic points in each letter sequence, with the patterns that
/// `language` gives for its start offset (asked in ascending order); none
/// leaves it whole. A whitespace-delimited word with an authored soft
/// hyphen only breaks at its authored points.
fn hyphenate_words(
    text: &str,
    clusters: &mut [Cluster],
    mut language: impl FnMut(usize) -> Option<Language>,
    analysis: &Analysis,
    rules: Option<&HyphenationRules>,
    interior: &mut Vec<(Range<usize>, usize)>,
) -> bool {
    let exceptions = rules.filter(|rules| rules.has_exceptions());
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

        for part in word_parts(word, exceptions.is_some()) {
            let letters = &word[part.clone()];
            let range = start + part.start..start + part.end;
            let Some(lang) = language(range.start) else {
                continue;
            };
            let limits = CharacterLimits::new(rules, lang);
            let whole = range == (start..offset);
            if let Some(exceptions) = exceptions
                && analysis.is_grapheme_boundary(range.start)
                && analysis.is_grapheme_boundary(range.end)
                && let Some(mut points) = exceptions.points(letters, &limits)
            {
                points.retain(|point| analysis.is_grapheme_boundary(range.start + point));
                added |= mark_points(clusters, analysis, range, whole, &points, interior);
                continue;
            }

            // Keep the existing pattern tokenization, including for words
            // with unattested accent spellings when exceptions are present.
            if exceptions.is_some() && !letters.chars().all(char::is_alphabetic) {
                for part in word_parts(letters, false) {
                    let range = range.start + part.start..range.start + part.end;
                    let points = pattern_points(&text[range.clone()], lang, &limits);
                    added |= mark_points(clusters, analysis, range, false, &points, interior);
                }
            } else {
                let points = pattern_points(letters, lang, &limits);
                added |= mark_points(clusters, analysis, range, whole, &points, interior);
            }
        }
    }
    added
}

/// Letter sequences, optionally including attached accents for lookup. A
/// combining mark that composes with the letter before it (decomposed
/// text) always stays in the sequence.
fn word_parts(word: &str, accents: bool) -> impl Iterator<Item = Range<usize>> {
    let mut start = None;
    let mut previous = ' ';
    word.char_indices()
        .chain([(word.len(), ' ')])
        .filter_map(move |(offset, c)| {
            let attached =
                start.is_some() && ((accents && is_word_mark(c)) || compose(previous, c).is_some());
            previous = c;
            if c.is_alphabetic() || attached {
                start.get_or_insert(offset);
                None
            } else {
                start.take().map(|start| start..offset)
            }
        })
}

/// The pattern points of a letter sequence. The patterns see a letter and
/// a combining mark that composes with it (decomposed text) as the
/// composed letter; its points map back to the original offsets.
fn pattern_points(letters: &str, lang: Language, limits: &CharacterLimits) -> Vec<usize> {
    let points = |letters: &str| {
        if limits.word > 0 && letters.chars().nth(limits.word - 1).is_none() {
            return Vec::new();
        }
        lang.points(letters, limits.before, limits.after)
    };
    if letters.chars().all(char::is_alphabetic) {
        return points(letters);
    }
    let mut composed = String::with_capacity(letters.len());
    // Where each character of `composed` starts, there and in `letters`.
    let mut starts = Vec::new();
    let mut chars = letters.char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        starts.push((composed.len(), offset));
        match chars.peek().and_then(|&(_, mark)| compose(c, mark)) {
            Some(letter) => {
                composed.push(letter);
                chars.next();
            }
            None => composed.push(c),
        }
    }
    points(&composed)
        .into_iter()
        .filter_map(|point| {
            let index = starts.binary_search_by_key(&point, |&(at, _)| at).ok()?;
            Some(starts[index].1)
        })
        .collect()
}

/// The Latin-1 letter that `base` and the combining `mark` compose to in
/// NFC. The patterns spell their letters composed, and those of the
/// bundled languages are all in Latin-1.
fn compose(base: char, mark: char) -> Option<char> {
    const LETTERS: [(char, &str, &str); 7] = [
        ('\u{300}', "AEIOUaeiou", "ÀÈÌÒÙàèìòù"),
        ('\u{301}', "AEIOUYaeiouy", "ÁÉÍÓÚÝáéíóúý"),
        ('\u{302}', "AEIOUaeiou", "ÂÊÎÔÛâêîôû"),
        ('\u{303}', "ANOano", "ÃÑÕãñõ"),
        ('\u{308}', "AEIOUaeiouy", "ÄËÏÖÜäëïöüÿ"),
        ('\u{30A}', "Aa", "Åå"),
        ('\u{327}', "Cc", "Çç"),
    ];
    let (_, bases, letters) = LETTERS.iter().find(|(known, ..)| *known == mark)?;
    let index = bases.chars().position(|known| known == base)?;
    letters.chars().nth(index)
}

/// Marks cluster-boundary points and keeps a lone interior point of a word
/// for discretionary shaping.
fn mark_points(
    clusters: &mut [Cluster],
    analysis: &Analysis,
    range: Range<usize>,
    only_word: bool,
    points: &[usize],
    interior: &mut Vec<(Range<usize>, usize)>,
) -> bool {
    let mut added = false;
    for &point in points {
        let split = range.start + point;
        if !analysis.wraps_at(split) {
            continue;
        }
        let Ok(index) = clusters.binary_search_by_key(&split, |cluster| cluster.text().start)
        else {
            if only_word && points.len() == 1 {
                interior.push((range.clone(), split));
            }
            continue;
        };
        let cluster = &mut clusters[index];
        if index > 0 && !cluster.break_before() {
            cluster.set_flag(ClusterFlags::BREAK_BEFORE, true);
            cluster.set_flag(ClusterFlags::HYPHEN, true);
            added = true;
        }
    }
    added
}
