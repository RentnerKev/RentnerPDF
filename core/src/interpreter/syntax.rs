//! Typed views of PDF objects, content operators and image filters for the interpreter.
//!
//! They read through RentnerPDF's own document index, page tree and general-purpose
//! filters, the same ones the letterhead import uses.

pub(crate) mod bytes;
mod data;
pub(crate) mod filter;
pub(crate) mod pdf;
pub(crate) mod trivia;

pub mod content;
pub mod object;
pub mod page;
pub mod transform;
pub mod xref;

// Exposed for the interpreter, not for other users.
#[doc(hidden)]
pub mod bit_reader;
#[doc(hidden)]
pub mod byte_reader;
#[doc(hidden)]
pub mod reader;

pub use data::PdfData;
pub use filter::*;
pub use pdf::*;
