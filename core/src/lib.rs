//! RentnerPDF engine core.
//!
//! The engine turns a document description (the [IR](ir) as JSON, or the
//! React path's [markup]) and the asset buffers it references (images) into
//! PDF bytes: decode and validate, read
//! image headers, style (`className` with Tailwind semantics and typed
//! `style`), lay out into a display list, write the PDF.
//! The Node-API and WebAssembly bindings adapt this API.
// Unsafe operations are confined to the modules of `bindings` that allow
// them. Two more modules only export unmangled WebAssembly functions.
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(
    any(
        rentnerpdf_layout_viewer,
        rentnerpdf_host_images,
        rentnerpdf_viewer_images,
        rentnerpdf_viewer_security
    ),
    allow(
        dead_code,
        reason = "each module of the browser viewer omits paths that the others need"
    )
)]

#[forbid(unsafe_code)]
mod assets;
#[forbid(unsafe_code)]
mod attachments;
#[cfg(any(test, rentnerpdf_napi, rentnerpdf_wasm))]
mod bindings;
#[forbid(unsafe_code)]
mod brotli;
#[forbid(unsafe_code)]
mod buffers;
#[forbid(unsafe_code)]
mod cancel;
#[forbid(unsafe_code)]
mod channel;
#[forbid(unsafe_code)]
mod crypto;
#[forbid(unsafe_code)]
mod data;
#[forbid(unsafe_code)]
mod decode;
#[forbid(unsafe_code)]
pub mod deflate;
#[forbid(unsafe_code)]
mod diagnostic;
#[forbid(unsafe_code)]
mod display;
#[forbid(unsafe_code)]
mod embedded_invoice;
#[forbid(unsafe_code)]
mod encryption;
#[forbid(unsafe_code)]
mod engine;
#[forbid(unsafe_code)]
mod error;
#[forbid(unsafe_code)]
mod flags;
#[forbid(unsafe_code)]
pub mod fonts;
#[forbid(unsafe_code)]
mod forms;
#[forbid(unsafe_code)]
pub mod geometry;

mod hash;
#[cfg(any(
    not(target_arch = "wasm32"),
    feature = "viewer",
    feature = "letterhead-redraw"
))]
pub mod interpreter;
pub mod invoice;
#[forbid(unsafe_code)]
pub mod ir;
#[forbid(unsafe_code)]
mod layout;
#[forbid(unsafe_code)]
mod limits;
#[forbid(unsafe_code)]
pub mod markup;
#[forbid(unsafe_code)]
mod math;
#[forbid(unsafe_code)]
mod metadata;
#[forbid(unsafe_code)]
mod navigation;

mod notes;
#[forbid(unsafe_code)]
mod number;
#[forbid(unsafe_code)]
mod output;
#[forbid(unsafe_code)]
mod page_export;
#[forbid(unsafe_code)]
mod parallel;
pub mod pdf;
#[cfg(feature = "live-preview")]
#[forbid(unsafe_code)]
pub mod preview;
#[forbid(unsafe_code)]
mod progress;
#[forbid(unsafe_code)]
mod shadow;
#[forbid(unsafe_code)]
mod standard;
#[forbid(unsafe_code)]
mod style;
#[forbid(unsafe_code)]
mod svg;
#[forbid(unsafe_code)]
mod table;
#[forbid(unsafe_code)]
mod tagging;
#[cfg(test)]
#[forbid(unsafe_code)]
mod test_support;
#[forbid(unsafe_code)]
pub mod text;
#[cfg(feature = "typescript")]
#[doc(hidden)]
#[forbid(unsafe_code)]
pub mod typescript;
#[forbid(unsafe_code)]
mod view;
#[cfg(feature = "viewer")]
pub mod viewer;
#[forbid(unsafe_code)]
mod warning;
#[cfg(not(target_arch = "wasm32"))]
#[forbid(unsafe_code)]
mod workers;
#[forbid(unsafe_code)]
mod xml;
#[forbid(unsafe_code)]
mod xml_name;

pub use cancel::CancelToken;
pub use diagnostic::{ImageDiagnostic, ImageEmbedding, WrapDiagnostic, WrapReason};
pub use embedded_invoice::{InvoiceFile, InvoiceSearch};
pub use encryption::{PdfEncryption, Permissions};
pub use engine::{
    CacheOptions, Engine, EngineOptions, EngineStats, FontSet, InputFormat, RenderInput,
    RenderOutput, Threads,
};
pub use error::{Error, ErrorCode};
pub use limits::Limits;
pub use page_export::{PageExport, PageSelection, PdfMerge};
pub use progress::{ProgressSink, RenderProgress, RenderStage};
pub use style::{DEFAULT_THEME_SCOPE, ThemeOptions, ThemeStylesheet};
pub use text::FontFallbackRule;
pub use warning::{Warning, WarningCode};

/// Returns the version of the engine crate.
///
/// ```
/// assert_eq!(rentnerpdf::engine_version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub fn engine_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
