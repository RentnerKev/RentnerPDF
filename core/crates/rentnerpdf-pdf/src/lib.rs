//! RentnerPDF's PDF layer: the object writer, the document reader, the zlib and DEFLATE
//! codec, the geometry shared by the PDF interpreter and glyph outlines, and the high-level
//! PDF output (documents, pages and drawing) that the engine writes its files with.
//!
//! The engine and the PDF interpreter (`rentnerpdf-interpret`) build on this crate, so a
//! document is read, compressed and measured by one implementation.
//!
//! # Output
//!
//! A [`Document`] collects [`Page`]s. A page has a [`Surface`] to draw on: the origin is the
//! top-left corner and the y axis points down. Everything that several pages or objects
//! share (colour spaces, ICC profiles, graphics states, shadings, patterns, images, form
//! XObjects) is written once, found by the hash of its content. The file is written in a
//! fixed order, so equal input gives equal bytes.
//!
//! The output is adapted from [krilla](https://github.com/LaurenzV/krilla) 0.8.2 (MIT OR
//! Apache-2.0, Copyright (c) 2024 Laurenz Stampfl): it keeps krilla's drawing interface,
//! validation rules and font embedding, built on this crate's writer and geometry.
//!
//!
//! # Structure and interaction
//!
//! - [`tagging`]: the tag tree that describes the logical structure for assistive
//!   technology (PDF/UA, PDF/A-a).
//! - [`annotation`], [`action`], [`destination`] and [`outline`]: links, destinations,
//!   named destinations and bookmarks.
//! - [`form`]: AcroForm text fields and check boxes.
//! - [`embed`]: embedded and associated files.
//! - [`metadata`]: the Info dictionary and the XMP packet.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod action;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod annotation;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod configure;
pub mod deflate;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod destination;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod embed;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod form;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod metadata;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod outline;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod ps;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod tagging;
// The geometry follows kurbo's vocabulary, which documents these types.
#[allow(missing_docs)]
pub mod geometry;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod image;
pub mod import;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod pen;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod sfnt;
pub mod syntax;
// The typed writers are named after the PDF keys and operators they write.
#[allow(missing_docs)]
pub mod writer;

#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod blend;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod color;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod content;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod data;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod document;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod embedded_pdf;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod error;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod flags;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod graphic;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod graphics_state;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod hash;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod icc;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod mask;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod matrix;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod num;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod page;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod paint;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod pattern;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod resource;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod serialize;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod shading;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod stream;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod surface;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod text;
#[deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod xobject;

pub use blend::BlendMode;
pub use color::{Color, cmyk, luma, rgb};
pub use data::Data;
pub use document::Document;
pub use embedded_pdf::{PdfDocument, PdfError};
pub use error::{Error, LimitError, Result};
pub use graphic::Graphic;
pub use hash::{FxBuildHasher, FxHashMap, FxHashSet, FxHasher, SipHasher13, stable_hash_base64};
pub use icc::IccProfile;
pub use image::{BitsPerComponent, CustomImage, Image, ImageColorspace, ImageEmbedding};
pub use mask::{Mask, MaskType};
pub use num::NormalizedF32;
pub use page::{NumberingStyle, Page, PageLabel, PageSettings};
pub use paint::{
    Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, Pattern, RadialGradient,
    SpreadMethod, Stop, Stroke, StrokeDash, SweepGradient,
};
pub use serialize::SerializeSettings;
pub use stream::{Stream, StreamBuilder};
pub use surface::{Location, Surface};
