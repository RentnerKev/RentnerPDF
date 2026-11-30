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

/// Decompressed FlateDecode streams (page content, fonts, …) as text.
pub fn streams(pdf: &[u8]) -> Vec<String> {
    const START: &[u8] = b">>
stream
";
    let mut out = Vec::new();
    let mut position = 0;
    while let Some(offset) = find(&pdf[position..], START) {
        let header_end = position + offset;
        let body_start = header_end + START.len();
        let Some(length) = find(&pdf[body_start..], b"endstream") else {
            break;
        };
        let dictionary = pdf[..header_end]
            .windows(2)
            .rposition(|window| window == b"<<")
            .map_or(&pdf[..0], |start| &pdf[start..header_end]);
        if find(dictionary, b"/FlateDecode").is_some()
            && let Ok(data) =
                miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[body_start..body_start + length])
        {
            out.push(String::from_utf8_lossy(&data).into_owned());
        }
        position = body_start + length;
    }
    out
}

/// The non-empty content streams of the pages, in page order; krilla starts
/// each with `q` and the y-flip transform.
pub fn page_contents(pdf: &[u8]) -> Vec<String> {
    streams(pdf)
        .into_iter()
        .filter(|stream| stream.starts_with("q 1 0 0 -1 0 "))
        .collect()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
