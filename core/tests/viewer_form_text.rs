//! Filled form values in scripts whose glyphs depend on each other. The
//! appearances must look like the same text set by the engine, in the
//! viewer and in hayro, an independent renderer, and keep the exact value.
#![allow(
    clippy::unwrap_used,
    reason = "the synthetic fixtures and expected pixels are valid"
)]

mod common;

use common::extract::lines;
use common::pdf::{flate_stream, pdf_of};
use common::raster::rasterize_page;
use common::{engine_with, fixture};
use hayro::RenderCache;
use rentnerpdf::viewer::{Document, Error};

const SCALE: f32 = 8.0;
const ARABIC: &str = "fonts/NotoNaskhArabic-Regular.ttf";
const DEVANAGARI: &str = "fonts/NotoSansDevanagari-Subset.ttf";
const HEBREW: &str = "fonts/NotoSansHebrew-Regular.ttf";
const THAI: &str = "fonts/NotoSansThai-Regular.ttf";

/// A page of 240 by 120 pt with the text field `name` from 20 to 220 pt. It
/// is 24 pt high, or 70 pt with several lines. `fonts` are the entries of
/// the form's font resources and `objects` follow the field as object 5.
fn form_with(multiline: bool, fonts: &str, objects: &[Vec<u8>]) -> Vec<u8> {
    let (flags, bottom) = if multiline { (4096, 30) } else { (0, 76) };
    let mut all = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DR << /Font << {fonts} >> >> >> >>").into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 120] /Annots [4 0 R] >>".to_vec(),
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Ff {flags} /BS << /W 0 >> /Rect [20 {bottom} 220 100] >>").into_bytes(),
    ];
    all.extend_from_slice(objects);
    pdf_of(&all)
}

fn form(multiline: bool) -> Vec<u8> {
    form_with(multiline, "", &[])
}

fn edit(value: &str) -> Vec<u8> {
    ["name", value]
        .iter()
        .flat_map(|item| [&(item.len() as u32).to_le_bytes()[..], item.as_bytes()].concat())
        .collect()
}

fn try_fill(source: Vec<u8>, value: &str, fonts: &[&str]) -> Result<Vec<u8>, Error> {
    let fonts = fonts.iter().map(|font| fixture(font)).collect();
    Document::open(source)
        .unwrap()
        .filled_pdf_with_fonts(&edit(value), fonts)
}

#[track_caller]
fn fill(source: Vec<u8>, value: &str, fonts: &[&str]) -> Vec<u8> {
    try_fill(source, value, fonts).expect("a filled form")
}

#[test]
fn web_fonts_fill_like_the_fonts_inside() {
    let plain = fill(form(false), "שלום", &[HEBREW]);
    for packed in [
        "fonts/web/NotoSansHebrew-Regular.woff2",
        "fonts/web/NotoSansHebrew-Regular.woff",
    ] {
        assert!(fill(form(false), "שלום", &[packed]) == plain, "{packed}");
    }
    let mut damaged = fixture("fonts/web/NotoSansHebrew-Regular.woff2");
    damaged.pop();
    let filled = Document::open(form(false))
        .unwrap()
        .filled_pdf_with_fonts(&edit("שלום"), vec![damaged]);
    assert!(matches!(filled, Err(Error::UnsupportedFont)));
}

/// `text` on a page of its own, in the font size of the field.
fn set_by_the_engine(text: &str, font: &str) -> Vec<u8> {
    let input = serde_json::json!({
        "v": 1,
        "pages": [{
            "size": { "width": 240, "height": 120 },
            "children": [{
                "t": "text", "text": text, "className": "absolute top-[20pt] left-[24pt] text-[12pt]",
            }],
        }],
    });
    engine_with(vec![fixture(font)], Vec::new())
        .render(input.to_string().as_bytes())
        .unwrap()
}

/// The dark pixels of a page, cut to their bounds.
struct Ink {
    left: f32,
    right: f32,
    rows: Vec<Vec<bool>>,
}

