//! Renders IR documents to PDF files with the corpus engine: the corpus fonts
//! (`fixtures/fonts/corpus.json`) as user fonts, the bundled Noto Sans family
//! as default fonts, like `createEngine({ fonts })` in the npm package, and
//! the corpus theme (`fixtures/themes/corpus.json`), which only adds tokens.
//!
//! ```sh
//! cargo run --example render-documents -- <output-dir> [<document.json>...]
//! ```
//!
//! Without document arguments it renders the corpus in `fixtures/documents`.
//! A document's images come from `<name>.assets.json` next to it: the asset
//! files in index order, as paths below `fixtures/`. CI uses it to compare
//! the output bytes across platforms (determinism).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rentnerpdf::{Engine, EngineOptions, RenderInput, ThemeOptions, ThemeStylesheet};

const FONTS: [&str; 4] = [
    "NotoSans-Regular.ttf",
    "NotoSans-Bold.ttf",
    "NotoSans-Italic.ttf",
    "NotoSans-BoldItalic.ttf",
];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))
}

fn corpus() -> Result<Vec<PathBuf>, String> {
    let directory = repository().join("fixtures/documents");
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("read {}: {error}", directory.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        let document = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".json") && !name.ends_with(".assets.json"));
        if document {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// The asset buffers listed in `<name>.assets.json` next to `input`, if any.
fn assets(input: &Path) -> Result<Vec<Vec<u8>>, String> {
    let list = input.with_extension("assets.json");
    if !list.exists() {
        return Ok(Vec::new());
    }
    let paths: Vec<String> = serde_json::from_slice(&read(&list)?)
        .map_err(|error| format!("{}: {error}", list.display()))?;
    let fixtures = repository().join("fixtures");
    paths
        .iter()
        .map(|path| read(&fixtures.join(path)))
        .collect()
}

/// The corpus fonts, as the corpus suites read them.
fn corpus_fonts() -> Result<Vec<Vec<u8>>, String> {
    let manifest = repository().join("fixtures/fonts/corpus.json");
    let file: serde_json::Value = serde_json::from_slice(&read(&manifest)?)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    file["fonts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|path| {
            let path = path.as_str().ok_or("font paths are strings")?;
            read(&repository().join(path))
        })
        .collect()
}

/// The corpus theme, as the corpus suites read it.
fn corpus_theme() -> Result<ThemeOptions, String> {
    let fixtures = repository().join("fixtures");
    let manifest = fixtures.join("themes/corpus.json");
    let file: serde_json::Value = serde_json::from_slice(&read(&manifest)?)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    let mut theme = ThemeOptions::default();
    for stylesheet in file["stylesheets"].as_array().into_iter().flatten() {
        let path = stylesheet["path"]
            .as_str()
            .ok_or("stylesheet without path")?;
        let css = String::from_utf8(read(&fixtures.join(path))?)
            .map_err(|error| format!("{path}: {error}"))?;
        let mut themed = ThemeStylesheet::new(css).with_source(path);
        if let Some(scopes) = stylesheet["scopes"].as_array() {
            themed = themed.with_scopes(scopes.iter().filter_map(|scope| scope.as_str()));
        }
        theme.stylesheets.push(themed);
    }
    for (name, value) in file["variables"].as_object().into_iter().flatten() {
        let value = value.as_str().ok_or("variable values are strings")?;
        theme.variables.push((name.clone(), value.to_owned()));
    }
    Ok(theme)
}

fn run() -> Result<usize, String> {
    let mut arguments = std::env::args_os().skip(1);
    let output = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: render-documents <output-dir> [<document.json>...]")?,
    );
    let mut inputs: Vec<PathBuf> = arguments.map(PathBuf::from).collect();
    if inputs.is_empty() {
        inputs = corpus()?;
    }
    let fonts = repository().join("web/src/fonts");
    let default_fonts = FONTS
        .iter()
        .map(|file| read(&fonts.join(file)))
        .collect::<Result<_, _>>()?;
    let engine = Engine::new(EngineOptions {
        fonts: corpus_fonts()?,
        default_fonts,
        theme: corpus_theme()?,
        ..EngineOptions::default()
    })
    .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&output)
        .map_err(|error| format!("create {}: {error}", output.display()))?;
    for input in &inputs {
        let ir = read(input)?;
        let pdf = engine
            .render(RenderInput::new(&ir).with_assets(assets(input)?))
            .map_err(|error| format!("{}: {error}", input.display()))?;
        let name = input
            .file_stem()
            .ok_or_else(|| format!("{} has no file name", input.display()))?;
        let target = output.join(name).with_extension("pdf");
        std::fs::write(&target, pdf)
            .map_err(|error| format!("write {}: {error}", target.display()))?;
    }
    Ok(inputs.len())
}

fn main() -> ExitCode {
    match run() {
        Ok(count) => {
            println!("rendered {count} documents");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("render-documents: {error}");
            ExitCode::FAILURE
        }
    }
}
