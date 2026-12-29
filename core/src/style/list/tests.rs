use super::*;

fn marker(kind: &str, ordinal: i64) -> String {
    let kind = ListStyleType::parse(kind).expect("a type of CSS");
    match kind.content(ordinal) {
        Some(MarkerContent::Text(text)) => text.to_string(),
        Some(MarkerContent::Symbol(symbol)) => symbol.character().into(),
        None => "no marker".into(),
    }
}

#[test]
fn numbers_are_written_as_in_css() {
    for (kind, ordinal, expected) in [
        ("decimal", 1, "1. "),
        ("decimal", -3, "-3. "),
        ("decimal-leading-zero", 7, "07. "),
        ("decimal-leading-zero", 107, "107. "),
        ("decimal-leading-zero", -7, "-7. "),
        ("lower-alpha", 1, "a. "),
        ("lower-latin", 26, "z. "),
        ("lower-alpha", 27, "aa. "),
        ("upper-alpha", 28, "AB. "),
        ("upper-latin", 703, "AAA. "),
        ("lower-alpha", 0, "0. "),
        ("lower-alpha", -1, "-1. "),
        ("lower-roman", 1994, "mcmxciv. "),
        ("upper-roman", 3999, "MMMCMXCIX. "),
        ("upper-roman", 4000, "4000. "),
        ("lower-roman", 0, "0. "),
        ("decimal", i64::MIN, "-9223372036854775808. "),
        ("lower-alpha", i64::MAX, "crpxnlskvljfhg. "),
    ] {
        assert_eq!(marker(kind, ordinal), expected, "{kind} {ordinal}");
    }
}

#[test]
fn strings_are_shown_as_they_are() {
    assert_eq!(marker("\"– \"", 4), "– ");
    assert_eq!(marker(" '→' ", 4), "→");
    assert_eq!(marker("''", 4), "no marker");
    assert_eq!(marker("none", 4), "no marker");
    assert_eq!(marker("DISC", 4), "•");
    for invalid in [
        "",
        "\"",
        "'a",
        "'a'b'",
        "disc circle",
        "'a\nb'",
        "lower-greek",
    ] {
        assert_eq!(ListStyleType::parse(invalid), None, "{invalid}");
    }
    let long = format!("'{}'", "x".repeat(MAX_STRING_BYTES + 1));
    assert_eq!(ListStyleType::parse(&long), None);
}
