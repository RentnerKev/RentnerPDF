use super::super::decode::{DecodeError, decode};

fn declared(encoding: &str, text: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"{encoding}\"?><a>{text}</a>")
}

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn swapped(bytes: &[u8]) -> Vec<u8> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|&[first, second]| [second, first])
        .collect()
}

/// Latin-1 bytes of `text`, whose characters are all below U+0100.
fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| u8::try_from(u32::from(character)).unwrap_or(b'?'))
        .collect()
}

#[test]
fn bytes_follow_the_byte_order_mark_or_the_declaration() {
    let utf16 = utf16le(&format!("\u{FEFF}{}", declared("UTF-16", "Käufer €")));
    let cases = [
        "<a>Käufer €</a>".as_bytes().to_vec(),
        "\u{FEFF}<a>Käufer €</a>".as_bytes().to_vec(),
        declared("utf-8", "Käufer €").into_bytes(),
        utf16.clone(),
        swapped(&utf16),
        // UTF-16 without a byte order mark, recognized by `<?`.
        utf16[2..].to_vec(),
        swapped(&utf16[2..]),
        latin1(&declared("windows-1252", "Käufer \u{80}")),
    ];
    for bytes in cases {
        let text = decode(&bytes).ok();
        assert!(
            text.as_deref().is_some_and(
                |text| !text.starts_with('\u{FEFF}') && text.contains("<a>Käufer €</a>")
            ),
            "{text:?}"
        );
    }
    // ISO-8859-1 is windows-1252 in browsers, as are its labels.
    for label in ["ISO-8859-1", "latin1", "US-ASCII"] {
        let bytes = latin1(&declared(label, "Käufer \u{80}"));
        assert!(decode(&bytes).is_ok_and(|text| text.contains("Käufer €")));
    }
    let bytes = latin1(&declared("ISO-8859-15", "\u{A4}"));
    assert!(decode(&bytes).is_ok_and(|text| text.contains("<a>€</a>")));
    let mut koi8 = declared("koi8-r", "").into_bytes();
    koi8.splice(koi8.len() - 4..koi8.len() - 4, [0xF0, 0xD2, 0xC9]);
    assert!(decode(&koi8).is_ok_and(|text| text.contains("<a>При</a>")));
}

#[test]
fn utf16_without_a_byte_order_mark_is_refused_under_any_label() {
    // The labels of UTF-16LE and UTF-16BE in the Encoding Standard.
    for label in [
        "UTF-16",
        "utf-16le",
        "UTF-16BE",
        "ucs-2",
        "unicode",
        "csunicode",
        "iso-10646-ucs-2",
        "unicodefeff",
        "unicodefffe",
    ] {
        // An even and an odd number of bytes.
        for text in ["", "x"] {
            assert_eq!(
                decode(declared(label, text).as_bytes()),
                Err(DecodeError::Utf16WithoutByteOrderMark(label.to_owned())),
                "{label}"
            );
        }
        // The byte order mark decides, whatever the declaration names.
        let bytes = utf16le(&format!("\u{FEFF}{}", declared(label, "Käufer")));
        assert!(
            decode(&bytes).is_ok_and(|text| text.contains("<a>Käufer</a>")),
            "{label}"
        );
    }
    // A label of no encoding is unsupported, whatever it resembles.
    assert_eq!(
        decode(declared("utf16", "").as_bytes()),
        Err(DecodeError::Unsupported("utf16".to_owned()))
    );
}

#[test]
fn a_long_declaration_keeps_its_encoding() {
    let spaces = " ".repeat(4096);
    let xml = format!("<?xml version=\"1.0\"{spaces}encoding=\"windows-1252\"?><a>Käufer</a>");
    assert!(decode(&latin1(&xml)).is_ok_and(|text| text.contains("<a>Käufer</a>")));
}

#[test]
fn unknown_encodings_and_invalid_bytes_are_refused() {
    assert_eq!(
        decode(declared("x-unknown", "").as_bytes()),
        Err(DecodeError::Unsupported("x-unknown".to_owned()))
    );
    assert_eq!(
        decode(declared("Shift_JIS", "").as_bytes()),
        Err(DecodeError::Unsupported("Shift_JIS".to_owned()))
    );
    let error = decode(&latin1("<a>Käufer</a>")).err();
    assert_eq!(error, Some(DecodeError::Invalid("utf-8".to_owned())));
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("The XML is not valid utf-8")
    );
    assert_eq!(
        decode(&latin1(&declared("UTF-8", "ä"))),
        Err(DecodeError::Invalid("UTF-8".to_owned()))
    );
    let error = decode(declared("UTF-16", "").as_bytes()).err();
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("The XML declares UTF-16 but has no byte order mark of it")
    );
    // A lone surrogate and an odd length are no UTF-16.
    let mut lone = utf16le("\u{FEFF}<a>x</a>");
    lone.splice(8..10, 0xD800_u16.to_le_bytes());
    assert_eq!(
        decode(&lone),
        Err(DecodeError::Invalid("utf-16le".to_owned()))
    );
    assert!(decode(&[0xFF, 0xFE, b'<']).is_err());
    // windows-874 has no character for 0xDB.
    let mut thai = declared("windows-874", "").into_bytes();
    thai.insert(thai.len() - 4, 0xDB);
    assert_eq!(
        decode(&thai),
        Err(DecodeError::Invalid("windows-874".to_owned()))
    );
}
