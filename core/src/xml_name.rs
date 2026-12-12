//! Characters of XML names without a colon (`NCName`, XML Namespaces 1.0),
//! shared by the SVG tokenizer and the XMP schema checks.

/// `NameStartChar` from XML 1.0 Fifth Edition, excluding ':' in NCNames.
pub(crate) fn is_name_start(ch: char) -> bool {
    ch.is_ascii_alphabetic()
        || ch == '_'
        || matches!(ch as u32,
            0x00C0..=0x00D6 | 0x00D8..=0x00F6 | 0x00F8..=0x02FF
            | 0x0370..=0x037D | 0x037F..=0x1FFF | 0x200C..=0x200D
            | 0x2070..=0x218F | 0x2C00..=0x2FEF | 0x3001..=0xD7FF
            | 0xF900..=0xFDCF | 0xFDF0..=0xFFFD | 0x10000..=0xEFFFF)
}

/// `NameChar` from XML 1.0 Fifth Edition, excluding ':' in NCNames.
pub(crate) fn is_name_char(ch: char) -> bool {
    is_name_start(ch)
        || matches!(ch, '0'..='9' | '-' | '.' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}
