use super::*;

#[test]
fn a_degenerate_tree_is_built_in_linear_time() {
    // Upstream visits about 4^20 empty nodes for this tree.
    let mut nodes = Vec::new();
    TagTree::new(1, 1 << 20, &mut nodes);
    assert_eq!(nodes.len() as u64, TagTree::node_count(1, 1 << 20));
}

#[test]
fn node_counts_match_the_built_trees() {
    for (width, height) in [(0, 0), (0, 5), (1, 1), (2, 3), (7, 1), (13, 9), (64, 64)] {
        let mut nodes = Vec::new();
        TagTree::new(width, height, &mut nodes);
        assert_eq!(TagTree::node_count(width, height), nodes.len() as u64);
    }
}
