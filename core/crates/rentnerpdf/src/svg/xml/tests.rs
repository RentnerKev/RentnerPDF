#![allow(clippy::expect_used, reason = "asserts invariants of XML fixtures")]

use super::{Document, Error, Limits, Node, parse};

fn limits() -> Limits {
    Limits {
        nodes: 100,
        elements: 50,
        depth: 10,
    }
}

fn read(input: &str) -> Document<'_> {
    parse(input, limits()).expect("valid XML")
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
    assert_eq!(root.attribute("label"), Some("prefixed"));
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
            Some(""),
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
            matches!(parse(markup, limits()), Err(Error::Invalid { .. })),
            "{markup}"
        );
    }

    let small = || Limits {
        nodes: 3,
        elements: 1,
        depth: 2,
    };
    assert!(parse("<svg>a<![CDATA[b]]>c</svg>", small()).is_ok());
    assert!(matches!(
        parse("<svg>a<!-- gap -->b</svg>", small()),
        Err(Error::NodeLimit),
    ));
    assert!(matches!(
        parse("<svg><g/></svg>", small()),
        Err(Error::ElementLimit)
    ));
    assert!(matches!(
        parse("<svg><p:g/></svg>", small()),
        Err(Error::Invalid { .. })
    ));
    assert!(matches!(
        parse(
            "<svg><g><g/></g></svg>",
            Limits {
                depth: 2,
                ..limits()
            }
        ),
        Err(Error::DepthLimit),
    ));
}
