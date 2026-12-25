use super::Name;

#[test]
#[allow(clippy::unwrap_used, reason = "the synthetic name table is valid")]
fn prefers_english_language_tags_and_then_platform_english() {
    let mut table = Vec::new();
    let mut strings = Vec::new();
    let mut add_words = |words: &[u16]| {
        table.extend(words.iter().flat_map(|word| word.to_be_bytes()));
    };
    // Header, three name records, language tag count and one language tag.
    add_words(&[1, 3, 48]);
    for (platform, encoding, language, text) in [
        (3, 1, 0x040C, "French"),
        (0, 4, 0x8000, "US English"),
        (1, 0, 0, "English"),
    ] {
        let offset = strings.len();
        if platform == 1 {
            strings.extend_from_slice(text.as_bytes());
        } else {
            strings.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        }
        add_words(&[
            platform,
            encoding,
            language,
            1,
            (strings.len() - offset) as u16,
            offset as u16,
        ]);
    }
    add_words(&[1, 10, strings.len() as u16]);
    table.extend(strings);
    let tag_offset = table.len();
    table.extend("en-US".encode_utf16().flat_map(u16::to_be_bytes));
    let preferred = |data: &[u8]| {
        Name::read(data)
            .unwrap()
            .english_or_first(1)
            .unwrap()
            .to_string()
    };
    assert_eq!(preferred(&table), "US English");
    table.truncate(tag_offset);
    table.extend("de-DE".encode_utf16().flat_map(u16::to_be_bytes));
    assert_eq!(preferred(&table), "English");
}
