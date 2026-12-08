//! PDF syntax, indirect objects and typed writers used by RentnerPDF.
#![forbid(unsafe_code)]

mod chunk;
mod content;
mod syntax;

pub mod types;
pub mod writers;

pub use chunk::{Chunk, Pdf};
pub use content::Content;
pub use syntax::{
    Array, Buf, Date, Dict, Finish, Limits, Name, Null, Obj, Primitive, Rect, Ref, Settings, Str,
    Stream, TextStr, Writer,
};
pub use types::Filter;
