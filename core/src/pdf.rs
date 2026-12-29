//! PDF objects, document parsing and drawing for the engine.
//!
//! The engine and interpreter share the document reader and stream filters.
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

pub mod action;
pub mod annotation;
pub mod configure;
pub mod destination;
pub mod embed;
pub mod form;
pub mod image;
pub mod import;
pub mod metadata;
pub mod outline;
pub mod syntax;
pub mod tagging;
pub mod view;
// The typed writers are named after the PDF keys and operators they write.
#[allow(missing_docs)]
pub mod writer;

mod blend;
mod color;
mod content;
mod document;
mod embedded_pdf;
mod error;
mod graphic;
mod graphics_state;
mod icc;
mod mask;
mod num;
mod page;
mod paint;
mod pattern;
mod resource;
mod serialize;
mod shading;
mod stream;
mod surface;
pub mod text;
mod xobject;

pub use blend::BlendMode;
pub use color::{luma, rgb};
pub use document::Document;
pub use embedded_pdf::PdfDocument;
pub use error::Error;
pub use graphic::Graphic;
pub use image::Image;
pub use mask::{Mask, MaskType};
pub use num::NormalizedF32;
pub use page::{NumberingStyle, Page, PageLabel, PageSettings};
#[cfg(feature = "live-preview")]
pub(crate) use paint::InnerPaint;
pub use paint::{
    ConicGradient, Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, Pattern,
    RadialGradient, SpreadMethod, Stop, Stroke, StrokeDash,
};
pub use serialize::SerializeSettings;
pub use stream::Stream;
pub use surface::{Location, Surface};
