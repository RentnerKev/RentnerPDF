//! Helpers shared by the integration tests.
// Each test binary uses a different subset of the helpers.
#![allow(dead_code)]

pub mod digest;
pub mod extract;
pub mod pdf;
pub mod raster;
pub mod structure;

use std::path::PathBuf;

use rentnerpdf::interpreter::syntax::object::{FromBytes, Stream};
use rentnerpdf::{
    CacheOptions, Engine, EngineOptions, Error, ErrorCode, FontFallbackRule, RenderInput,
    ThemeOptions, ThemeStylesheet, Threads,
};

fn read(path: PathBuf) -> Vec<u8> {
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

pub fn fixture(path: &str) -> Vec<u8> {
    read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../fixtures")
            .join(path),
    )
}

/// The asset buffers of an IR fixture, listed in `<name>.assets.json` next
/// to it (paths relative to `fixtures/`), for example `ir/contract`.
pub fn fixture_assets(name: &str) -> Vec<Vec<u8>> {
    let paths: Vec<String> = serde_json::from_slice(&fixture(&format!("{name}.assets.json")))
        .expect("asset list of file paths");
    paths.iter().map(|path| fixture(path)).collect()
}

/// An IR fixture with its assets, ready to render.
pub fn fixture_input(name: &str) -> (Vec<u8>, Vec<Vec<u8>>) {
    (fixture(&format!("{name}.json")), fixture_assets(name))
}

/// A file of the Noto Sans family bundled with the npm package, for example
/// `NotoSans-Bold.ttf`.
pub fn noto_sans(file: &str) -> Vec<u8> {
    read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../web/src/fonts")
            .join(file),
    )
}

/// The four bundled Noto Sans faces in the order the npm package registers them.
pub fn noto_sans_family() -> Vec<Vec<u8>> {
    [
        "NotoSans-Regular.ttf",
        "NotoSans-Bold.ttf",
        "NotoSans-Italic.ttf",
        "NotoSans-BoldItalic.ttf",
    ]
    .into_iter()
    .map(noto_sans)
    .collect()
}

/// Simplified Chinese first, followed by Japanese with its variation sequences.
pub fn cjk_engine() -> Engine {
    let fonts = ["NotoSansCJKsc-Subset.otf", "NotoSansCJKjp-Subset.otf"];
    engine_with(
        fonts.map(|name| fixture(&format!("fonts/{name}"))).into(),
        noto_sans_family(),
    )
}

/// SC is the implicit default. JP and Open Sans can win through the rules.
pub fn script_fallback_options() -> EngineOptions {
    let rule = |script: &str, language: Option<&str>, family: &str| FontFallbackRule {
        script: script.to_owned(),
        language: language.map(str::to_owned),
        families: vec![family.to_owned()],
    };
    EngineOptions {
        fonts: vec![
            fixture("fonts/NotoSansCJKsc-Subset.otf"),
            fixture("fonts/NotoSansCJKjp-Subset.otf"),
            noto_sans("NotoSans-Regular.ttf"),
            fixture("fonts/OpenSans-Variable-Subset.ttf"),
        ],
        font_fallback: vec![
            rule("Hani", Some("ja"), "Noto Sans CJK JP"),
            rule("Hani", Some("zh-Hans"), "Noto Sans CJK SC"),
            rule("Latn", None, "Open Sans"),
        ],
        ..EngineOptions::default()
    }
}

/// Both color formats cover the same emoji. SVG is registered before sbix.
pub fn color_fallback_engine() -> Engine {
    engine_with(
        vec![
            noto_sans("NotoSans-Regular.ttf"),
            fixture("fonts/NotoEmoji-SVG-Subset.ttf"),
            fixture("fonts/NotoEmoji-sbix-Subset.ttf"),
        ],
        Vec::new(),
    )
}

pub fn svg_glyph_engine() -> Engine {
    engine_with(
        vec![
            noto_sans("NotoSans-Regular.ttf"),
            fixture("fonts/NotoEmoji-SVG-Subset.ttf"),
        ],
        Vec::new(),
    )
}

/// An engine like the npm package's `createEngine()`: no user fonts and the
/// bundled Noto Sans family as default fonts.
pub fn default_engine() -> Engine {
    engine_with(Vec::new(), noto_sans_family())
}

/// `fixtures/themes/corpus.json`: stylesheets below `fixtures/` and JS overrides.
#[derive(serde::Deserialize)]
struct CorpusThemeFile {
    stylesheets: Vec<CorpusStylesheet>,
    variables: serde_json::Map<String, serde_json::Value>,
}

#[derive(serde::Deserialize)]
struct CorpusStylesheet {
    path: String,
    scopes: Option<Vec<String>>,
}

