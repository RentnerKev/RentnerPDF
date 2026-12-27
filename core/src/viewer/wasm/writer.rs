//! The writer saves edited forms, highlights and comments as a revision of a
//! PDF. An instance opens the complete file and writes it once.

use super::{Document, RUNTIME, Status, clear_missing};
use crate::data::Data;
use crate::viewer::content::{annotations, forms, relay::Relay};

#[derive(Default)]
pub(super) struct Inputs {
    form_font: Option<Data>,
    supplied_fonts: Vec<Data>,
    form_text: Vec<u8>,
    annotations: Vec<u8>,
}

impl Inputs {
    pub(super) fn staged_bytes(&self) -> usize {
        0
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        let Some(input) = runtime.input.take().filter(|input| !input.is_empty()) else {
            return Status::NoInput as u32;
        };
        runtime.open(Document::open_unencrypted(input))
    })
}

// The packaged font, or one that the application supplies for this export.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_form_font(is_supplied: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        if input.is_empty() || runtime.inputs.supplied_fonts.len() >= 64 {
            return Status::Limit as u32;
        }
        if is_supplied == 0 {
            runtime.inputs.form_font = Some(input.into());
        } else {
            match forms::export::supplied_font(input) {
                Ok(font) => runtime.inputs.supplied_fonts.push(font),
                Err(error) => return Status::from(error) as u32,
            }
        }
        Status::Ok as u32
    })
}

// The answers of `rpdf_viewer_shape`.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_form_text() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.inputs.form_text = runtime.input.take().unwrap_or_default();
        Status::Ok as u32
    })
}

// The highlights and comments that `rpdf_viewer_fill` adds.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_annotations() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.inputs.annotations = runtime.input.take().unwrap_or_default();
        Status::Ok as u32
    })
}

// With the status `UnshapedFormText`, the content is what the layout module
// has to shape first.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_fill() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        let mut relay = match Relay::with_answers(&runtime.inputs.form_text) {
            Ok(relay) => relay,
            Err(error) => return Status::from(error) as u32,
        };
        let output = document.revised_pdf(|revision| {
            forms::export::fill(
                document,
                &input,
                runtime.inputs.supplied_fonts.clone(),
                runtime.inputs.form_font.clone(),
                &mut relay,
                revision,
            )?;
            annotations::annotate(document, &runtime.inputs.annotations, revision)
        });
        let requests = relay.into_requests();
        if output.is_ok() && !requests.is_empty() {
            runtime.content = requests;
            return Status::UnshapedFormText as u32;
        }
        runtime.set_content(output)
    })
}
