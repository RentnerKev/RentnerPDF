//! Text strings: names, titles and values that people read.

/// Decodes UTF-16, UTF-8 or `PDFDocEncoding`.
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    if let Some(utf16) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (pairs, remainder) = utf16.as_chunks::<2>();
        let units = pairs.iter().map(|&pair| u16::from_be_bytes(pair));
        let mut out: String = char::decode_utf16(units)
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect();
        if !remainder.is_empty() {
            out.push('\u{FFFD}');
        }
        return out;
    }
    if let Some(utf8) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(utf8).into_owned();
    }
    if bytes.iter().all(|&b| (0x20..0x7F).contains(&b))
        && let Ok(ascii) = std::str::from_utf8(bytes)
    {
        return ascii.to_owned();
    }
    const ACCENTS: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const PDF_PUNCTUATION: [char; 31] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž',
    ];
    bytes
        .iter()
        .map(|&byte| match byte {
            0x18..=0x1F => ACCENTS[usize::from(byte - 0x18)],
            0x80..=0x9E => PDF_PUNCTUATION[usize::from(byte - 0x80)],
            0xA0 => '€',
            _ => char::from(byte),
        })
        .collect()
}
