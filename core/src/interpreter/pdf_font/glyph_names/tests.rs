use std::collections::BTreeMap;

use super::*;

#[test]
fn the_packed_list_is_current() {
    let hint = "run `bun scripts/pack-glyph-names.ts`";
    let source = include_str!("../../../../assets/glyphs/glyphlist.txt");
    let mut preferred = BTreeMap::new();
    let mut count = 0;
    for (name, value) in source.lines().filter_map(|line| line.split_once(';')) {
        let codes = value.trim_end_matches('*');
        let text: String = codes
            .split(' ')
            .map(|code| char::from_u32(u32::from_str_radix(code, 16).unwrap()).unwrap())
            .collect();
        assert_eq!(get(name), Some(text.as_str()), "{name}: {hint}");
        count += 1;
        let mut characters = text.chars();
        if let (Some(character), None) = (characters.next(), characters.next()) {
            let first = preferred.entry(character).or_insert(name);
            if codes.len() < value.len() {
                *first = name;
            }
        }
    }
    assert_eq!((count, preferred.len()), (4408, 3696));
    let list = GlyphList::shared();
    assert_eq!(list.names.len(), count, "{hint}");
    assert!(list.characters.iter().copied().eq(preferred), "{hint}");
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
