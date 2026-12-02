//! Theme CSS (D-22): the custom property reader and the theme builder must
//! never panic, whatever the CSS (problems are warnings), and classes that
//! read the theme must render or fail with an engine error (seeds:
//! `fixtures/themes`, dictionary: `css.dict`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::{Engine, EngineOptions, RenderInput, ThemeOptions, ThemeStylesheet};

#[path = "engine.rs"]
mod engine;

const CHILDREN: &str = r#"{"t":"view","className":"bg-primary text-brand p-4 rounded-card border border-rentner-border shadow-md","children":[{"t":"view","className":"m-[var(--spacing)] w-[calc(var(--container-md)-1rem)] bg-[--color-accent]"}]}"#;

fuzz_target!(|css: &[u8]| {
    let css = String::from_utf8_lossy(css).into_owned();
    // The first line also serves as a JS override, the way `createEngine`
    // passes variables.
    let override_value = css.lines().next().unwrap_or_default().to_owned();
    let engine = Engine::new(EngineOptions {
        limits: engine::limits(),
        theme: ThemeOptions {
            stylesheets: vec![ThemeStylesheet::new(css)],
            variables: vec![("--color-primary".to_owned(), override_value)],
            root_font_size: None,
        },
        ..EngineOptions::default()
    })
    .unwrap_or_else(|error| panic!("an engine without fonts is created: {error}"));
    let _ = engine.theme_warnings();
    let json = engine::document(CHILDREN);
    engine::render(&engine, RenderInput::new(json.as_bytes()));
});
