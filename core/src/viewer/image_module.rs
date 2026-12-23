//! The ABI of the image module, which decodes the JBIG2 and JPEG 2000 images
//! of the viewer's reader: one image at a time per instance. The host writes
//! only the returned input range and reads only the output range. The next
//! input request, decoding or a release invalidates the output range.

use std::cell::RefCell;

use crate::interpreter::syntax::object::stream::ImageDecodeParams;
use crate::interpreter::syntax::{ImageFormat, decode_image, pack_image};

/// Raised when the exports or their meaning change.
const ABI_VERSION: u32 = 1;

#[derive(Default)]
struct Runtime {
    input: Vec<u8>,
    output: Vec<u8>,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_images_abi_version() -> u32 {
    ABI_VERSION
}

/// Allocates `len` bytes for the data of an image and the shared
/// dictionaries behind it. Returns their address, or 0 when the memory is
/// not available.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_images_input(len: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        *runtime = Runtime::default();
        let len = len as usize;
        if len == 0 || runtime.input.try_reserve_exact(len).is_err() {
            return 0;
        }
        runtime.input.resize(len, 0);
        runtime.input.as_mut_ptr() as u32
    })
}

/// Decodes the input, whose first `data_len` bytes are the image. The other
/// numbers are those of the reader's import. Returns the length of the
/// output, or 0 for an image that cannot be decoded.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_images_decode(
    format: u32,
    data_len: u32,
    is_indexed: u32,
    components: u32,
    width: u32,
    height: u32,
) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let input = std::mem::take(&mut runtime.input);
        let Some((data, globals)) = input.split_at_checked(data_len as usize) else {
            return 0;
        };
        let format = match format {
            0 => ImageFormat::Jbig2,
            1 => ImageFormat::Jpx,
            _ => return 0,
        };
        let params = ImageDecodeParams {
            is_indexed: is_indexed != 0,
            num_components: u8::try_from(components).ok().filter(|&count| count != 0),
            target_dimension: (width != 0 && height != 0).then_some((width, height)),
            ..ImageDecodeParams::default()
        };
        runtime.output = decode_image(format, data, globals, &params)
            .and_then(pack_image)
            .unwrap_or_default();
        runtime.output.len() as u32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_images_output() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.output.as_ptr() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_images_release() {
    RUNTIME.with_borrow_mut(|runtime| *runtime = Runtime::default());
}