/// The theme every corpus engine reads, as `web/src/tests/corpus/theme.ts`
/// builds it.
pub fn corpus_theme() -> ThemeOptions {
    let file: CorpusThemeFile =
        serde_json::from_slice(&fixture("themes/corpus.json")).expect("corpus theme");
    ThemeOptions {
        stylesheets: file
            .stylesheets
            .into_iter()
            .map(|stylesheet| {
                let css = String::from_utf8(fixture(&stylesheet.path)).expect("UTF-8 CSS");
                let themed = ThemeStylesheet::new(css).with_source(stylesheet.path);
                match stylesheet.scopes {
                    Some(scopes) => themed.with_scopes(scopes),
                    None => themed,
                }
            })
            .collect(),
        variables: file
            .variables
            .into_iter()
            .map(|(name, value)| (name, value.as_str().expect("string value").to_owned()))
            .collect(),
        ..ThemeOptions::default()
    }
}

/// `fixtures/fonts/corpus.json`: the user fonts of every corpus engine.
#[derive(serde::Deserialize)]
struct CorpusFontsFile {
    fonts: Vec<String>,
}

/// The user fonts every corpus engine registers, as
/// `web/src/tests/corpus/theme.ts` reads them: Noto Sans first, then the
/// fonts of the S6 typography documents.
pub fn corpus_fonts() -> Vec<Vec<u8>> {
    let file: CorpusFontsFile =
        serde_json::from_slice(&fixture("fonts/corpus.json")).expect("corpus fonts");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    file.fonts
        .iter()
        .map(|path| read(root.join(path)))
        .collect()
}

/// The engine of the output corpus suites: the corpus fonts, the bundled
/// Noto Sans family as default fonts and the corpus theme.
pub fn documents_engine() -> Engine {
    documents_engine_with(Threads::default(), CacheOptions::default())
}

/// [`documents_engine`] with other threads and caches.
pub fn documents_engine_with(threads: Threads, cache: CacheOptions) -> Engine {
    let engine = Engine::new(EngineOptions {
        fonts: corpus_fonts(),
        default_fonts: noto_sans_family(),
        theme: corpus_theme(),
        threads,
        cache,
        ..EngineOptions::default()
    })
    .expect("valid fonts");
    assert!(
        engine.theme_warnings().is_empty(),
        "corpus theme: {:?}",
        engine.theme_warnings()
    );
    engine
}

/// A document of the Phase 1 exit corpus.
pub struct CorpusDocument {
    /// File name without `.json`, for example `din5008-letter`.
    pub name: String,
    /// IR JSON, generated from `web/src/tests/corpus` (`bun run fixtures:generate`).
    pub ir: Vec<u8>,
    /// Asset buffers listed in `<name>.assets.json`; empty without images.
    pub assets: Vec<Vec<u8>>,
}

impl CorpusDocument {
    pub fn input(&self) -> rentnerpdf::RenderInput<'_> {
        rentnerpdf::RenderInput::new(&self.ir).with_assets(self.assets.clone())
    }
}

/// Every `fixtures/documents/<name>.json` with the assets from
/// `<name>.assets.json`, sorted by name.
pub fn corpus_documents() -> Vec<CorpusDocument> {
    documents_in("documents")
}

/// Every `fixtures/<folder>/<name>.json` with the assets from
/// `<name>.assets.json`, sorted by name: the corpus in `documents`, the PDF
/// views of invoice XML in `invoice-views`.
pub fn documents_in(folder: &str) -> Vec<CorpusDocument> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures")
        .join(folder);
    let entries = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()));
    let mut documents: Vec<CorpusDocument> = entries
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".json") && !name.ends_with(".assets.json"))
        })
        .map(|path| {
            let name = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .expect("UTF-8 file name")
                .to_owned();
            let assets = if directory.join(format!("{name}.assets.json")).exists() {
                fixture_assets(&format!("{folder}/{name}"))
            } else {
                Vec::new()
            };
            CorpusDocument {
                name,
                ir: read(path),
                assets,
            }
        })
        .collect();
    documents.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(
        !documents.is_empty(),
        "no documents in {}",
        directory.display()
    );
    documents
}

/// The options of [`engine`]: Noto Sans Regular as the only font and the
/// defaults otherwise. Tests that need one other option build their own
/// engine with `EngineOptions { option, ..engine_options() }`.
pub fn engine_options() -> EngineOptions {
    EngineOptions {
        fonts: vec![noto_sans("NotoSans-Regular.ttf")],
        ..EngineOptions::default()
    }
}

pub fn engine() -> Engine {
    Engine::new(engine_options()).expect("Noto Sans is a valid font")
}

/// Renders IR JSON with the given asset buffers on a new [`engine`].
pub fn render(json: &str, assets: Vec<Vec<u8>>) -> Result<Vec<u8>, Error> {
    engine().render(RenderInput::new(json.as_bytes()).with_assets(assets))
}

/// The error of rendering invalid IR JSON on a new [`engine`].
pub fn render_error(input: &str) -> Error {
    engine()
        .render(input.as_bytes())
        .expect_err("invalid input")
}

/// Asserts the code and the path of an error.
#[track_caller]
pub fn assert_error(error: &Error, code: ErrorCode, path: &str) {
    assert_eq!(error.code(), code, "{error}");
    assert_eq!(error.path(), Some(path), "{error}");
}

/// Number of page objects (`/Type/Page`, not `/Pages` or `/PageLabel`); the PDF writer
/// writes compact, uncompressed object dictionaries.
pub fn page_count(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.match_indices("/Type/Page")
        .filter(|(index, matched)| {
            !text[index + matched.len()..].starts_with(|next: char| next.is_ascii_alphabetic())
        })
        .count()
}

