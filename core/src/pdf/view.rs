//! How a reader opens the document: the page, the zoom, the arrangement of the pages, the
//! sidebar and the print dialog.

use crate::pdf::page::PageInfo;
use crate::pdf::writer::writers::{Catalog, Destination};
use crate::pdf::writer::{Dict, Finish, Name, Obj, Ref};

/// The view a reader opens the document with. Nothing is written for what is not set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpeningView {
    /// The index of the page to show.
    pub page: Option<usize>,
    /// The zoom of that page.
    pub zoom: Option<OpeningZoom>,
    /// The value of `PageLayout`.
    pub page_layout: Option<&'static str>,
    /// The value of `PageMode`.
    pub page_mode: Option<&'static str>,
    /// Whether the reader shows its print dialog.
    pub print: bool,
}

/// The zoom of the first page that a reader shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpeningZoom {
    /// The whole page fits the window.
    Page,
    /// The width of the page fits the window.
    PageWidth,
    /// A factor; 1 is 100%.
    Factor(f32),
}

impl OpeningView {
    /// Writes the entries of the catalog. `map` gives the final number of an object.
    pub(crate) fn write(
        &self,
        catalog: &mut Catalog<'_>,
        pages: &[PageInfo],
        map: impl Fn(Ref) -> Ref,
    ) {
        if let Some(layout) = self.page_layout {
            catalog.pair(Name(b"PageLayout"), Name(layout.as_bytes()));
        }
        if let Some(mode) = self.page_mode {
            catalog.pair(Name(b"PageMode"), Name(mode.as_bytes()));
        }
        let destination = (self.page.is_some() || self.zoom.is_some())
            .then(|| pages.get(self.page.unwrap_or(0)))
            .flatten();
        let write_destination = |entry: Obj<'_>, page: &PageInfo| {
            let writer = entry.start::<Destination<'_>>().page(map(page.reference));
            match self.zoom {
                None => writer.zoomed(None),
                Some(OpeningZoom::Factor(zoom)) => writer.zoomed(Some(zoom)),
                Some(OpeningZoom::Page) => writer.fit(),
                Some(OpeningZoom::PageWidth) => writer.fit_width(),
            }
        };
        if self.print {
            // The print dialog comes first: Firefox reads only one action.
            let mut action: Dict<'_> = catalog.insert(Name(b"OpenAction")).dict();
            action.pair(Name(b"S"), Name(b"Named"));
            action.pair(Name(b"N"), Name(b"Print"));
            if let Some(page) = destination {
                let mut next = action.insert(Name(b"Next")).dict();
                next.pair(Name(b"S"), Name(b"GoTo"));
                write_destination(next.insert(Name(b"D")), page);
                next.finish();
            }
            action.finish();
        } else if let Some(page) = destination {
            write_destination(catalog.insert(Name(b"OpenAction")), page);
        }
    }
}
