//! Helpers shared by the integration tests.
// Each test binary uses a different subset of the helpers.
#![allow(dead_code)]

use std::path::PathBuf;

use rentnerpdf::{Engine, EngineOptions};

pub fn fixture(path: &str) -> Vec<u8> {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures")
        .join(path);
    std::fs::read(&full).unwrap_or_else(|error| panic!("read {}: {error}", full.display()))
}

pub fn engine() -> Engine {
    Engine::new(EngineOptions {
        fonts: vec![fixture("fonts/NotoSans-Regular.ttf")],
        ..EngineOptions::default()
    })
    .expect("Noto Sans is a valid font")
}

/// Number of page objects (`/Type/Page`, not `/Pages`); krilla writes compact,
/// uncompressed object dictionaries.
pub fn page_count(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.match_indices("/Type/Page")
        .filter(|(index, matched)| !text[index + matched.len()..].starts_with('s'))
        .count()
}

pub fn contains(pdf: &[u8], needle: &str) -> bool {
    String::from_utf8_lossy(pdf).contains(needle)
}
