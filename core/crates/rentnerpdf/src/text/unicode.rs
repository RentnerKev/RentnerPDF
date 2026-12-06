//! Unicode character properties used by text analysis and font selection.
//! The generated tables use one version of the Unicode Character Database.

use super::analysis::ScriptTag;
use super::bidi::Class;
use super::property::Property;

mod tables;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    Other,
    OtherLetter,
    NonspacingMark,
    OtherMark,
}

impl Category {
    pub(super) fn is_mark(self) -> bool {
        matches!(self, Self::NonspacingMark | Self::OtherMark)
    }
}

#[derive(Clone, Copy)]
pub(super) enum BracketType {
    Open,
    Close,
}

/// A change-point table has a value starting at zero and extending through
/// the scalar before the next change point.
fn range_value<T: Copy>(ranges: &[(u32, T)], c: char) -> T {
    let end = ranges.partition_point(|&(start, _)| start <= c as u32);
    ranges[end - 1].1
}

fn contains(ranges: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    let end = ranges.partition_point(|&(start, _)| start <= c);
    end > 0 && c <= ranges[end - 1].1
}

fn point_value<T: Copy>(points: &[(u32, T)], c: char) -> Option<T> {
    let index = points
        .binary_search_by_key(&(c as u32), |&(point, _)| point)
        .ok()?;
    Some(points[index].1)
}

pub(super) fn script(c: char) -> ScriptTag {
    if c.is_ascii() {
        return if c.is_ascii_alphabetic() {
            *b"Latn"
        } else {
            *b"Zyyy"
        };
    }
    tables::SCRIPTS_VALUES[usize::from(tables::SCRIPTS.get(c))]
}

/// Canonical short name for a four-letter script alias in font fallback rules.
pub(super) fn script_alias(name: &str) -> Option<&'static str> {
    let mut tag = ScriptTag::try_from(name.as_bytes()).ok()?;
    if !tag.iter().all(u8::is_ascii_alphabetic) {
        return None;
    }
    tag.make_ascii_lowercase();
    tag[0].make_ascii_uppercase();
    let index = tables::SCRIPT_ALIASES
        .binary_search_by_key(&tag, |&(alias, _)| alias)
        .ok()?;
    Some(tables::SCRIPT_ALIASES[index].1)
}

pub(super) fn category(c: char) -> Category {
    if c.is_ascii() {
        return Category::Other;
    }
    tables::CATEGORIES_VALUES[usize::from(tables::CATEGORIES.get(c))]
}

pub(super) fn bidi_class(c: char) -> Class {
    tables::BIDI_CLASSES_VALUES[usize::from(tables::BIDI_CLASSES.get(c))]
}

pub(super) fn bracket_type(c: char) -> Option<BracketType> {
    point_value(tables::BRACKET_TYPES, c)
}

pub(super) fn mirroring_glyph(c: char) -> Option<char> {
    point_value(tables::MIRRORING_GLYPHS, c).and_then(char::from_u32)
}

/// These characters, including joiners and variation selectors, never decide
/// which font covers a grapheme.
pub(super) fn is_default_ignorable(c: char) -> bool {
    !c.is_ascii() && contains(tables::DEFAULT_IGNORABLE, c)
}

pub(super) fn is_emoji_modifier(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

pub(super) fn has_emoji_presentation(c: char) -> bool {
    c >= '\u{231A}' && contains(tables::EMOJI_PRESENTATION, c)
}

pub(super) fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

pub(crate) fn is_upright_vertical(c: char) -> bool {
    !c.is_ascii() && range_value(tables::UPRIGHT_VERTICAL, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_script_aliases_and_locale_tags() {
        assert_eq!(script_alias("haNI"), Some("Hani"));
        assert_eq!(script_alias("Qaac"), Some("Copt"));
        assert_eq!(script_alias("qaAI"), Some("Zinh"));
        assert_eq!(script_alias("hans"), Some("Hans"));
        assert_eq!(script_alias("Han"), None);
        assert_eq!(script_alias("abcd"), None);
    }

    #[test]
    fn keeps_bidi_defaults_for_unassigned_characters() {
        assert_eq!(bidi_class('\u{0590}'), Class::R);
        assert_eq!(bidi_class('\u{20CF}'), Class::ET);
        assert_eq!(bidi_class('\u{0378}'), Class::L);
    }

    #[test]
    fn fast_properties_preserve_their_boundaries() {
        assert_eq!(script('a'), *b"Latn");
        assert_eq!(script('7'), *b"Zyyy");
        assert_eq!(script('é'), *b"Latn");
        assert!(category('\u{00aa}') == Category::OtherLetter);
        assert!(category('a') == Category::Other);
        assert!(!is_upright_vertical('a'));
        assert!(is_upright_vertical('界'));
        assert!(!has_emoji_presentation('\u{2319}'));
        assert!(has_emoji_presentation('\u{231a}'));
        assert!(!is_emoji_modifier('\u{1f3fa}'));
        assert!(is_emoji_modifier('\u{1f3fb}'));
        assert!(is_emoji_modifier('\u{1f3ff}'));
        assert!(!is_emoji_modifier('\u{1f400}'));
        assert!(!is_regional_indicator('\u{1f1e5}'));
        assert!(is_regional_indicator('\u{1f1e6}'));
        assert!(is_regional_indicator('\u{1f1ff}'));
        assert!(!is_regional_indicator('\u{1f200}'));
    }
}
