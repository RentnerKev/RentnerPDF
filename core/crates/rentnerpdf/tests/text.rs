//! Behavior of the text pipeline through `Engine::layout_paragraph`.

mod common;

#[path = "text/bidi.rs"]
mod bidi;
#[path = "text/breaking.rs"]
mod breaking;
#[path = "text/corpus.rs"]
mod corpus;
#[path = "text/fonts.rs"]
mod fonts;
#[path = "text/hyphenation.rs"]
mod hyphenation;
#[path = "text/justification.rs"]
mod justification;
#[path = "text/optimal.rs"]
mod optimal;
#[path = "text/white_space.rs"]
mod white_space;
