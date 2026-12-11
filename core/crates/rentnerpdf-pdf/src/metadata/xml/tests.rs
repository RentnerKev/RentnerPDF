use std::borrow::Cow;

use xmlwriter::{Indent, Options};

use super::{XmlWriter, escape};

#[derive(Clone, Copy, Debug)]
enum Op<'a> {
    Start(&'a str),
    Attribute(&'a str, &'a str),
    Text(&'a str),
    End,
}

fn ours(indent: Option<usize>, declaration: bool, ops: &[Op<'_>]) -> String {
    let mut xml = XmlWriter::new(indent);
    if declaration {
        xml.declaration();
    }
    for op in ops {
        match *op {
            Op::Start(name) => xml.start_element(name),
            Op::Attribute(name, value) => xml.attribute(name, value),
            Op::Text(value) => xml.text(value),
            Op::End => xml.end_element(),
        }
    }
    xml.finish()
}

/// What `xmlwriter` wrote after a caller escaped the values with `pre_escape`,
/// as the XMP and RELAX NG writers did.
fn reference(
    indent: Option<usize>,
    declaration: bool,
    ops: &[Op<'_>],
    pre_escape: fn(&str, bool) -> Cow<'_, str>,
) -> String {
    let mut xml = xmlwriter::XmlWriter::new(Options {
        use_single_quote: false,
        indent: indent.map_or(Indent::None, |spaces| Indent::Spaces(spaces as u8)),
        attributes_indent: Indent::None,
    });
    if declaration {
        xml.write_declaration();
    }
    for op in ops {
        match *op {
            Op::Start(name) => xml.start_element(name),
            Op::Attribute(name, value) => xml.write_attribute(name, &pre_escape(value, true)),
            Op::Text(value) => xml.write_text(&pre_escape(value, false)),
            Op::End => xml.end_element(),
        }
    }
    xml.end_document()
}

/// The escaping of the former RELAX NG writer: `&` and `<`, then `xmlwriter`'s
/// quotes in attribute values.
fn relax_ng_escape(value: &str, _attribute: bool) -> Cow<'_, str> {
    value.replace('&', "&amp;").replace('<', "&lt;").into()
}

const XMP_PACKET: &[Op<'static>] = &[
    Op::Start("x:xmpmeta"),
    Op::Attribute("xmlns:x", "adobe:ns:meta/"),
    Op::Attribute("x:xmptk", "RentnerPDF"),
    Op::Start("rdf:RDF"),
    Op::Attribute("xmlns:rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
    Op::Start("rdf:Description"),
    Op::Attribute("rdf:about", ""),
    Op::Attribute("xmlns:dc", "http://purl.org/dc/elements/1.1/"),
    Op::Attribute("xmlns:ex", "http://example.com/?a=1&b=\"2\""),
    Op::Start("dc:title"),
    Op::Start("rdf:Alt"),
    Op::Start("rdf:li"),
    Op::Attribute("xml:lang", "x-default"),
    Op::Text("Rechnung <2026> & \"Mahnung\" — ü\r\n\tZeile\u{1}"),
    Op::End,
    Op::End,
    Op::End,
    Op::Start("ex:link"),
    Op::Attribute("rdf:resource", "https://example.com/a\tb\nc>d"),
    Op::End,
    Op::Start("ex:struct"),
    Op::Attribute("rdf:parseType", "Resource"),
    Op::Start("ex:field"),
    Op::Text("42"),
    Op::End,
    Op::Start("ex:empty"),
    Op::End,
    // The wrappers stay open for `finish`.
];

const RELAX_NG: &[Op<'static>] = &[
    Op::Start("grammar"),
    Op::Attribute("xmlns", "http://relaxng.org/ns/structure/1.0"),
    Op::Attribute("xmlns:ex", "http://example.com/ex?a=1&b=2"),
    Op::Attribute(
        "datatypeLibrary",
        "http://www.w3.org/2001/XMLSchema-datatypes",
    ),
    Op::Start("start"),
    Op::Start("element"),
    Op::Attribute("name", "rdf:RDF"),
    Op::Start("ref"),
    Op::Attribute("name", "ex.Types.\"Quoted\" & <Tag"),
    Op::End,
    Op::End,
    Op::End,
    Op::Start("define"),
    Op::Attribute("name", "ex"),
    Op::Start("choice"),
    Op::Start("value"),
    Op::Text("A & B < C"),
    Op::End,
    Op::Start("value"),
    Op::Text("plain"),
    Op::End,
    Op::End,
    Op::Start("data"),
    Op::Attribute("type", "string"),
    Op::Start("param"),
    Op::Attribute("name", "pattern"),
    Op::Text(r"-?\d+/[1-9]\d*"),
    Op::End,
    Op::End,
    Op::End,
];

#[test]
fn xmp_packets_match_xmlwriter() {
    for indent in [None, Some(2)] {
        assert_eq!(
            ours(indent, false, XMP_PACKET),
            reference(indent, false, XMP_PACKET, escape),
        );
    }
}

#[test]
fn relax_ng_schemas_match_xmlwriter() {
    assert_eq!(
        ours(None, true, RELAX_NG),
        reference(None, true, RELAX_NG, relax_ng_escape),
    );
}

#[test]
fn relax_ng_now_escapes_like_xmp() {
    // Deliberate differences: the RELAX NG writer now also escapes `>`, the
    // whitespace that attribute normalization would replace, and characters
    // XML does not allow, like the XMP writer always has.
    let ops = [
        Op::Start("value"),
        Op::Attribute("label", "a > b\tc\nd\re\u{1}"),
        Op::Text("x > y\r\u{1}"),
    ];
    assert_eq!(
        ours(None, false, &ops),
        "<value label=\"a &gt; b&#x9;c&#xA;d&#xD;e\u{fffd}\">x &gt; y&#xD;\u{fffd}</value>",
    );
    assert_eq!(
        reference(None, false, &ops, relax_ng_escape),
        "<value label=\"a > b\tc\nd\re\u{1}\">x > y\r\u{1}</value>",
    );
}

#[test]
fn random_documents_match_xmlwriter() {
    const NAMES: [&str; 5] = ["a", "rdf:li", "ex:Field", "dc:title", "x:xmpmeta"];
    const VALUES: [&str; 6] = [
        "",
        "plain",
        "a & b",
        "<tag>",
        "\"quoted\"",
        "line\nbreak\ttab",
    ];

    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as usize
    };
    for _ in 0..500 {
        let mut ops = Vec::new();
        let mut depth = 0;
        let mut can_add_attributes = false;
        for _ in 0..next(40) {
            match next(4) {
                0 => {
                    ops.push(Op::Start(NAMES[next(NAMES.len())]));
                    depth += 1;
                    can_add_attributes = true;
                }
                1 if can_add_attributes => {
                    ops.push(Op::Attribute(
                        NAMES[next(NAMES.len())],
                        VALUES[next(VALUES.len())],
                    ));
                }
                2 if depth > 0 => {
                    ops.push(Op::Text(VALUES[next(VALUES.len())]));
                    can_add_attributes = false;
                }
                3 if depth > 0 => {
                    ops.push(Op::End);
                    depth -= 1;
                    can_add_attributes = false;
                }
                _ => {}
            }
        }
        let declaration = next(2) == 0;
        for indent in [None, Some(2), Some(4)] {
            assert_eq!(
                ours(indent, declaration, &ops),
                reference(indent, declaration, &ops, escape),
                "{ops:?}",
            );
        }
    }
}
