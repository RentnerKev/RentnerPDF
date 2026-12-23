//! The reader's side of the image module: JBIG2 and JPEG 2000 images, which
//! few PDFs contain, are decoded there. The host connects the two modules
//! and loads the image module once a page needs it.

use std::cell::RefCell;

use crate::interpreter::syntax::object::stream::{FilterResult, ImageDecodeParams};
use crate::interpreter::syntax::{ImageFormat, unpack_image};

#[link(wasm_import_module = "images")]
unsafe extern "C" {
    /// Decodes the image in two ranges of this memory: its data and the
    /// shared dictionaries of a JBIG2 image. Zeros stand for a missing number
    /// of components or target size. Returns 0 without a decoded image, or
    /// else has passed it to [`rpdf_viewer_image`].
    safe fn decode(
        format: u32,
        data: u32,
        data_len: u32,
        globals: u32,
        globals_len: u32,
        is_indexed: u32,
        components: u32,
        width: u32,
        height: u32,
    ) -> u32;
}

thread_local! {
    // Apart from the runtime, which is in use while a page is drawn.
    static DECODED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

// Called by the host within `decode`. Returns zero for allocation failure,
// or else the range for the output of the image module.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_image(len: u32) -> u32 {
    DECODED.with_borrow_mut(|decoded| {
        let len = len as usize;
        *decoded = Vec::new();
        if len == 0 || decoded.try_reserve_exact(len).is_err() {
            return 0;
        }
        decoded.resize(len, 0);
        decoded.as_mut_ptr() as u32
    })
}

/// Decodes an image of a stream filter in the image module.
pub(crate) fn decode_image(
    format: ImageFormat,
    data: &[u8],
    globals: &[u8],
    params: &ImageDecodeParams,
) -> Option<FilterResult<'static>> {
    let (width, height) = params.target_dimension.unwrap_or_default();
    let is_decoded = decode(
        format as u32,
        data.as_ptr() as u32,
        data.len() as u32,
        globals.as_ptr() as u32,
        globals.len() as u32,
        u32::from(params.is_indexed),
        params.num_components.unwrap_or_default().into(),
        width,
        height,
    );
    let decoded = DECODED.take();
    (is_decoded != 0).then(|| unpack_image(decoded)).flatten()
}
