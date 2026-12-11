//! Text extraction for the text round trip (08 – Testing): hayro interprets
//! every page and this device collects the Unicode text of the glyphs in
//! content order, as copy and paste or search read it. `/ActualText` spans
//! replace their glyphs' text and `/ReversedChars` sequences are reversed
//! (PDF 32000-1, §14.9.4 and §14.8.2.3.3). A change of baseline starts a
//! new line.

use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Dict, String as PdfString};
use hayro::kurbo::{Affine, BezPath, Rect};

/// Baselines further apart than this share of the font size are different
/// lines, and at least this many points.
const LINE_FRACTION: f64 = 0.8;
const LINE_TOLERANCE: f64 = 0.5;

/// The text of every page, one string per line, in content order.
pub fn page_lines(pdf: &[u8]) -> Vec<Vec<String>> {
    let pdf = Pdf::new(pdf.to_vec()).expect("hayro parses the PDF");
    let cache = InterpreterCache::new();
    pdf.pages()
        .iter()
        .map(|page| {
            let (width, height) = page.render_dimensions();
            let mut context = Context::new(
                page.initial_transform(true).to_kurbo(),
                Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
                &cache,
                page.xref(),
                InterpreterSettings::default(),
            );
            let mut extractor = Extractor::default();
            interpret_page(page, &mut context, &mut extractor);
            extractor.finish()
        })
        .collect()
}

/// The lines of every page, pages in order.
pub fn lines(pdf: &[u8]) -> Vec<String> {
    page_lines(pdf).into_iter().flatten().collect()
}

enum Span {
    /// `/ActualText`: its text replaces the glyphs inside.
    Actual(String),
    /// `/ReversedChars`: the glyph texts inside, in show order.
    Reversed(Vec<String>),
    Other,
}

#[derive(Default)]
struct Extractor {
    lines: Vec<String>,
    line: String,
    baseline: Option<f64>,
    spans: Vec<Span>,
    last_fill: Vec<(Affine, Option<BfString>)>,
}

impl Extractor {
    fn finish(mut self) -> Vec<String> {
        self.break_line();
        self.lines
    }

    fn break_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        if !line.trim().is_empty() {
            self.lines.push(line);
        }
    }

    fn push(&mut self, text: String) {
        if self
            .spans
            .iter()
            .any(|span| matches!(span, Span::Actual(_)))
        {
            return;
        }
        match self.spans.iter_mut().rev().find_map(|span| match span {
            Span::Reversed(texts) => Some(texts),
            Span::Actual(_) | Span::Other => None,
        }) {
            Some(texts) => texts.push(text),
            None => self.line.push_str(&text),
        }
    }
}

/// A PDF text string: UTF-16BE with a byte order mark, else PDFDocEncoding
/// (read as Latin-1, which covers what the PDF writer writes without a mark).
fn text_string(string: &PdfString<'_>) -> String {
    let bytes = string.as_bytes();
    match bytes.strip_prefix(&[0xFE, 0xFF]) {
        Some(utf16) => {
            let units: Vec<u16> = utf16
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| u16::from_be_bytes(pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        None => bytes.iter().map(|&byte| char::from(byte)).collect(),
    }
}

impl<'a> Device<'a> for Extractor {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {
        self.last_fill.clear();
    }

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _isolated: bool,
        _knockout: bool,
    ) {
        self.last_fill.clear();
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let glyphs = run.glyphs();
        let Some(first) = glyphs.first() else {
            return;
        };
        // Hayro calls the device twice for a fill-and-stroke text operator.
        // Skip a stroke that repeats the preceding fill's text and positions.
        let repeated_stroke = matches!(mode, DrawMode::Stroke(_))
            && self.last_fill.len() == glyphs.len()
            && self
                .last_fill
                .iter()
                .zip(glyphs)
                .all(|((transform, text), glyph)| {
                    *transform == props.transform * glyph.transform() && *text == glyph.as_unicode()
                });
        self.last_fill.clear();
        if repeated_stroke {
            return;
        }
        let transform = props.transform * first.transform();
        let baseline = transform.translation().y;
        // Glyph space has 1,000 units per em: the vertical scale is the font
        // size. Marks and cursive attachments (Naskh stacks some letter
        // pairs) stay well within an em of their line's baseline.
        let font_size = transform.as_coeffs()[3].abs() * 1000.0;
        let tolerance = (font_size * LINE_FRACTION).max(LINE_TOLERANCE);
        if self
            .baseline
            .is_some_and(|previous| (previous - baseline).abs() > tolerance)
        {
            self.break_line();
        }
        if self
            .baseline
            .is_none_or(|previous| (previous - baseline).abs() > tolerance)
        {
            self.baseline = Some(baseline);
        }
        for glyph in glyphs {
            let unicode = glyph.as_unicode();
            let text = match &unicode {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text.clone(),
                None => '\u{FFFD}'.to_string(),
            };
            if matches!(mode, DrawMode::Fill(_)) {
                self.last_fill
                    .push((props.transform * glyph.transform(), unicode));
            }
            self.push(text);
        }
    }

    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.last_fill.clear();
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {
        self.last_fill.clear();
    }

    fn begin_marked_content(&mut self, tag: &[u8], properties: Option<&Dict<'_>>) {
        self.last_fill.clear();
        let actual = properties
            .and_then(|properties| properties.get::<PdfString<'_>>(b"ActualText"))
            .map(|text| text_string(&text));
        self.spans.push(match (actual, tag) {
            (Some(text), _) => Span::Actual(text),
            (None, b"ReversedChars") => Span::Reversed(Vec::new()),
            (None, _) => Span::Other,
        });
    }

    fn end_marked_content(&mut self) {
        self.last_fill.clear();
        match self.spans.pop() {
            Some(Span::Actual(text)) => self.push(text),
            Some(Span::Reversed(texts)) => {
                for text in texts.into_iter().rev() {
                    self.push(text);
                }
            }
            Some(Span::Other) | None => {}
        }
    }
}