impl Ink {
    fn new(width: usize, dark: Vec<bool>) -> Self {
        let rows: Vec<_> = dark.chunks(width).collect();
        let used = |column: usize| rows.iter().any(|row| row[column]);
        let left = (0..width).find(|&column| used(column)).expect("ink");
        let right = (0..width).rfind(|&column| used(column)).unwrap() + 1;
        let top = rows.iter().position(|row| row.contains(&true)).unwrap();
        let bottom = rows.iter().rposition(|row| row.contains(&true)).unwrap() + 1;
        Self {
            left: left as f32 / SCALE,
            right: right as f32 / SCALE,
            rows: rows[top..bottom]
                .iter()
                .map(|row| row[left..right].to_vec())
                .collect(),
        }
    }

    fn hayro(pdf: &[u8]) -> Self {
        let pdf = hayro::hayro_syntax::Pdf::new(pdf.to_vec()).expect("hayro opens the PDF");
        let raster = rasterize_page(&pdf.pages()[0], &RenderCache::new(), SCALE);
        let dark = raster.rgb.chunks(3).map(|rgb| rgb[1] < 128).collect();
        Self::new(raster.width as usize, dark)
    }

    fn viewer(pdf: &[u8]) -> Self {
        let document = Document::open(pdf.to_vec()).unwrap();
        let frame = document.render_page(0, SCALE.into(), None).unwrap();
        let dark = frame.rgba().chunks(4).map(|rgba| rgba[1] < 128).collect();
        Self::new(frame.width() as usize, dark)
    }

    fn at(&self, row: isize, column: isize) -> bool {
        let row = usize::try_from(row).ok().and_then(|row| self.rows.get(row));
        usize::try_from(column)
            .ok()
            .and_then(|column| row?.get(column).copied())
            .unwrap_or(false)
    }

    /// The share of the ink that both have, with `other` moved by at most
    /// a pixel: the two texts start at different fractions of one.
    fn overlap(&self, other: &Self) -> f32 {
        let height = self.rows.len().max(other.rows.len()) as isize;
        let width = self.rows[0].len().max(other.rows[0].len()) as isize;
        (-1..=1)
            .flat_map(|down| (-1..=1).map(move |right| (down, right)))
            .map(|(down, right)| {
                let (mut both, mut any) = (0, 0);
                for row in -1..=height {
                    for column in -1..=width {
                        let pair = (self.at(row, column), other.at(row + down, column + right));
                        both += usize::from(pair.0 && pair.1);
                        any += usize::from(pair.0 || pair.1);
                    }
                }
                both as f32 / any as f32
            })
            .fold(0.0, f32::max)
    }
}

#[test]
fn shaped_values_look_like_text_set_by_the_engine() {
    for (value, font) in [
        ("مرحبا بالعالم", ARABIC),
        ("مُحَمَّد", ARABIC),
        ("فاتورة 42", ARABIC),
        ("हिन्दी", DEVANAGARI),
        ("שָׁלוֹם", HEBREW),
        ("ที่นี่", THAI),
    ] {
        let filled = fill(form(false), value, &[font]);
        let expected = set_by_the_engine(value, font);
        for (renderer, actual, expected) in [
            ("hayro", Ink::hayro(&filled), Ink::hayro(&expected)),
            ("viewer", Ink::viewer(&filled), Ink::viewer(&expected)),
        ] {
            let overlap = actual.overlap(&expected);
            assert!(overlap > 0.85, "{value} in {renderer}: {overlap}");
        }
    }
}

#[test]
fn letters_that_do_not_join_look_different() {
    // The comparison above must notice one glyph per character.
    let joined = Ink::hayro(&fill(form(false), "مرحبا", &[ARABIC]));
    let single = Ink::hayro(&fill(
        form(false),
        "م\u{200c}ر\u{200c}ح\u{200c}ب\u{200c}ا",
        &[ARABIC],
    ));
    assert!(joined.overlap(&single) < 0.6);
}

#[test]
fn right_to_left_values_start_at_the_right_edge() {
    let left = Ink::hayro(&fill(form(false), "हिन्दी", &[DEVANAGARI]));
    assert!(left.left < 26.0 && left.right < 100.0);
    let right = Ink::hayro(&fill(form(false), "مرحبا", &[ARABIC]));
    assert!(right.right > 214.0 && right.left > 140.0);
}

