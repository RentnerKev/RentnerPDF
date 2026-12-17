//! Text round trip of hyphenated and justified text: the PDF is rendered,
//! its text extracted through hayro's interpreter (ToUnicode and
//! `/ActualText`, like a viewer's copy and search), and compared with the
//! input. An inserted hyphen extracts as U+00AD, so the word comes back
//! whole once the line break is joined.

use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::hayro_syntax::object::{Dict, String as PdfString};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::kurbo::{Affine, BezPath, Rect};
use rentnerpdf::text::ParagraphStyle;
use rentnerpdf::{Engine, Error, ErrorCode, RenderInput};

use crate::common::{assert_error, default_engine};

const SOFT_HYPHEN: char = '\u{AD}';

/// Collects the extracted text of a page, one string per baseline.
#[derive(Default)]
struct TextDevice {
    lines: Vec<(f64, String)>,
    /// One entry per open marked-content sequence: whether it replaces its
    /// glyphs with `/ActualText`.
    spans: Vec<bool>,
    /// The baseline of the last glyph, for `/ActualText` spans.
    baseline: f64,
}

impl TextDevice {
    fn push(&mut self, baseline: f64, text: &str) {
        match self.lines.last_mut() {
            Some((y, line)) if (*y - baseline).abs() < 0.5 => line.push_str(text),
            _ => self.lines.push((baseline, text.to_owned())),
        }
    }

    fn in_actual_text(&self) -> bool {
        self.spans.iter().any(|&actual| actual)
    }
}

/// A PDF text string: UTF-16BE with a byte order mark, else (here) ASCII.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xFE, 0xFF, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| u16::from_be_bytes(pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => bytes.iter().map(|&byte| char::from(byte)).collect(),
    }
}

impl<'a> Device<'a> for TextDevice {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _isolated: bool,
        _knockout: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let baseline = (props.transform * glyph.transform()).translation().y;
            self.baseline = baseline;
            if self.in_actual_text() {
                continue;
            }
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => "\u{FFFD}".to_owned(),
            };
            self.push(baseline, &text);
        }
    }

    fn begin_marked_content(&mut self, _: &[u8], properties: Option<&Dict<'_>>) {
        let actual = properties.and_then(|dict| dict.get::<PdfString<'_>>("ActualText"));
        if let Some(actual) = &actual
            && !self.in_actual_text()
        {
            // The glyphs follow; their baseline is the current one.
            let text = decode(actual.as_bytes());
            let baseline = self.baseline;
            self.push(baseline, &text);
        }
        self.spans.push(actual.is_some());
    }

    fn end_marked_content(&mut self) {
        self.spans.pop();
    }
}

/// The text lines of every page of `pdf`, in content order.
fn extract(pdf: Vec<u8>) -> Vec<String> {
    let pdf = Pdf::new(pdf).expect("hayro parses the PDF");
    let cache = InterpreterCache::new();
    let mut lines = Vec::new();
    for page in pdf.pages().iter() {
        let mut device = TextDevice::default();
        let mut context = Context::new(
            Affine::IDENTITY,
            Rect::new(0.0, 0.0, 1e4, 1e4),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        interpret_page(page, &mut context, &mut device);
        lines.extend(device.lines.into_iter().map(|(_, line)| line));
    }
    lines
}

/// Joins extracted lines as a reader would: a soft hyphen at a line end
/// joins the word, other line ends are word breaks.
fn join(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        if out.ends_with(SOFT_HYPHEN) {
            out.pop();
        } else if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line.trim_end());
    }
    out
}

fn render(engine: &Engine, class_name: &str, text: &str) -> Vec<u8> {
    let document = serde_json::json!({
        "v": 1,
        "meta": { "lang": "de-DE" },
        "pages": [{
            "size": "A4",
            "className": "p-[20mm]",
            "children": [{ "t": "text", "className": class_name, "text": text }],
        }],
    });
    engine
        .render(document.to_string().as_bytes())
        .expect("render")
}

const TEXT: &str = "Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und \
    Leistungen des Abrechnungszeitraums; die Kundennummer steht auf der Rückseite.";