pub fn contains(pdf: &[u8], needle: &str) -> bool {
    String::from_utf8_lossy(pdf).contains(needle)
}

/// Number of non-overlapping occurrences of `needle` in the PDF bytes, for
/// example `/Subtype/Form` for the form XObjects.
pub fn count(pdf: &[u8], needle: &str) -> usize {
    String::from_utf8_lossy(pdf).matches(needle).count()
}

/// An engine with the given user fonts and default fonts.
pub fn engine_with(fonts: Vec<Vec<u8>>, default_fonts: Vec<Vec<u8>>) -> Engine {
    Engine::new(EngineOptions {
        fonts,
        default_fonts,
        ..EngineOptions::default()
    })
    .expect("valid fonts")
}

/// `fixtures/text/corpus.json`, shared with the Parley oracle.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Corpus {
    pub font_size: f32,
    pub fonts: Vec<String>,
    pub samples: Vec<Sample>,
}

#[derive(serde::Deserialize)]
pub struct Sample {
    pub name: String,
    pub text: String,
    pub language: Option<String>,
    pub width: f32,
}

pub fn corpus() -> Corpus {
    serde_json::from_slice(&fixture("text/corpus.json")).expect("valid corpus")
}

impl Corpus {
    /// The bytes of the corpus fonts, in corpus order.
    pub fn font_data(&self) -> Vec<Vec<u8>> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        self.fonts
            .iter()
            .map(|path| read(root.join(path)))
            .collect()
    }
}

/// An engine with the corpus fonts: Noto Sans, Noto Naskh Arabic, Noto Sans Hebrew.
pub fn corpus_engine(corpus: &Corpus) -> Engine {
    engine_with(corpus.font_data(), Vec::new())
}

impl Sample {
    pub fn style(&self, font_size: f32) -> rentnerpdf::text::ParagraphStyle {
        rentnerpdf::text::ParagraphStyle {
            font_size,
            max_width: self.width,
            language: self.language.clone(),
            ..rentnerpdf::text::ParagraphStyle::default()
        }
    }
}

/// The text of a line without trailing white space and forced break.
pub fn line_text<'a>(
    paragraph: &'a rentnerpdf::text::Paragraph,
    line: &rentnerpdf::text::Line,
) -> &'a str {
    paragraph.text()[line.text()].trim_end()
}

/// Decompressed FlateDecode streams (page content, fonts, …) as text.
pub fn streams(pdf: &[u8]) -> Vec<String> {
    const START: &[u8] = b">>\nstream\n";
    let mut out = Vec::new();
    let mut position = 0;
    while let Some(offset) = find(&pdf[position..], START) {
        let header_end = position + offset;
        let body_start = header_end + START.len();
        let Some(length) = find(&pdf[body_start..], b"endstream") else {
            break;
        };
        if let Some(start) = pdf[..header_end]
            .windows(2)
            .rposition(|window| window == b"<<")
            && find(&pdf[start..header_end], b"/FlateDecode").is_some()
            && let Some(stream) = Stream::from_bytes(&pdf[start..])
            && let Ok(data) = stream.decoded_data()
        {
            out.push(String::from_utf8_lossy(&data).into_owned());
        }
        position = body_start + length;
    }
    out
}

/// The non-empty content streams of the pages, in page order; the PDF writer starts
/// each with `q` and the y-flip transform.
pub fn page_contents(pdf: &[u8]) -> Vec<String> {
    streams(pdf)
        .into_iter()
        .filter(|stream| stream.starts_with("q 1 0 0 -1 0 "))
        .collect()
}

/// [`page_contents`] for tagged documents: their content streams start with
/// marked content instead of the y-flip, so the y-flip may come later.
pub fn tagged_page_contents(pdf: &[u8]) -> Vec<String> {
    streams(pdf)
        .into_iter()
        .filter(|stream| stream.contains("q 1 0 0 -1 0 "))
        .collect()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// IR JSON of a long document: `paragraphs` paragraphs on as many A4 pages
/// as they need, as in a statement or report: positions, a repeated label
/// (so shaped runs repeat within the document) and every tenth paragraph a
/// longer text.
pub fn long_document(paragraphs: usize) -> String {
    let children: Vec<String> = (0..paragraphs)
        .map(|index| {
            let text = if index % 10 == 4 {
                "Subtotal carried forward".to_owned()
            } else if index % 10 == 9 {
                format!(
                    "Note {index}: the delivery was checked on arrival; the goods were complete and undamaged, the invoice follows separately."
                )
            } else {
                format!(
                    "Position {}: {} × article {} à {},{:02} €",
                    index % 40,
                    index % 7 + 1,
                    index % 13,
                    index % 90 + 10,
                    index % 100
                )
            };
            format!(r#"{{"t":"text","className":"text-sm","text":"{text}"}}"#)
        })
        .collect();
    format!(
        r#"{{"v":1,"pages":[{{"size":"A4","className":"p-12","children":[{}]}}]}}"#,
        children.join(",")
    )
}