#[test]
fn shaped_values_keep_their_exact_text() {
    for (value, font) in [
        ("مرحبا بالعالم", ARABIC),
        ("مُحَمَّد", ARABIC),
        ("हिन्दी", DEVANAGARI),
        ("שָׁלוֹם", HEBREW),
        ("ที่นี่", THAI),
        ("Z\u{308}oe", "fonts/OpenSans-Variable-Subset.ttf"),
    ] {
        let filled = fill(form(false), value, &[font]);
        assert_eq!(lines(&filled), [value]);
        let reopened = Document::open(filled).unwrap();
        let content = reopened.page_content(0).unwrap();
        assert_eq!(content.fields[0].value, value);
        let regions: Vec<_> = content.text.iter().map(|region| &region.text).collect();
        assert_eq!(regions, [value]);
    }
}

#[test]
fn several_lines_wrap_at_the_shaped_width() {
    let value = "هذا نص عربي طويل يحتاج إلى أكثر من سطر واحد في هذا الحقل\nسطر";
    let filled = fill(form(true), value, &[ARABIC]);
    let shown = lines(&filled);
    assert!(shown.len() > 2, "{shown:?}");
    assert_eq!(shown.last().map(String::as_str), Some("سطر"));
    assert_eq!(
        shown.join(" ").split_whitespace().collect::<Vec<_>>(),
        value.split_whitespace().collect::<Vec<_>>()
    );
    let ink = Ink::hayro(&filled);
    assert!(
        ink.left >= 21.0 && ink.right <= 219.0,
        "{} to {}",
        ink.left,
        ink.right
    );
    let document = Document::open(filled).unwrap();
    assert_eq!(document.page_content(0).unwrap().fields[0].value, value);
}

/// Objects 5 to 7: a TrueType font named `name` with its whole program.
fn complete_font(name: &str, font: &str) -> Vec<Vec<u8>> {
    vec![
        format!("<< /Type /Font /Subtype /TrueType /BaseFont /{name} /FontDescriptor 6 0 R >>")
            .into_bytes(),
        format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontFile2 7 0 R >>")
            .into_bytes(),
        flate_stream("", &fixture(font)),
    ]
}

#[test]
fn a_font_embedded_as_a_whole_shapes_values() {
    let source = |name| form_with(false, "/F1 5 0 R", &complete_font(name, ARABIC));
    let filled = fill(source("NotoNaskhArabic"), "مرحبا", &[]);
    let expected = set_by_the_engine("مرحبا", ARABIC);
    assert!(Ink::hayro(&filled).overlap(&Ink::hayro(&expected)) > 0.85);
    // The name says that the program is only a part.
    assert_eq!(
        try_fill(source("ABCDEF+NotoNaskhArabic"), "مرحبا", &[]),
        Err(Error::MissingFormGlyph)
    );
}

#[test]
fn values_without_a_font_keep_the_clear_error() {
    for (value, fonts) in [
        ("مرحبا", &[][..]),
        ("हिन्दी", &[]),
        ("हिन्दी", &[ARABIC]),
        ("漢字", &[ARABIC]),
    ] {
        assert_eq!(
            try_fill(form(false), value, fonts),
            Err(Error::MissingFormGlyph),
            "{value}"
        );
    }
    let damaged = Document::open(form(false))
        .unwrap()
        .filled_pdf_with_fonts(&edit("مرحبا"), vec![b"no font".to_vec()]);
    assert_eq!(damaged, Err(Error::UnsupportedFont));
}

#[test]
fn supplied_fonts_show_characters_that_no_other_font_has() {
    let font = "fonts/NotoSansCJKjp-Subset.otf";
    let filled = fill(form(false), "漢字", &[font]);
    assert_eq!(lines(&filled), ["漢字"]);
    let expected = set_by_the_engine("漢字", font);
    assert!(Ink::hayro(&filled).overlap(&Ink::hayro(&expected)) > 0.85);
}

#[test]
fn text_without_shaping_is_the_same_with_supplied_fonts() {
    for value in ["Zoë Example", "Łukasz Γ"] {
        assert_eq!(
            fill(form(false), value, &[]),
            fill(form(false), value, &[ARABIC])
        );
    }
}