#[test]
fn hyphenated_words_extract_whole_with_a_soft_hyphen() {
    let engine = default_engine();
    let lines = extract(render(&engine, "w-[110pt] text-justify hyphens-auto", TEXT));
    assert!(lines.len() > 4, "{lines:?}");
    let hyphenated = lines
        .iter()
        .filter(|line| line.ends_with(SOFT_HYPHEN))
        .count();
    assert!(hyphenated > 0, "{lines:?}");
    // The inserted glyph is never a plain hyphen in the text.
    assert!(
        lines.iter().all(|line| !line.trim_end().ends_with('-')),
        "{lines:?}"
    );
    assert_eq!(join(&lines), TEXT);
}

#[test]
fn soft_hyphens_in_the_text_extract_where_the_line_breaks() {
    let engine = default_engine();
    let text = "Rechnungs\u{AD}betrag und Liefer\u{AD}bedingungen";
    let lines = extract(render(&engine, "w-[80pt]", text));
    assert_eq!(
        lines,
        [
            "Rechnungs\u{AD}",
            "betrag und",
            "Liefer\u{AD}",
            "bedingungen"
        ]
    );
    assert_eq!(join(&lines), text.replace(SOFT_HYPHEN, ""));
}

#[test]
fn soft_hyphens_reshaped_inside_ligatures_extract_once() {
    let engine = default_engine();
    let lines = extract(render(&engine, "w-[25pt] text-[12pt]", "of\u{AD}fice"));
    assert_eq!(lines, ["of\u{AD}", "fice"]);
    assert_eq!(join(&lines), "office");
}

#[test]
fn truncated_text_extracts_as_it_shows() {
    let engine = default_engine();
    let cut = extract(render(&engine, "w-[110pt] truncate", TEXT));
    let [line] = cut.as_slice() else {
        panic!("one line: {cut:?}")
    };
    let kept = line.strip_suffix('…').expect("an ellipsis");
    assert!(TEXT.starts_with(kept), "{line:?}");

    let clamped = extract(render(&engine, "w-[110pt] line-clamp-3 hyphens-auto", TEXT));
    assert_eq!(clamped.len(), 3, "{clamped:?}");
    let text = join(&clamped);
    let kept = text.strip_suffix('…').expect("an ellipsis");
    assert!(TEXT.starts_with(kept), "{text:?}");
}

fn render_office(
    engine: &Engine,
    text: &str,
    mode: &str,
    settings: Option<serde_json::Value>,
) -> Result<Vec<u8>, Error> {
    let natural = ParagraphStyle::default();
    let width = ["Off\u{2010}", "fice"]
        .into_iter()
        .map(|text| {
            engine
                .layout_paragraph(text, &natural)
                .expect("measure")
                .width()
        })
        .fold(0.0, f32::max)
        + 0.1;
    let mut document = serde_json::json!({
        "v": 1,
        "meta": { "lang": "en-US" },
        "pages": [{
            "children": [{
                "t": "text",
                "style": { "width": width, "fontSize": 12, "hyphens": mode },
                "text": text,
            }],
        }],
    });
    if let Some(settings) = settings {
        document["hyphenation"] = settings;
    }
    engine.render(document.to_string().as_bytes())
}

#[test]
fn document_hyphenation_exceptions_replace_defaults_and_stay_local() {
    let engine = default_engine();
    let render = |settings| render_office(&engine, "Office", "auto", settings).expect("render");
    let automatic = render(None);
    assert_eq!(extract(automatic.clone()), ["Of\u{ad}", "fice"]);
    assert_eq!(
        extract(render(Some(
            serde_json::json!({ "exceptions": ["off\u{ad}ice"] })
        ))),
        ["Off\u{ad}", "ice"]
    );
    assert_eq!(
        extract(render(Some(
            serde_json::json!({ "exceptions": ["oFFicE"] })
        ))),
        ["Office"]
    );
    assert_eq!(render(None), automatic);
    assert_eq!(render(Some(serde_json::json!({}))), automatic);
    assert_eq!(
        render(Some(serde_json::json!({ "exceptions": ["nothing"] }))),
        automatic
    );
}

