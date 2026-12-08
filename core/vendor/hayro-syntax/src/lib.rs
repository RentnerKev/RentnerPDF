//! Typed PDF content operations, object views and image filters for the native Hayro interpreter.
//!
//! The protected letterhead import uses RentnerPDF's own document index, page tree and
//! general-purpose filters. This adapter lets the native interpreter borrow that same document.
//! The remaining Hayro code and its licenses are identified in the third-party notices.

#![deny(missing_docs)]

extern crate alloc;

pub(crate) mod math;
pub(crate) mod sync;

mod data;
pub(crate) mod filter;
pub(crate) mod pdf;
pub(crate) mod trivia;
pub(crate) mod util;

pub mod content;
pub mod metadata;
pub mod object;
pub mod page;
pub mod transform;
pub mod xref;

// We only expose them so hayro-interpret can use them, but they are not intended
// to be used by others
#[doc(hidden)]
pub mod bit_reader;
#[doc(hidden)]
pub mod byte_reader;
#[doc(hidden)]
pub mod reader;

pub use data::PdfData;
pub use filter::*;
pub use pdf::*;
