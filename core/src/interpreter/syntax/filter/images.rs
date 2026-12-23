//! JBIG2 and JPEG 2000 images. In the browser, the viewer's reader has them
//! decoded by a WebAssembly module of its own, so its download does not carry
//! two decoders that few PDFs need.

#[cfg(not(rentnerpdf_host_images))]
use crate::interpreter::syntax::object::stream::{FilterResult, ImageDecodeParams};

/// An image filter whose decoder can be in another WebAssembly module.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ImageFormat {
    Jbig2 = 0,
    Jpx = 1,
}

/// Decodes an image. `globals` are the shared dictionaries of a JBIG2 image.
#[cfg(not(rentnerpdf_host_images))]
pub(crate) fn decode_image(
    format: ImageFormat,
    data: &[u8],
    globals: &[u8],
    params: &ImageDecodeParams,
) -> Option<FilterResult<'static>> {
    match format {
        ImageFormat::Jbig2 => super::jbig2::decode(data, globals, params),
        ImageFormat::Jpx => super::jpx::decode(data, params),
    }
}
#[cfg(rentnerpdf_host_images)]
pub(crate) use crate::viewer::decode_image;

/// Between the modules, an image is one buffer.
#[cfg(any(test, rentnerpdf_host_images, rentnerpdf_viewer_images))]
mod packed;
#[cfg(any(rentnerpdf_host_images, rentnerpdf_viewer_images))]
pub(crate) use packed::*;
