#![allow(clippy::expect_used, reason = "asserts invariants of XML fixtures")]

mod decoding;
mod errors;
mod locations;
mod names;

use super::error::Syntax;
use super::{Detail, Document, Error, ErrorKind, Limit, Limits, Node};

fn limits() -> Limits {
    Limits {
        nodes: 100,
        elements: 50,
        attributes: 1000,
        depth: 10,
    }
}

fn parse(input: &str, limits: Limits) -> Result<Document<'_>, Error> {
    super::parse(input, limits, Detail::Full)
}

fn read(input: &str) -> Document<'_> {
    parse(input, limits()).expect("valid XML")
}

fn syntax(input: &str) -> Option<(usize, Syntax)> {
    match parse(input, limits()) {
        Err(Error {
            kind: ErrorKind::Syntax(syntax),
            offset,
        }) => Some((offset, syntax)),
        _ => None,
    }
}

#[test]
fn namespace_declarations_resolve_attributes_and_restore_sibling_scopes() {
    let document = read(concat!(
        r#"<s:svg s:label="prefixed" label="bare" xmlns="urn:default" xmlns:s="urn:svg">"#,
        r#"<s:g xmlns:s="urn:inner"/><s:g/><g xmlns=""><g/></g><g/></s:svg>"#,
    ));
    let root = document.root_element().expect("root");
    assert_eq!(root.tag_name().namespace(), Some("urn:svg"));
    assert_eq!(root.attribute(("urn:svg", "label")), Some("prefixed"));
    // A bare lookup prefers the attribute without a namespace and falls
    // back to a prefixed one.
    assert_eq!(root.attribute("label"), Some("bare"));
    let prefixed = read(r#"<svg xmlns:s="urn:svg" s:label="prefixed"/>"#);
    assert_eq!(
        prefixed.root_element().expect("root").attribute("label"),
        Some("prefixed")
    );
    let attributes: Vec<_> = root
        .attributes()
        .map(|attribute| (attribute.namespace(), attribute.value()))
        .collect();
    assert_eq!(attributes, [(Some("urn:svg"), "prefixed"), (None, "bare")]);
    let children: Vec<_> = root
        .children()
        .map(|node| node.tag_name().namespace())
        .collect();
    assert_eq!(
        children,
        [
            Some("urn:inner"),
            Some("urn:svg"),
            None,
            Some("urn:default")
        ],
    );
    assert_eq!(root.children().rev().collect::<Vec<_>>(), {
        let mut forward: Vec<_> = root.children().collect();
        forward.reverse();
        forward
    });
    for (index, node) in document.descendants().enumerate() {
        assert_eq!(node.id().get_usize(), index);
        assert_eq!(document.get_node(node.id()), Some(node));
    }
}

#[test]
fn empty_default_namespace_unbinds_names_until_the_scope_ends() {
    const SVG: &str = "http://www.w3.org/2000/svg";
    let document = read(concat!(
        r#"<svg xmlns="http://www.w3.org/2000/svg">"#,
        r#"<g xmlns="" xml:lang="en"><rect/></g><rect/></svg>"#,
    ));
    let root = document.root_element().expect("root");
    let mut children = root.children();
    let group = children.next().expect("group");
    let unqualified = group.children().next().expect("inner rect");
    let qualified = children.next().expect("outer rect");
    assert_eq!(root.tag_name().namespace(), Some(SVG));
    assert_eq!(group.tag_name().namespace(), None);
    assert_eq!(unqualified.tag_name().namespace(), None);
    assert_eq!(qualified.tag_name().namespace(), Some(SVG));
    assert_eq!(group.attribute((super::XML_NS, "lang")), Some("en"));
    assert!(matches!(
        syntax("<svg xmlns:p=''/>"),
        Some((5, Syntax::EmptyPrefixNamespace(_)))
    ));
    assert!(matches!(
        syntax("<svg xmlns='' xmlns=''/>"),
        Some((14, Syntax::RepeatedNamespace(_)))
    ));
}

#[test]
fn many_namespace_declarations_preserve_aliases_and_shadowing() {
    use std::fmt::Write as _;

    let mut markup = String::from("<svg");
    for index in 0..20 {
        write!(
            &mut markup,
            " xmlns:p{index}='urn:{index}' p{index}:a='{index}'"
        )
        .expect("write fixture");
    }
    let duplicate = format!("{markup} xmlns:alias='urn:19' alias:a='duplicate'/>");
    assert!(matches!(
        syntax(&duplicate),
        Some((_, Syntax::RepeatedAttribute(_)))
    ));
    markup.push_str("><p19:g xmlns:p19='urn:inner'><p19:rect/></p19:g><p19:g/></svg>");
    let document = read(&markup);
    let root = document.root_element().expect("root");
    assert_eq!(root.attribute(("urn:19", "a")), Some("19"));
    let mut nodes = root.children();
    let inner = nodes.next().expect("shadowed group");
    assert_eq!(inner.tag_name().namespace(), Some("urn:inner"));
    assert_eq!(
        inner
            .children()
            .next()
            .expect("rect")
            .tag_name()
            .namespace(),
        Some("urn:inner")
    );
    assert_eq!(
        nodes.next().expect("sibling").tag_name().namespace(),
        Some("urn:19")
    );
}

#[test]
fn values_preserve_order_and_distinguish_references_from_literal_whitespace() {
    let document = read(concat!(
        "<?xml version='1.0'?><?svg-note example?>",
        "<svg a='a\r\nb\tc&#xA;&#13;&amp;'>",
        "x\r\ny<![CDATA[\r\n<z>&]]>&lt;&#x1f642;<!-- gap -->tail</svg>",
    ));
    let root = document.root_element().expect("root");
    assert_eq!(root.attribute("a"), Some("a b c\n\r&"));
    let text: Vec<_> = root
        .children()
        .filter(Node::is_text)
        .filter_map(Node::text)
        .collect();
    assert_eq!(text, ["x\ny\n<z>&<🙂", "tail"]);
    assert_eq!(
        document
            .root()
            .children()
            .find_map(|node| node.pi().map(|pi| pi.target)),
        Some("svg-note"),
    );
}

#[test]
fn scanning_reports_byte_offsets_and_checks_unicode_names_and_values() {
    let document = read("<svg><läbel· a='é\r&amp;\t🙂'>é&#10;🙂</läbel·></svg>");
    let root = document.root_element().expect("root");
    let child = root.children().next().expect("child");
    assert_eq!(child.tag_name().name(), "läbel·");
    assert_eq!(child.attribute("a"), Some("é & 🙂"));
    assert_eq!(child.text(), Some("é\n🙂"));

    for (markup, marker, reason) in [
        ("<svg a='é\u{fffe}'/>", "\u{fffe}", "invalid XML character"),
        ("<svg>é]]>bad\u{1}</svg>", "\u{1}", "invalid XML character"),
        ("<svg>é]]></svg>", "]]>", "unexpected ']]>' in XML text"),
        ("<svg a='é<'/>", "<'", "unexpected '<' in quoted XML value"),
        ("<svg a='é&unknown;'/>", "&", "unknown XML entity"),
    ] {
        let expected = markup.find(marker).expect("marker");
        let error = parse(markup, limits()).expect_err("malformed");
        assert_eq!(error.offset, expected, "{markup}");
        assert_eq!(error.to_string(), format!("{reason} at byte {expected}"));
    }
}

#[test]
fn rejects_malformed_documents_and_enforces_exact_parse_limits() {
    for markup in [
        "<!DOCTYPE svg><svg/>",
        "<svg><g></svg></g>",
        "<svg/><svg/>",
        "<svg>&unknown;</svg>",
        "<svg bad='unclosed/>",
        "<svg><p:g/></svg>",
        "<svg xmlns:p='urn:&#120;' xmlns:q='urn:x' p:a='1' q:a='2'/>",
    ] {
        assert!(
            matches!(
                parse(markup, limits()),
                Err(Error {
                    kind: ErrorKind::Syntax(_) | ErrorKind::Doctype,
                    ..
                })
            ),
            "{markup}"
        );
    }

    let small = || Limits {
        nodes: 3,
        elements: 1,
        attributes: 1,
        depth: 2,
    };
    let limit = |input, limits| match parse(input, limits) {
        Err(Error {
            kind: ErrorKind::Limit(limit),
            ..
        }) => Some(limit),
        _ => None,
    };
    assert!(parse("<svg>a<![CDATA[b]]>c</svg>", small()).is_ok());
    assert_eq!(
        limit("<svg>a<!-- gap -->b</svg>", small()),
        Some(Limit::Nodes)
    );
    // Without comments in the document, their text is one node.
    assert!(super::parse("<svg>a<!-- gap -->b</svg>", small(), Detail::Content).is_ok());
    assert_eq!(limit("<svg><g/></svg>", small()), Some(Limit::Elements));
    assert_eq!(
        limit("<svg a='1' b='2'/>", small()),
        Some(Limit::Attributes)
    );
    // The attribute limit applies before the reader keeps an attribute,
    // namespace declarations included.
    assert_eq!(
        limit("<svg a='1' a='2'/>", small()),
        Some(Limit::Attributes)
    );
    assert_eq!(
        limit("<svg xmlns:p='urn:x' p:a='1'/>", small()),
        Some(Limit::Attributes)
    );
    assert!(matches!(
        parse("<svg><p:g/></svg>", small()),
        Err(Error {
            kind: ErrorKind::Syntax(Syntax::UndeclaredPrefix(_)),
            ..
        })
    ));
    assert_eq!(
        limit(
            "<svg><g><g/></g></svg>",
            Limits {
                depth: 2,
                ..limits()
            }
        ),
        Some(Limit::Depth),
    );
}
