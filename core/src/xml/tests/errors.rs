//! The messages and positions of refused documents, as the invoice reader
//! reports them: the conformance cases of the former TypeScript reader.

use super::super::{Detail, Error, ErrorKind, Limits, check_characters, line_column, parse};

const DEFAULTS: Limits = Limits {
    nodes: usize::MAX,
    elements: 1_000_000,
    attributes: 1_000_000,
    depth: 64,
};

fn read(source: &str, limits: Limits) -> Result<(), Error> {
    check_characters(source)?;
    parse(source, limits, Detail::Content).map(|_| ())
}

/// Kind, message, line and column of the refusal of `source`.
fn refusal(source: &str, limits: Limits) -> Option<(&'static str, String, u32, u32)> {
    let error = read(source, limits).err()?;
    let kind = match error.kind {
        ErrorKind::Syntax(_) => "syntax",
        ErrorKind::Doctype => "doctype",
        ErrorKind::Limit(_) => "limit",
    };
    let (line, column) = line_column(source, error.offset);
    Some((kind, error.message(source, &limits), line, column))
}

#[test]
fn malformed_markup_is_refused_with_its_position() {
    let cases: &[(&str, &str, u32, u32)] = &[
        ("", "The document has no root element", 1, 1),
        ("no markup", "Expected the root element", 1, 1),
        ("  x<a/>", "Expected the root element", 1, 3),
        ("<a>", "The element a is not closed", 1, 4),
        ("<a", "The start tag of a is not closed", 1, 3),
        ("<a>\n  </b>", "Expected </a> instead of </b>", 2, 3),
        ("<a><b></a></b>", "Expected </b> instead of </a>", 1, 7),
        ("<a></a", "Expected > to close </a", 1, 7),
        (
            "<a></a >x",
            "Unexpected content after the root element",
            1,
            9,
        ),
        (
            "<a/><b/>",
            "Unexpected content after the root element",
            1,
            5,
        ),
        (
            "<a/></a>",
            "Unexpected content after the root element",
            1,
            5,
        ),
        ("<1a/>", "Expected a name", 1, 2),
        ("<a b=1/>", "Expected the quoted value of b", 1, 6),
        (
            "<a b=\"1\"c=\"2\"/>",
            "Expected white space before an attribute",
            1,
            9,
        ),
        ("<a b/>", "Expected = after the attribute b", 1, 5),
        ("<a b=\"1/>", "The value of b is not closed", 1, 10),
        (
            "<a b=\"<\"/>",
            "An attribute value must not contain <",
            1,
            7,
        ),
        ("<a x=\"1\" x=\"2\"/>", "The attribute x is repeated", 1, 10),
        (
            "<a xmlns:p=\"u\" xmlns:q=\"u\" p:x=\"1\" q:x=\"2\"/>",
            "The attribute q:x is repeated",
            1,
            36,
        ),
        (
            "<a xmlns:p=\"u\" xmlns:p=\"v\"/>",
            "The attribute xmlns:p is repeated",
            1,
            16,
        ),
        ("<p:a/>", "The prefix p is not declared", 1, 1),
        ("<a p:b=\"1\"/>", "The prefix p is not declared", 1, 4),
        (
            "<a xmlns:p=\"\"/>",
            "The prefix p cannot be undeclared",
            1,
            4,
        ),
        (
            "<xmlns:a/>",
            "An element cannot have the prefix xmlns",
            1,
            1,
        ),
        (
            "<a xmlns:xml=\"urn:x\"/>",
            "The prefix xml belongs to the XML namespace only",
            1,
            4,
        ),
        (
            "<a xmlns:xmlns=\"urn:x\"/>",
            "The xmlns namespace cannot be declared",
            1,
            4,
        ),
        (
            "<a>&unknown;</a>",
            "The entity unknown is not declared",
            1,
            4,
        ),
        (
            "<a>&#0;</a>",
            "The reference &#0; is not a character of XML",
            1,
            4,
        ),
        (
            "<a>&#xD800;</a>",
            "The reference &#xD800; is not a character of XML",
            1,
            4,
        ),
        ("<a>&#x+41;</a>", "Expected a reference after &", 1, 4),
        ("<a>& b</a>", "Expected a reference after &", 1, 4),
        ("<a>&amp b;</a>", "Expected a reference after &", 1, 4),
        ("<a b=\"&c\"/>", "Expected a reference after &", 1, 7),
        ("<a>]]></a>", "Text must not contain ]]>", 1, 4),
        (
            "<a><![CDATA[x</a>",
            "The CDATA section is not closed",
            1,
            18,
        ),
        (
            "<a><!-- x -- y --></a>",
            "A comment must not contain --",
            1,
            11,
        ),
        ("<a><!-- x </a>", "The comment is not closed", 1, 15),
        (
            "<a><?pi</a>",
            "The processing instruction is not closed",
            1,
            12,
        ),
        (
            "<a><?pi!x?></a>",
            "Expected white space after the target",
            1,
            8,
        ),
        (
            "<a><!ELEMENT a ANY></a>",
            "Unexpected markup declaration",
            1,
            4,
        ),
        (
            " <?xml version=\"1.0\"?><a/>",
            "The XML declaration must start the document",
            1,
            2,
        ),
        (
            "<?xml version=\"2.0\"?><a/>",
            "The XML declaration is not valid",
            1,
            1,
        ),
        ("<?xml?><a/>", "The XML declaration is not valid", 1, 1),
        (
            "<a>\u{1}</a>",
            "The character U+0001 is not allowed in XML",
            1,
            4,
        ),
        (
            "<a>\u{FFFE}</a>",
            "The character U+FFFE is not allowed in XML",
            1,
            4,
        ),
        (
            "<a b=\"1\u{1}\"/>",
            "The character U+0001 is not allowed in XML",
            1,
            8,
        ),
    ];
    for &(source, message, line, column) in cases {
        assert_eq!(
            (source, refusal(source, DEFAULTS)),
            (source, Some(("syntax", message.to_owned(), line, column)))
        );
    }
}

