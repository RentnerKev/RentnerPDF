//! Renders IR documents to PDF files with the bundled Noto Sans family, like
//! `createEngine()` in the npm package, and the corpus theme
//! (`fixtures/themes/corpus.json`), which only adds tokens.
//!
//! ```sh
//! cargo run --example render-documents -- [--standard <name>] <output-dir> [<document.json>...]
//! ```
//!
//! Without document arguments it renders the corpus in `fixtures/documents`.
//! A document's images come from `<name>.assets.json` next to it: the asset
//! files in index order, as paths below `fixtures/`. CI uses it to compare
//! the output bytes across platforms (determinism) and, with `--standard
//! pdf-ua-1`, to check the corpus with veraPDF: the option sets the
//! documents' `standards` and leaves out their letterheads, which the
//! standards do not allow (embedded PDF pages).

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

/// `ir` with `standard` selected and without letterheads.
fn with_standard(ir: &[u8], standard: &str) -> Result<Vec<u8>, String> {
    let mut document: serde_json::Value =
        serde_json::from_slice(ir).map_err(|error| error.to_string())?;
    document["standards"] = serde_json::json!([standard]);
    for page in document["pages"].as_array_mut().into_iter().flatten() {
        let Some(page) = page.as_object_mut() else {
            continue;
        };
        page.remove("letterhead");
        for variant in ["first", "odd", "even", "last"] {
            if let Some(variant) = page.get_mut(variant).and_then(|v| v.as_object_mut()) {
                variant.remove("letterhead");
            }
        }
    }
    serde_json::to_vec(&document).map_err(|error| error.to_string())
}

fn run() -> Result<usize, String> {
    const USAGE: &str =
        "usage: render-documents [--standard <name>] <output-dir> [<document.json>...]";
    let mut arguments = std::env::args_os().skip(1).peekable();
    let standard = if arguments
        .next_if(|argument| argument == "--standard")
        .is_some()
    {
        let name = arguments.next().ok_or(USAGE)?;
        Some(
            name.into_string()
                .map_err(|_| "the standard is not UTF-8")?,
        )
    } else {
        None
    };
    let output = PathBuf::from(arguments.next().ok_or(USAGE)?);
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
        theme: corpus_theme()?,
        ..EngineOptions::default()
    })
    .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&output)
        .map_err(|error| format!("create {}: {error}", output.display()))?;
    for input in &inputs {
        let mut ir = read(input)?;
        if let Some(standard) = &standard {
            ir = with_standard(&ir, standard)
                .map_err(|error| format!("{}: {error}", input.display()))?;
        }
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
