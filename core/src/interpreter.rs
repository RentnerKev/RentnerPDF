//! RentnerPDF's PDF interpreter: it reads a page of an existing PDF and passes what the page
//! draws to a [`Device`]: paths, clip paths, glyph runs, images, gradients, patterns, soft
//! masks and transparency groups.
//!
//! The native engine redraws letterheads in documents with a standard (PDF/A, PDF/UA) with
//! it, and the viewer shares the same interpretation. It reads through the document index,
//! page tree and stream filters of `pdf`.
//!
//! - [`syntax`]: typed views of the objects, content operators and image filters.
//! - [`font`]: PDF fonts, their embedded font programs and glyphs.
//! - [`color`], [`shading`], [`pattern`]: colour spaces, shadings and patterns.
//!
//! The interpreter, its typed views, its font loader, its CMap parser and its CCITT, JBIG2
//! and JPEG 2000 decoders are adapted from [Hayro](https://github.com/LaurenzV/hayro)
//! (MIT OR Apache-2.0, Copyright (c) The Hayro Authors), see `THIRD_PARTY_NOTICES.md`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
// Pages come from untrusted documents: malformed input must end in an error or a
// lenient result, never in a panic. Tests may unwrap.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod cache;
mod codec;
mod context;
mod convert;
mod device;
mod function;
mod interpret;
mod ocg;
mod paint;
mod pdf_font;
mod x_object;

pub mod color;
pub mod encode;
pub mod font;
pub mod geometry;
pub mod gradient;
pub mod pattern;
pub mod shading;
pub mod syntax;

#[cfg(feature = "viewer")]
pub(crate) use cache::Cache;
pub use cache::CacheKey;
pub use context::*;
pub use device::*;
pub use geometry::TransformExt;
pub use interpret::*;
pub use paint::*;
#[cfg(feature = "viewer")]
pub(crate) use pdf_font::SharedProgramCache;
#[cfg(feature = "viewer")]
pub(crate) use pdf_font::{FormCMap, helvetica_win_ansi_width, is_font_program};
pub use x_object::soft_mask::*;
