use super::*;

#[test]
fn leaves_keep_structure_order_and_sorted_fallback_after_growing() {
    let mut document = crate::pdf::Document::new();
    let mut page = document.start_page();
    let mut surface = page.surface();
    let mut next = || {
        let id = surface.start_tagged(ContentTag::Other);
        surface.end_tagged();
        id
    };
    let far = ContentKey::Box(u32::MAX);
    let moved = ContentKey::Box(40);
    let mut leaves = Leaves::default();
    let moved_content = next();
    let moved_annotation = next();
    let far_content = next();
    let far_annotation = next();
    leaves.content(moved, moved_content);
    leaves.annotation(moved, moved_annotation);
    leaves.content(far, far_content);
    leaves.annotation(far, far_annotation);
    assert!(leaves.sparse.contains_key(&moved));

    let filler: Vec<_> = (0..11)
        .map(|index| {
            let id = next();
            leaves.content(ContentKey::Box(index), id);
            id
        })
        .collect();
    let later_content = next();
    let later_annotation = next();
    leaves.content(ContentKey::Box(42), later_content);
    leaves.annotation(ContentKey::Box(42), later_annotation);
    assert!(!leaves.sparse.contains_key(&moved));
    assert!(leaves.sparse.contains_key(&far));

    let moved_second_content = next();
    leaves.content(moved, moved_second_content);
    let structure = Structure {
        roots: vec![
            Kid::Annotations(moved),
            Kid::Content(moved),
            Kid::Content(moved),
        ],
        ..Structure::default()
    };
    let actual: Vec<_> = tag_tree(&structure, leaves, None)
        .children
        .into_iter()
        .map(|node| match node {
            Node::Leaf(id) => Some(id),
            Node::Group(_) => None,
        })
        .collect();
    let expected: Vec<_> = [moved_annotation, moved_content, moved_second_content]
        .into_iter()
        .chain(filler)
        .chain([later_content, far_content, later_annotation, far_annotation])
        .map(Some)
        .collect();
    assert_eq!(actual, expected);
}
