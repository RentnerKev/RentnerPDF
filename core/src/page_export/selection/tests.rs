use super::{PageSelection, Selected, expand};
use crate::error::{Error, ErrorCode};

#[test]
fn ranges_expand_in_the_chosen_order_with_their_rotation() -> Result<(), Error> {
    let selections = [
        PageSelection::page(4).rotated(-90),
        PageSelection::range(0, 2).rotated(450),
    ];
    let pages = expand(&selections, 5, usize::MAX, 0)?;
    let expected =
        [(4, 270), (0, 90), (1, 90), (2, 90)].map(|(page, rotation)| Selected { page, rotation });
    assert_eq!(pages, expected);
    Ok(())
}

#[test]
fn invalid_selections_name_their_entry() {
    let page = PageSelection::page;
    for (selections, path, message) in [
        (vec![], "pages", "at least one page"),
        (vec![page(0), page(3)], "pages[1]", "has 3 pages"),
        (
            vec![PageSelection::range(2, 1)],
            "pages[0]",
            "before its start",
        ),
        (
            vec![page(0).rotated(45)],
            "pages[0]",
            "multiples of 90 degrees",
        ),
        (
            vec![page(1), PageSelection::range(0, 2)],
            "pages[1]",
            "index 1 is selected more than once",
        ),
    ] {
        let error = expand(&selections, 3, usize::MAX, 0).err();
        let error = error.as_ref();
        assert_eq!(
            error.map(Error::code),
            Some(ErrorCode::InvalidPageSelection),
            "{selections:?}"
        );
        assert_eq!(error.and_then(Error::path), Some(path));
        assert!(
            error.is_some_and(|error| error.message().contains(message)),
            "{error:?}"
        );
    }
}

#[test]
fn the_page_limit_applies_to_the_exported_pages() {
    let limited = |selections: &[PageSelection]| expand(selections, 10, 2, 0);
    assert!(limited(&[PageSelection::range(3, 4)]).is_ok());
    assert!(expand(&[PageSelection::range(3, 4)], 10, 2, 1).is_err());
    assert!(
        limited(&[PageSelection::range(3, 5)])
            .is_err_and(|error| error.code() == ErrorCode::LimitExceeded)
    );
}
