//! Unicode text of glyph names after the Adobe Glyph List, and back.
//!
//! The list is compressed, as it would otherwise be one of the largest parts
//! of the browser viewer. Few PDFs need it.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::OnceLock;

use crate::deflate::inflate_raw;

static PACKED: &[u8] = include_bytes!("../../../assets/glyphs/glyphlist.deflate");

pub(crate) fn get(name: &str) -> Option<&'static str> {
    let list = GlyphList::shared();
    let index = list.names.binary_search_by(|(key, _)| (*key).cmp(name));
    let (_, text) = list.names.get(index.ok()?)?;
    list.texts.get(text.clone())
}

pub(crate) fn get_reverse(character: char) -> Option<&'static str> {
    GlyphList::shared().characters.get(&character).copied()
}

#[derive(Default)]
struct GlyphList {
    /// Every name in byte order with its part of `texts`.
    names: Vec<(&'static str, Range<usize>)>,
    texts: String,
    /// The preferred name of every character.
    characters: BTreeMap<char, &'static str>,
}

impl GlyphList {
    fn shared() -> &'static Self {
        static SOURCE: OnceLock<String> = OnceLock::new();
        static LIST: OnceLock<GlyphList> = OnceLock::new();
        LIST.get_or_init(|| Self::parse(SOURCE.get_or_init(unpack)))
    }

    /// Reads the lines `name;code points`, where `*` ends a preferred name.
    fn parse(source: &'static str) -> Self {
        let mut list = Self::default();
        for (name, value) in source.lines().filter_map(|line| line.split_once(';')) {
            let codes = value.trim_end_matches('*');
            let start = list.texts.len();
            list.texts.extend(
                codes
                    .split(' ')
                    .filter_map(|code| u32::from_str_radix(code, 16).ok())
                    .filter_map(char::from_u32),
            );
            let text = start..list.texts.len();
            let mut characters = list.texts[text.clone()].chars();
            if let (Some(character), None) = (characters.next(), characters.next()) {
                let preferred = list.characters.entry(character).or_insert(name);
                if codes.len() < value.len() {
                    *preferred = name;
                }
            }
            list.names.push((name, text));
        }
        list
    }
}

fn unpack() -> String {
    let mut source = Vec::new();
    let _ = inflate_raw(PACKED, |chunk| {
        source.extend_from_slice(chunk);
        Ok::<(), ()>(())
    });
    String::from_utf8(source).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packed_list_is_current() {
        let source = include_str!("../../../assets/glyphs/glyphlist.txt");
        assert!(
            unpack() == source.replace('\r', ""),
            "run `bun scripts/pack-glyph-names.ts`"
        );
    }

    #[test]
    fn names_are_sorted_and_have_a_text() {
        let list = GlyphList::shared();
        assert_eq!((list.names.len(), list.characters.len()), (4408, 3696));
        assert!(list.names.is_sorted_by(|(a, _), (b, _)| a < b));
        assert!(list.names.iter().all(|(_, text)| !text.is_empty()));
    }

    #[test]
    fn names_and_characters_are_found() {
        assert_eq!(get("A"), Some("A"));
        assert_eq!(get("AE"), Some("\u{00C6}"));
        assert_eq!(get("fi"), Some("\u{FB01}"));
        assert_eq!(get("dalethatafpatah"), Some("\u{05D3}\u{05B2}"));
        assert_eq!(get("zerowidthjoiner"), Some("\u{FEFF}"));
        assert_eq!(get("wonmonospace"), Some("\u{FFE6}"));
        assert_eq!(get(""), None);
        assert_eq!(get("nonexistent_glyph"), None);
        assert_eq!(get_reverse('A'), Some("A"));
        assert_eq!(get_reverse(' '), Some("space"));
        assert_eq!(get_reverse('©'), Some("copyright"));
        assert_eq!(get_reverse('\u{FFE6}'), Some("wonmonospace"));
        assert_eq!(get_reverse('\u{1F600}'), None);
    }
}
