use super::{PdfMerge, first_equal};
use crate::page_export::PageSelection;

#[test]
fn bindings_pass_parts_as_numbers() {
    let sources = [b"one".to_vec(), b"two".to_vec()];
    let merge = |numbers: &[u32]| {
        let merge = PdfMerge::from_numbers(sources.to_vec(), numbers).ok()?;
        Some((merge.sources, merge.parts))
    };
    let [one, two] = sources.clone();
    let pages = vec![
        PageSelection::range(2, 4),
        PageSelection::page(0).rotated(90),
    ];
    let expected = PdfMerge::new().document(one).pages(two, pages);
    assert_eq!(
        merge(&[0, 0, 1, 2, 2, 4, 0, 0, 0, 90]),
        Some((expected.sources, expected.parts))
    );
    assert_eq!(merge(&[0, 0, 1]), None);
    assert_eq!(merge(&[0, 2, 1, 1, 0]), None);
    assert_eq!(merge(&[0, u32::MAX]), None);
}

#[test]
fn equal_files_are_one_source() {
    let sources = [&b"one"[..], b"two", b"three", b"two", b"one"].map(<[u8]>::to_vec);
    assert_eq!(first_equal(&sources), [0, 1, 2, 1, 0]);
}
