//! The pages of the open document, for the reader and the layout module.

use super::{Document, Error, Frame, RUNTIME, Status, clear_missing, take_missing};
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
