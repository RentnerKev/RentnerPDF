//! PDF syntax, indirect objects and typed writers used by RentnerPDF.
#![deny(
    unused_must_use,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]
#[cfg(test)]
mod tests;

mod chunk;
mod content;
mod real;
mod syntax;

pub(crate) mod integer;

pub mod types;
pub mod writers;

pub use chunk::{Chunk, Pdf};
pub use content::Content;
pub(crate) use syntax::push_escaped_byte;
pub use syntax::{
    Array, Buf, CidStr, Date, Dict, Finish, GlyphStr, Limits, Name, Null, Obj, Primitive, Rect,
    Ref, Settings, Str, Stream, TextStr, Writer,
};
pub use types::Filter;