#[test]
fn document_hyphenation_limits_apply_only_to_automatic_opportunities() {
    use serde_json::json;

    let engine = default_engine();
    for settings in [
        json!({ "minWord": 7 }),
        json!({ "minBefore": 3 }),
        json!({ "minAfter": 5 }),
        json!({ "minBefore": 4, "exceptions": ["off\u{ad}ice"] }),
    ] {
        let pdf = render_office(&engine, "Office", "auto", Some(settings)).expect("render");
        assert_eq!(extract(pdf), ["Office"]);
    }
    let settings = json!({ "minWord": 256, "exceptions": ["Office"] });
    for mode in ["auto", "manual"] {
        let pdf =
            render_office(&engine, "Of\u{ad}fice", mode, Some(settings.clone())).expect("render");
        assert_eq!(extract(pdf), ["Of\u{ad}", "fice"]);
    }
    let pdf = render_office(&engine, "Of\u{ad}fice", "none", Some(settings)).expect("render");
    let lines = extract(pdf);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].replace(SOFT_HYPHEN, ""), "Office");
    let pdf = render_office(
        &engine,
        "Office",
        "manual",
        Some(json!({ "exceptions": ["off\u{ad}ice"] })),
    )
    .expect("render");
    assert_eq!(extract(pdf), ["Office"]);
}

#[test]
fn document_hyphenation_validates_whole_words_marks_sizes_and_duplicates() {
    use serde_json::json;

    let engine = default_engine();
    for (settings, code, path) in [
        (
            json!({ "minWord": 257 }),
            ErrorCode::InvalidDocument,
            "hyphenation.minWord",
        ),
        (
            json!({ "exceptions": ["of fice"] }),
            ErrorCode::InvalidDocument,
            "hyphenation.exceptions[0]",
        ),
        (
            json!({ "exceptions": ["ca\u{ad}\u{301}fe"] }),
            ErrorCode::InvalidDocument,
            "hyphenation.exceptions[0]",
        ),
        (
            json!({ "exceptions": ["\u{ad}office"] }),
            ErrorCode::InvalidDocument,
            "hyphenation.exceptions[0]",
        ),
        (
            json!({ "exceptions": ["of\u{ad}\u{ad}fice"] }),
            ErrorCode::InvalidDocument,
            "hyphenation.exceptions[0]",
        ),
        (
            json!({ "exceptions": ["Office", "of\u{ad}fice"] }),
            ErrorCode::InvalidDocument,
            "hyphenation.exceptions[1]",
        ),
        (
            json!({ "exceptions": ["b".repeat(257)] }),
            ErrorCode::LimitExceeded,
            "hyphenation.exceptions[0]",
        ),
        (
            json!({ "exceptions": vec!["word"; 513] }),
            ErrorCode::LimitExceeded,
            "hyphenation.exceptions",
        ),
    ] {
        let error =
            render_office(&engine, "Office", "auto", Some(settings)).expect_err("invalid settings");
        assert_error(&error, code, path);
    }
}

#[test]
fn markup_applies_document_hyphenation_options() {
    let engine = default_engine();
    let markup = concat!(
        r#"<rpdf-document lang="en-US" hyphenation="{&quot;exceptions&quot;:[&quot;off\u00adice&quot;]}">"#,
        r#"<rpdf-page><rpdf-text class="w-[25pt] text-[12pt] hyphens-auto">office</rpdf-text></rpdf-page>"#,
        "</rpdf-document>",
    );
    let pdf = engine
        .render(RenderInput::markup(markup.as_bytes()))
        .expect("render markup");
    assert_eq!(extract(pdf), ["off\u{ad}", "ice"]);
}

#[test]
fn pretty_and_balanced_lines_extract_every_word() {
    let engine = default_engine();
    for class_name in [
        "w-[180pt] text-pretty hyphens-auto",
        "w-[180pt] text-balance",
    ] {
        let lines = extract(render(&engine, class_name, TEXT));
        assert_eq!(join(&lines), TEXT, "{class_name}");
    }
}
