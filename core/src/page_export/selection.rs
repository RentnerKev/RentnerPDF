//! Which pages an export contains, in which order and turned how far.

use crate::error::{Error, ErrorCode};
use crate::hash::FxHashSet;

use super::document::Placed;

/// A page or a range of pages of the source document, counted from 0.
///
/// ```
/// use rentnerpdf::PageSelection;
///
/// // The third page turned to the right, then the first two pages.
/// let pages = [PageSelection::page(2).rotated(90), PageSelection::range(0, 1)];
/// assert_ne!(pages[0], PageSelection::page(2));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSelection {
    first: usize,
    last: usize,
    rotation: i32,
}

impl PageSelection {
    /// One page.
    #[must_use]
    pub fn page(index: usize) -> Self {
        Self::range(index, index)
    }

    /// The pages from `first` to `last`, both included.
    #[must_use]
    pub fn range(first: usize, last: usize) -> Self {
        Self {
            first,
            last,
            rotation: 0,
        }
    }

    /// An entry as the bindings pass it, with a rotation from 0 to 270.
    #[cfg(any(test, rentnerpdf_napi, rentnerpdf_wasm))]
    pub(crate) fn from_parts(first: u32, last: u32, rotation: u32) -> Self {
        let rotation = i32::try_from(rotation).unwrap_or(i32::MAX);
        Self::range(first as usize, last as usize).rotated(rotation)
    }

    /// Turns the pages clockwise by `degrees`, a multiple of 90, in addition
    /// to the rotation they have in the source document.
    #[must_use]
    pub fn rotated(mut self, degrees: i32) -> Self {
        self.rotation = degrees;
        self
    }
}

/// One page of the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Selected {
    pub(super) page: usize,
    pub(super) rotation: i32,
}

impl Selected {
    /// The page as one of the source document at `document`.
    pub(super) fn of(self, document: usize) -> Placed {
        let Self { page, rotation } = self;
        Placed {
            document,
            page,
            rotation,
        }
    }
}

/// The pages of `selections` in order. The new file already has `placed` other
/// pages.
///
/// # Errors
///
/// [`ErrorCode::InvalidPageSelection`] for an empty selection, a page the
/// document does not have, a page selected twice, a reversed range or another
/// rotation than a multiple of 90; [`ErrorCode::LimitExceeded`] for more than
/// `max_pages` pages.
pub(super) fn expand(
    selections: &[PageSelection],
    page_count: usize,
    max_pages: usize,
    placed: usize,
) -> Result<Vec<Selected>, Error> {
    let invalid = |message: String| Error::new(ErrorCode::InvalidPageSelection, message);
    if selections.is_empty() {
        return Err(invalid("select at least one page to export".to_owned()).at("pages"));
    }
    let mut pages = Vec::new();
    let mut seen = FxHashSet::default();
    for (position, &selection) in selections.iter().enumerate() {
        let PageSelection {
            first,
            last,
            rotation,
        } = selection;
        let refuse = |message| Err(invalid(message).at(format!("pages[{position}]")));
        if last < first {
            return refuse(format!(
                "the page range ends at index {last}, before its start at index {first}"
            ));
        }
        if last >= page_count {
            let unit = if page_count == 1 { "page" } else { "pages" };
            return refuse(format!(
                "there is no page with index {last}: the document has {page_count} {unit}, and the first one has index 0"
            ));
        }
        if rotation % 90 != 0 {
            return refuse(format!(
                "pages turn by multiples of 90 degrees, not by {rotation}"
            ));
        }
        for page in first..=last {
            if !seen.insert(page) {
                return refuse(format!(
                    "the page with index {page} is selected more than once"
                ));
            }
            if placed + pages.len() >= max_pages {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    format!("the new PDF has more than {max_pages} pages (maxPages)"),
                ));
            }
            pages.push(Selected {
                page,
                rotation: rotation.rem_euclid(360),
            });
        }
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::{PageSelection, Selected, expand};
    use crate::error::{Error, ErrorCode};

    #[test]
    fn ranges_expand_in_the_chosen_order_with_their_rotation() -> Result<(), Error> {
        let selections = [
            PageSelection::page(4).rotated(-90),
            PageSelection::range(0, 2).rotated(450),
        ];
        let pages = expand(&selections, 5, usize::MAX, 0)?;
        let expected = [(4, 270), (0, 90), (1, 90), (2, 90)]
            .map(|(page, rotation)| Selected { page, rotation });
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
}
