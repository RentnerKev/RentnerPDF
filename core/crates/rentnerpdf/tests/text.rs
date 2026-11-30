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
#[path = "text/white_space.rs"]
mod white_space;
