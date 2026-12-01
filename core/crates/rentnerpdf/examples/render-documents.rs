//! Renders IR documents to PDF files with the bundled Noto Sans family, like
//! `createEngine()` in the npm package.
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

use rentnerpdf::{Engine, EngineOptions, RenderInput};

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
        default_fonts,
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