#[test]
fn document_type_declarations_are_refused() {
    for (source, line, column) in [
        ("<!DOCTYPE a [<!ENTITY b \"c\">]><a>&b;</a>", 1, 1),
        (
            "<?xml version=\"1.0\"?>\n<!DOCTYPE a SYSTEM \"file:///etc/hosts\"><a/>",
            2,
            1,
        ),
        (
            "<!DOCTYPE lolz [<!ENTITY lol \"lol\"><!ENTITY lol2 \"&lol;&lol;&lol;\">]><lolz>&lol2;</lolz>",
            1,
            1,
        ),
        ("<a><!DOCTYPE b></a>", 1, 4),
    ] {
        assert_eq!(
            refusal(source, DEFAULTS),
            Some((
                "doctype",
                "Document type declarations are not allowed".to_owned(),
                line,
                column
            ))
        );
    }
}

#[test]
fn documents_beyond_the_limits_are_refused() {
    let with = |change: fn(&mut Limits)| {
        let mut limits = DEFAULTS;
        change(&mut limits);
        limits
    };
    assert_eq!(
        refusal("<a><b><c><d/></c></b></a>", with(|limits| limits.depth = 3)),
        Some((
            "limit",
            "The elements are nested deeper than 3 levels".to_owned(),
            1,
            10
        ))
    );
    assert!(read("<a><b><c/></b></a>", with(|limits| limits.depth = 3)).is_ok());
    let nested = format!("{}{}", "<a>".repeat(65), "</a>".repeat(65));
    assert_eq!(
        refusal(&nested, DEFAULTS).map(|(_, message, ..)| message),
        Some("The elements are nested deeper than 64 levels".to_owned())
    );
    assert_eq!(
        refusal("<a><b/>\n<c/></a>", with(|limits| limits.elements = 2)),
        Some((
            "limit",
            "The document has more than 2 elements".to_owned(),
            2,
            1
        ))
    );
    assert_eq!(
        refusal(
            "<a x=\"1\"><b y=\"2\" z=\"3\"/></a>",
            with(|limits| limits.attributes = 2)
        ),
        Some((
            "limit",
            "The document has more than 2 attributes".to_owned(),
            1,
            10
        ))
    );
    assert!(
        read(
            "<a xmlns=\"urn:a\" x=\"1\"/>",
            with(|limits| limits.attributes = 2)
        )
        .is_ok()
    );
}

#[test]
fn deep_nesting_needs_no_recursion() {
    let depth = 100_000;
    let source = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    let document = parse(
        &source,
        Limits {
            depth: usize::MAX,
            ..DEFAULTS
        },
        Detail::Content,
    )
    .ok();
    assert_eq!(document.map(|document| document.max_depth()), Some(depth));
}
