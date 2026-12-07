//! Behavior of the text pipeline through `Engine::layout_paragraph`.

mod common;

#[path = "text/bidi.rs"]
mod bidi;
#[path = "text/breaking.rs"]
mod breaking;
#[path = "text/corpus.rs"]
mod corpus;
#[path = "text/extraction.rs"]
mod extraction;
#[path = "text/fallback.rs"]
mod fallback;
#[path = "text/fonts.rs"]
mod fonts;
#[path = "text/hyphenation.rs"]
mod hyphenation;
#[path = "text/justification.rs"]
mod justification;
#[path = "text/optimal.rs"]
mod optimal;
#[path = "text/properties.rs"]
mod properties;
#[path = "text/scripts.rs"]
mod scripts;
#[path = "text/support.rs"]
mod support;
#[path = "text/white_space.rs"]
mod white_space;
