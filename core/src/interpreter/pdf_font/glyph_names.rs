//! Unicode text of glyph names after the Adobe Glyph List, and back.
//!
//! The list is compressed, as it would otherwise be one of the largest parts
//! of the browser viewer. Few PDFs need it.

use std::ops::Range;
use std::sync::OnceLock;

use crate::deflate::inflate_raw;
use crate::hash::FxHashMap;

static PACKED: &[u8] = include_bytes!("../../../assets/glyphs/glyphlist.deflate");

pub(crate) fn get(name: &str) -> Option<&'static str> {
    let list = GlyphList::shared();
    list.texts.get(list.names.get(name)?.clone())
}

pub(crate) fn get_reverse(character: char) -> Option<&'static str> {
    let characters = &GlyphList::shared().characters;
    let index = characters.binary_search_by_key(&character, |&(key, _)| key);
    Some(characters.get(index.ok()?)?.1)
}

#[derive(Default)]
struct GlyphList {
    /// Every name with its part of `texts`.
    names: FxHashMap<&'static str, Range<usize>>,
    texts: String,
    /// The preferred name of every character, in their order.
    characters: Vec<(char, &'static str)>,
}

impl GlyphList {
    fn shared() -> &'static Self {
        static SOURCE: OnceLock<String> = OnceLock::new();
        static LIST: OnceLock<GlyphList> = OnceLock::new();
        LIST.get_or_init(|| Self::parse(SOURCE.get_or_init(unpack)))
    }

    /// Reads the lines that `scripts/pack-glyph-names.ts` describes.
    fn parse(source: &'static str) -> Self {
        let mut list = Self::default();
        list.names.reserve(source.len() / 13);
        let hex = |digits| u32::from_str_radix(digits, 16).unwrap_or_default();
        let mut code = u32::MAX;
        for line in source.lines() {
            let start = list.texts.len();
            let end = line.find([',', ';', ' ']).unwrap_or(line.len());
            let (name, rest) = line.split_at(end);
            if let Some(codes) = rest.strip_prefix(' ') {
                let codes = codes.split(' ').map(hex);
                list.texts.extend(codes.filter_map(char::from_u32));
            } else {
                let is_preferred = rest != ",";
                if is_preferred {
                    code = code.wrapping_add(rest.strip_prefix(';').map_or(1, hex));
                }
                if let Some(character) = char::from_u32(code) {
                    list.texts.push(character);
                    if is_preferred {
                        list.characters.push((character, name));
                    }
                }
            }
            list.names.insert(name, start..list.texts.len());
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
#[allow(clippy::unwrap_used, reason = "the embedded list is valid")]
mod tests;
