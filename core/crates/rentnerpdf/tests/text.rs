//! Behavior of the text pipeline through `Engine::layout_paragraph`.

mod common;

#[path = "text/bidi.rs"]
mod bidi;
#[path = "text/breaking.rs"]
mod breaking;
#[path = "text/corpus.rs"]
mod corpus;
#[path = "text/fallback.rs"]
mod fallback;
#[path = "text/fonts.rs"]
mod fonts;
#[path = "text/scripts.rs"]
mod scripts;
#[path = "text/white_space.rs"]
mod white_space;
