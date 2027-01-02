//! The layout module opens RentnerPDF documents without the PDF reader, and
//! shapes the text of forms for the writer. Both fail for text whose line
//! breaks need a dictionary that the host has not supplied yet.

use super::{RUNTIME, Runtime, Status};
use crate::text::dictionaries;
pub(super) use crate::viewer::LayoutDocument as Document;
use crate::viewer::content::{
    relay,
    shaper::{EngineShaper, unpacked_font},
};
use crate::viewer::{LayoutFonts, layout::MAX_LAYOUT_BUFFERS};

#[derive(Default)]
pub(super) struct Inputs {
    fonts: LayoutFonts,
    assets: Vec<Vec<u8>>,
    bytes: usize,
}

impl Inputs {
    pub(super) fn staged_bytes(&self) -> usize {
        self.bytes
    }
}

impl Runtime {
    fn stage(&mut self, kind: Upload) -> u32 {
        let Some(input) = self.input.take() else {
            return Status::NoInput as u32;
        };
        let Inputs {
            fonts,
            assets,
            bytes,
        } = &mut self.inputs;
        let count = fonts.fonts.len() + fonts.default_fonts.len() + assets.len();
        if count >= MAX_LAYOUT_BUFFERS {
            return Status::Limit as u32;
        }
        if !matches!(kind, Upload::Asset) && input.is_empty() {
            return Status::InvalidLayout as u32;
        }
        *bytes += input.len();
        match kind {
            Upload::Font => fonts.fonts.push(input),
            Upload::DefaultFont => fonts.default_fonts.push(input),
            Upload::Asset => assets.push(input),
        }
        Status::Ok as u32
    }

    /// Script, language and family names, each ended by a zero byte.
    fn stage_fallback(&mut self) -> u32 {
        let Some(input) = self.input.take() else {
            return Status::NoInput as u32;
        };
        let Ok(text) = String::from_utf8(input) else {
            return Status::InvalidLayout as u32;
        };
        let mut names = text.split_terminator('\0').map(str::to_owned);
        let (Some(script), Some(language)) = (names.next(), names.next()) else {
            return Status::InvalidLayout as u32;
        };
        let rules = &mut self.inputs.fonts.fallback;
        if rules.len() >= MAX_LAYOUT_BUFFERS {
            return Status::Limit as u32;
        }
        rules.push(crate::FontFallbackRule {
            script,
            language: (!language.is_empty()).then_some(language),
            families: names.collect(),
        });
        Status::Ok as u32
    }
}

/// What a staged buffer of a layout is.
#[derive(Clone, Copy)]
enum Upload {
    Font,
    DefaultFont,
    Asset,
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_font(is_default: u32) -> u32 {
    let kind = if is_default == 0 {
        Upload::Font
    } else {
        Upload::DefaultFont
    };
    RUNTIME.with_borrow_mut(|runtime| runtime.stage(kind))
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_font_fallback() -> u32 {
    RUNTIME.with_borrow_mut(Runtime::stage_fallback)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_asset() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| runtime.stage(Upload::Asset))
}

/// The scripts whose dictionaries the last document or form needed in vain,
/// one bit per slot, and forgets them.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_take_missing_dictionaries() -> u32 {
    dictionaries::take_missing()
}

/// Takes the input as the dictionary of the script at `slot`.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_dictionary(slot: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        match dictionaries::supply(slot, &input) {
            Some(()) => Status::Ok as u32,
            None => Status::InvalidLayout as u32,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open_layout() -> u32 {
    dictionaries::begin();
    RUNTIME.with_borrow_mut(|runtime| {
        let layout = std::mem::take(&mut runtime.inputs);
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        runtime.open(Document::open_with_fonts(
            input,
            layout.fonts,
            layout.assets,
        ))
    })
}

// The font inside a WOFF2 or WOFF file, for the writer, which takes only
// fonts that are not packed.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_unpack_font() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        runtime.set_content(unpacked_font(input))
    })
}

// Shapes the text of a form for the reader. The input is what its
// `rpdf_viewer_fill` asks for.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_shape() -> u32 {
    dictionaries::begin();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        runtime.set_content(relay::answer(&input, &mut EngineShaper::default()))
    })
}
