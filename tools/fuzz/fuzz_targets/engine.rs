//! What the targets share: an engine with the bundled Noto Sans Regular and
//! limits small enough that every input finishes quickly, and the check
//! that a render either succeeds or fails with an engine error.
#![allow(dead_code, reason = "each target uses part of the shared helpers")]

use std::sync::OnceLock;

use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits, RenderInput};

pub static FONT: &[u8] = include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf");

pub fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        Engine::new(EngineOptions {
            fonts: vec![FONT.to_vec()],
            limits: limits(),
            ..EngineOptions::default()
        })
        .unwrap_or_else(|error| panic!("the bundled font loads: {error}"))
    })
}

pub fn limits() -> Limits {
    Limits {
        max_input_bytes: 1 << 20,
        max_pages: 20,
        max_nodes: 2_000,
        max_depth: 30,
        max_asset_bytes: 1 << 20,
        max_image_pixels: 1 << 20,
        max_total_image_pixels: 1 << 20,
        max_letterhead_parse_bytes: 4 << 20,
        max_font_bytes: 4 << 20,
        max_svg_elements: 2_000,
        ..Limits::default()
    }
}

/// Renders and accepts any outcome but a panic or an internal error.
pub fn render(engine: &Engine, input: RenderInput<'_>) {
    if let Err(error) = engine.render(input) {
        assert_ne!(error.code(), ErrorCode::Internal, "{error}");
    }
}

/// A one-page IR document (JSON) with the given children.
pub fn document(children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":300,"height":300}},"children":[{children}]}}]}}"#
    )
}
