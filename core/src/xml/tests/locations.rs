#![allow(clippy::expect_used, reason = "asserts invariants of XML fixtures")]

use super::super::{Detail, Locations, Node, parse};
use super::limits;

#[test]
fn elements_have_lines_columns_and_paths() {
    let source = concat!(
        "<?xml version=\"1.0\"?>\r\n<r:root xmlns:r=\"urn:r\" xmlns=\"urn:d\">\r\n  <a/>\r<b/>\n\t<c/>\u{1F600}<d/>",
        "<a/><r:a/><a xmlns=\"urn:e\"/><a/></r:root>",
    );
    let document = parse(source, limits(), Detail::Content).expect("valid XML");
    let locations = Locations::new(&document);
    let root = document.root_element().expect("root");
    let found: Vec<_> = std::iter::once(root)
        .chain(root.children().filter(Node::is_element))
        .map(|node| {
            let (line, column) = locations.line_column(node);
            (line, column, locations.path(node))
        })
        .collect();
    assert_eq!(
        found,
        [
            (2, 1, "/r:root[1]".to_owned()),
            (3, 3, "/r:root[1]/a[1]".to_owned()),
            (4, 1, "/r:root[1]/b[1]".to_owned()),
            (5, 2, "/r:root[1]/c[1]".to_owned()),
            (5, 8, "/r:root[1]/d[1]".to_owned()),
            (5, 12, "/r:root[1]/a[2]".to_owned()),
            // Positions count siblings of the same namespace and local name.
            (5, 16, "/r:root[1]/r:a[1]".to_owned()),
            (5, 22, "/r:root[1]/a[1]".to_owned()),
            (5, 40, "/r:root[1]/a[3]".to_owned()),
        ]
    );
}

#[test]
fn finds_an_element_by_its_line_and_column() {
    for source in [
        // The root element at the start, where the document starts too.
        "<a><b/>text\n<!-- c --><c/><b><d/></b></a>",
        "<?xml version=\"1.0\"?><!-- c -->\n<a>\u{1F600}<b/>\r\n<b/>\r<c/></a>\n<!-- d -->",
    ] {
        let document = parse(source, limits(), Detail::Full).expect("valid XML");
        let locations = Locations::new(&document);
        let root = document.root_element().expect("root");
        let mut known = Vec::new();
        for node in document.descendants().filter(Node::is_element) {
            let position = locations.line_column(node);
            assert_eq!(locations.element_at(root, position), Some(node));
            assert_eq!(locations.path_len(node), locations.path(node).len());
            known.push(position);
        }
        for line in 0..8 {
            for column in 0..40 {
                let found = locations.element_at(root, (line, column));
                assert_eq!(found.is_some(), known.contains(&(line, column)));
            }
        }
    }
}

#[test]
fn own_text_joins_text_and_cdata_without_markup() {
    let source = "<a>&lt;&gt;&amp;&apos;&quot;&#65;&#x42;&#x1F600;<!-- note --><?pi data?><![CDATA[<b>&amp;]]>,<b>child</b>tail</a>";
    for detail in [Detail::Content, Detail::Full] {
        let document = parse(source, limits(), detail).expect("valid XML");
        let root = document.root_element().expect("root");
        assert_eq!(root.own_text(), "<>&'\"AB\u{1F600}<b>&amp;,tail");
        let child = root.children().find(Node::is_element).expect("child");
        assert_eq!(child.own_text(), "child");
        assert_eq!(child.qualified_name(), "b");
    }
    let document = parse(
        "<a v=\"x&#10;y\tz\r\nw&#13;\" w='\"q\"'>one\r\ntwo\rthree&#13;<![CDATA[\r\n]]></a>",
        limits(),
        Detail::Content,
    )
    .expect("valid XML");
    let root = document.root_element().expect("root");
    let values: Vec<_> = root
        .attributes()
        .map(|attribute| attribute.value())
        .collect();
    assert_eq!(values, ["x\ny z w\r", "\"q\""]);
    assert_eq!(root.own_text(), "one\ntwo\nthree\r\n");
}
