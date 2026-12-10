//! RentnerPDF's PDF layer: the object writer, the document reader, the zlib and DEFLATE
//! codec, and the geometry shared by the PDF interpreter and glyph outlines.
//!
//! The engine, its Krilla fork and the vendored Hayro interpreter build on this crate, so a
//! document is read, compressed and measured by one implementation.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod deflate;
// The geometry follows kurbo's vocabulary, which documents these types.
#[allow(missing_docs)]
pub mod geometry;
pub mod syntax;
// The typed writers are named after the PDF keys and operators they write.
#[allow(missing_docs)]
pub mod writer;
