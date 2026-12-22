#![allow(clippy::expect_used, reason = "asserts invariants of XML fixtures")]

use super::super::{Document, Node, bucket};
use super::read;

/// The local names of the elements below `subtree` that may have one of
/// the names, compared like a caller does.
fn found(subtree: Node<'_, '_>, names: &[&str]) -> Vec<(String, usize)> {
    subtree
        .candidates(&mut names.iter().copied())
        .filter(|node| names.contains(&node.local_name()))
        .map(|node| (node.local_name().to_owned(), node.id().get_usize()))
        .collect()
}

/// The same from a walk over the subtree.
fn walked(subtree: Node<'_, '_>, names: &[&str]) -> Vec<(String, usize)> {
    subtree
        .descendants()
        .filter(|node| node.is_element() && names.contains(&node.local_name()))
        .map(|node| (node.local_name().to_owned(), node.id().get_usize()))
        .collect()
}

fn assert_like_a_walk(document: &Document<'_>, lists: &[&[&str]]) {
    for subtree in document.descendants().filter(Node::is_element) {
        for names in lists {
            assert_eq!(found(subtree, names), walked(subtree, names), "{names:?}");
        }
    }
}

#[test]
fn candidates_are_the_named_elements_of_a_subtree_in_document_order() {
    let document = read(concat!(
        "<r xmlns:p=\"urn:p\"><a><b/>text<p:a><c/></p:a></a><b><a/><!-- a -->",
        "<b><a/></b></b><?a?><c><r/></c></r>",
    ));
    assert_like_a_walk(
        &document,
        &[
            &["a"],
            &["b", "a"],
            &["a", "a"],
            &["r", "c"],
            &["missing"],
            &[],
        ],
    );
}

#[test]
fn names_that_share_a_list_stay_apart() {
    // Names with the same length and the same three characters collide.
    assert_eq!(bucket("aXbYc"), bucket("aZbWc"));
    let document = read("<r><aXbYc/><aZbWc><aXbYc/></aZbWc></r>");
    assert_like_a_walk(&document, &[&["aXbYc"], &["aZbWc"], &["aZbWc", "aXbYc"]]);
    let root = document.root_element().expect("root");
    assert!(root.document_may_have("aXbYc"));
    // The list of a name says that it may be there, not that it is.
    assert!(root.document_may_have("aAbBc"));
    assert!(!root.document_may_have("missing"));
    assert!(!root.document_may_have(""));
}

#[test]
fn a_subtree_search_skips_the_elements_before_and_after_it() {
    let items = "<a><b/><b/></a>".repeat(8);
    let source = format!("<r><b/>{items}<b/></r>");
    let document = read(&source);
    let root = document.root_element().expect("root");
    assert_eq!(found(root, &["b"]).len(), 18);
    for item in root.children().filter(|node| node.local_name() == "a") {
        assert_eq!(found(item, &["b"]), walked(item, &["b"]));
        // An element is in its own subtree.
        assert_eq!(found(item, &["a"]).len(), 1);
    }
}
