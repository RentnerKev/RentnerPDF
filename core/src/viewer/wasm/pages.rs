//! The pages of the open document, for the reader and the layout module.

use super::{Document, Error, Frame, RUNTIME, Status, clear_missing, take_missing};
use crate::ir::{InitialLayout, InitialSidebar, InitialZoom, ZoomFit};
use crate::viewer::content;

// Returns and clears the first unresolved object number for range retries.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_take_missing() -> u32 {
    take_missing()
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_width(index: u32) -> f64 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .document
            .as_ref()
            .and_then(|document| document.page_size(index as usize))
            .map_or(0.0, |size| size.0)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_height(index: u32) -> f64 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .document
            .as_ref()
            .and_then(|document| document.page_size(index as usize))
            .map_or(0.0, |size| size.1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_count() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        runtime.document.as_ref().map_or(0, |document| {
            u32::try_from(document.page_count()).unwrap_or(u32::MAX)
        })
    })
}

/// How the document asks to be opened, by `part`; 0 stands for what it does
/// not say:
///
/// - 0: the page, counted from 1.
/// - 1: the zoom as a factor, -1 for the whole page and -2 for its width.
/// - 2: the position of the layout in the list of the IR, counted from 1, and
///   negative for one page or spread at a time.
/// - 3: the position of the sidebar in the list of the IR, counted from 1.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_initial_view(part: u32) -> f64 {
    RUNTIME.with_borrow(|runtime| {
        let Some(view) = runtime.document.as_ref().map(Document::initial_view) else {
            return 0.0;
        };
        match part {
            0 => view.page.map_or(0.0, f64::from),
            1 => view.zoom.map_or(0.0, |zoom| match zoom {
                InitialZoom::Factor(factor) => f64::from(factor),
                InitialZoom::Fit(ZoomFit::Page) => -1.0,
                InitialZoom::Fit(ZoomFit::PageWidth) => -2.0,
            }),
            2 => {
                let place = match view.layout {
                    None if view.scroll.is_none() => return 0.0,
                    None | Some(InitialLayout::Single) => 1.0,
                    Some(InitialLayout::Spread) => 2.0,
                    Some(InitialLayout::SpreadAfterCover) => 3.0,
                };
                if view.scroll == Some(false) {
                    -place
                } else {
                    place
                }
            }
            3 => view.sidebar.map_or(0.0, |sidebar| match sidebar {
                InitialSidebar::Outline => 1.0,
                InitialSidebar::Thumbnails => 2.0,
                InitialSidebar::Attachments => 3.0,
                InitialSidebar::None => 4.0,
            }),
            _ => 0.0,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_render(index: u32, scale: f64) -> u32 {
    render(|document| document.render_page(index as usize, scale, None))
}

pub(super) fn render(draw: impl FnOnce(&Document) -> Result<Frame, Error>) -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.frame = None;
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        match draw(document) {
            Ok(frame) => {
                runtime.frame = Some(frame);
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_frame_width() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.frame.as_ref().map_or(0, Frame::width))
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_frame_height() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.frame.as_ref().map_or(0, Frame::height))
}

// The host reads width * height * 4 bytes, then releases the frame.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_frame_ptr() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .frame
            .as_ref()
            .map_or(0, |frame| frame.rgba().as_ptr() as u32)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_release_frame() {
    RUNTIME.with_borrow_mut(|runtime| runtime.frame = None);
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_content(index: u32) -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        runtime.set_content(
            document
                .page_content(index as usize)
                .and_then(content::encode),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_outline() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        runtime.set_content(document.outline_json())
    })
}
