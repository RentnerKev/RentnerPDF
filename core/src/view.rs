//! How a PDF reader opens the document (`initialView`): its checks and its
//! names in the PDF.

use crate::error::{Error, ErrorCode};
use crate::ir::{InitialLayout, InitialSidebar, InitialView, InitialZoom, ZoomFit};
use crate::pdf::configure::PdfVersion;
use crate::pdf::view::{OpeningView, OpeningZoom};

/// Checks that the page to open exists.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] at `initialView.page` for a page that is
/// not in the document.
pub(crate) fn check_page(view: &InitialView, page_count: usize) -> Result<(), Error> {
    let Some(page) = view.page else {
        return Ok(());
    };
    if usize::try_from(page).is_ok_and(|page| (1..=page_count).contains(&page)) {
        return Ok(());
    }
    let pages = match page_count {
        1 => "1 page".to_owned(),
        count => format!("{count} pages"),
    };
    Err(Error::new(
        ErrorCode::InvalidDocument,
        format!("the document cannot open at page {page}: it has {pages}, counted from 1"),
    )
    .at("initialView.page"))
}

/// The view as the PDF output writes it. Before PDF 1.5, readers know no
/// single spreads, so they scroll, and before PDF 1.6 no list of attachments.
pub(crate) fn opening(view: &InitialView, version: PdfVersion) -> OpeningView {
    let has_single_spreads = version >= PdfVersion::Pdf15;
    let scrolls = view.scroll.unwrap_or(true);
    let layout = match view.layout {
        None if view.scroll.is_none() => None,
        None | Some(InitialLayout::Single) => {
            Some(if scrolls { "OneColumn" } else { "SinglePage" })
        }
        Some(InitialLayout::Spread) => Some(if scrolls || !has_single_spreads {
            "TwoColumnLeft"
        } else {
            "TwoPageLeft"
        }),
        Some(InitialLayout::SpreadAfterCover) => Some(if scrolls || !has_single_spreads {
            "TwoColumnRight"
        } else {
            "TwoPageRight"
        }),
    };
    OpeningView {
        page: view
            .page
            .and_then(|page| usize::try_from(page).ok())
            .and_then(|page| page.checked_sub(1)),
        zoom: view.zoom.map(|zoom| match zoom {
            InitialZoom::Fit(ZoomFit::Page) => OpeningZoom::Page,
            InitialZoom::Fit(ZoomFit::PageWidth) => OpeningZoom::PageWidth,
            InitialZoom::Factor(factor) => OpeningZoom::Factor(factor),
        }),
        page_layout: layout,
        page_mode: view.sidebar.and_then(|sidebar| match sidebar {
            InitialSidebar::Outline => Some("UseOutlines"),
            InitialSidebar::Thumbnails => Some("UseThumbs"),
            InitialSidebar::Attachments if version < PdfVersion::Pdf16 => None,
            InitialSidebar::Attachments => Some("UseAttachments"),
            InitialSidebar::None => Some("UseNone"),
        }),
        print: view.print == Some(true),
    }
}
