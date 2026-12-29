//! What a filled field takes over from its dictionary: the style of the text,
//! the colors of its box, hidden passwords and several values of a list.

use rentnerpdf::pdf::syntax::Pdf;
use rentnerpdf::pdf::syntax::object::{Array, Dict, ObjRef, Object};
use rentnerpdf::viewer::{Document, Error, Frame};

use super::{form_updates, make_pdf_with_catalog, pixel, standard_font};

/// A gray page of 200 by 100 pt with one field from 20 to 180 pt, 40 pt high.
fn form(field: &str, defaults: &str) -> Document {
    let widget = format!("<< /Subtype /Widget /T (f) /Rect [20 30 180 70] {field} >>");
    let pdf = make_pdf_with_catalog(
        1,
        "/MediaBox [0 0 200 100] /Annots [5 0 R]",
        "0.5 g 0 0 200 100 re f",
        &[&widget],
        &format!("/AcroForm << /Fields [5 0 R] {defaults} >>"),
    );
    Document::open(pdf).unwrap()
}

fn fill(document: &Document, value: &str) -> Vec<u8> {
    document.filled_pdf(&form_updates(&[("f", value)])).unwrap()
}

fn render(pdf: Vec<u8>) -> Frame {
    let document = Document::open(pdf).unwrap();
    document.add_standard_font(0, standard_font(0)).unwrap();
    document.render_page(0, 2.0, None).unwrap()
}

/// The first and the last column and row, in points, with a pixel for which
/// `is_part` holds.
fn bounds(frame: &Frame, is_part: impl Fn([u8; 4]) -> bool) -> Option<[u32; 4]> {
    let mut bounds: Option<[u32; 4]> = None;
    for y in 0..frame.height() {
        for x in 0..frame.width() {
            if is_part(pixel(frame, x, y)) {
                let [left, right, top, bottom] = bounds.unwrap_or([x, x, y, y]);
                bounds = Some([left.min(x), right.max(x), top.min(y), bottom.max(y)]);
            }
        }
    }
    bounds.map(|bounds| bounds.map(|value| value / 2))
}

fn is_black([r, g, b, _]: [u8; 4]) -> bool {
    r < 60 && g < 60 && b < 60
}

fn is_red([r, g, b, _]: [u8; 4]) -> bool {
    r > 200 && g < 60 && b < 60
}

#[test]
fn the_text_takes_the_size_color_and_side_of_the_field() {
    let text = "/FT /Tx /MK << >>";
    let shown = |field: &str, defaults: &str| {
        bounds(&render(fill(&form(field, defaults), "HHHH")), is_red).expect("red text")
    };
    let [left, right, top, bottom] = shown(&format!("{text} /DA (/Helv 20 Tf 1 0 0 rg)"), "");
    assert!((21..=24).contains(&left), "{left}");
    // The capitals of Helvetica are 0.72 em high.
    assert!((13..=15).contains(&(bottom - top)), "{top} to {bottom}");
    let width = right - left;

    for (quadding, expected) in [(1, 100 - width / 2), (2, 177 - width)] {
        let field = format!("{text} /DA (1 0 0 rg/Helv 20 Tf) /Q {quadding}");
        let [left, ..] = shown(&field, "");
        assert!(left.abs_diff(expected) <= 2, "{quadding}: {left}");
        // The form has the defaults of its fields.
        let defaults = format!("/DA (1 0 0 rg /Helv 20 Tf) /Q {quadding}");
        assert_eq!(shown(text, &defaults)[0], left);
    }

    // Without a size, the text fits into the field.
    let [_, _, top, bottom] = shown(&format!("{text} /DA (0 1 1 0 k /Helv 0 Tf)"), "");
    assert!((7..=9).contains(&(bottom - top)), "{top} to {bottom}");
}

#[test]
fn every_line_has_the_side_of_the_field() {
    let field = "/FT /Tx /Ff 4096 /MK << >> /DA (1 0 0 rg /Helv 12 Tf) /Q 2";
    let one = bounds(&render(fill(&form(field, ""), "HH")), is_red).expect("one line");
    let two = bounds(&render(fill(&form(field, ""), "HHHH\nHH")), is_red).expect("two lines");
    assert_eq!(one[1], two[1]);
    assert!(two[0] < one[0] && two[3] > one[3] + 10, "{one:?} {two:?}");
}

#[test]
fn only_the_colors_of_the_dictionary_are_drawn() {
    let gray = [128, 128, 128, 255];
    let corner = |field: &str| {
        let frame = render(fill(&form(field, ""), "H"));
        pixel(&frame, 340, 100)
    };
    assert_eq!(corner("/FT /Tx /MK << >>"), gray);
    assert_eq!(corner("/FT /Tx /MK << /BG [0 0 1] >>"), [0, 0, 255, 255]);
    // Nothing says whether the page shows the field.
    assert_eq!(corner("/FT /Tx"), [255; 4]);
}

#[test]
fn a_damaged_style_falls_back_to_black_text() {
    for appearance in [
        "(0 0 0 0 0 rg g /Helv Tf)",
        "(nan nan nan rg inf 1 Tf /Helv -3 Tf)",
        "(\\377 1 0 0 \\376 rg)",
        "(1 0 rg /1 0 0 rg)",
        "7",
        "()",
    ] {
        let field = format!("/FT /Tx /MK << >> /DA {appearance} /Q /Left");
        let frame = render(fill(&form(&field, ""), "HHHH"));
        let text = bounds(&frame, is_black);
        let [left, _, top, bottom] = text.expect("text");
        assert!((21..=24).contains(&left), "{appearance}: {left}");
        assert!((7..=9).contains(&(bottom - top)), "{appearance}");
    }
}

#[test]
fn a_style_is_read_as_operators() {
    let shown = |appearance: &str| {
        let field = format!("/FT /Tx /MK << >> /DA ({appearance})");
        let frame = render(fill(&form(&field, ""), "HH"));
        (bounds(&frame, is_red), bounds(&frame, is_black))
    };
    let red = shown("/Helv 20 Tf 1 0 0 rg");
    assert!(red.0.is_some());
    // A number can be the name of a font, and a comment is not a style.
    assert_eq!(shown("/1 20 Tf 1 0 0 rg"), red);
    assert_eq!(shown("1 0 0 rg % 0 g\n/Helv 20 Tf"), red);
    let black = shown("/Helv 20 Tf 0 g % 1 0 0 rg");
    assert_eq!((black.0, black.1), (None, red.0));
}

#[test]
fn a_password_with_several_lines_stays_hidden() {
    let field = "/FT /Tx /Ff 12288 /MK << >>";
    let filled = fill(&form(field, ""), "a b");
    let content = Document::open(filled).unwrap().page_content(0).unwrap();
    assert_eq!(content.text[0].text, "•••");
}

#[test]
fn a_new_password_is_saved_and_drawn_as_dots() {
    let field = "/FT /Tx /Ff 8192 /V (old) /MK << >>";
    let filled = fill(&form(field, ""), "sécret");
    let document = Document::open(filled.clone()).unwrap();
    let content = document.page_content(0).unwrap();
    assert!(content.fields[0].password && !content.fields[0].read_only);
    assert_eq!(content.fields[0].value, "");
    assert_eq!(content.text[0].text, "••••••");
    let pdf = Pdf::new(filled).unwrap();
    let Some(Object::String(value)) = widget(&pdf).get(b"V") else {
        panic!("a text");
    };
    assert!(value.starts_with(&[0xFE, 0xFF, 0, b's', 0, 0xE9]));
}

fn widget(pdf: &Pdf) -> Dict {
    let reference = ObjRef {
        obj_number: 5,
        generation: 0,
    };
    pdf.xref().get(reference).unwrap()
}

#[test]
fn a_list_takes_several_values() {
    const MULTIPLE: &str =
        "/FT /Ch /Ff 2097152 /Opt [(One) [(2) (Two)] (Three)] /V [(One) (2)] /MK << >>";
    let document = form(MULTIPLE, "");
    let field = &document.page_content(0).unwrap().fields[0];
    assert!(field.multiple && field.list && !field.read_only);
    assert_eq!(field.value, "One\n2");

    let highlighted = |pdf: Vec<u8>| {
        let is_blue = |[r, _, b, _]: [u8; 4]| b == 255 && (190..=210).contains(&r);
        bounds(&render(pdf), is_blue).map(|[_, _, top, bottom]| bottom - top)
    };
    // The order and repetitions of the values do not matter.
    for (value, saved, indices) in [
        ("Three\nOne\nThree", "One\nThree", vec![0, 2]),
        ("2\n2", "2", vec![1]),
        ("", "", vec![]),
    ] {
        let filled = fill(&document, value);
        let reopened = Document::open(filled.clone()).unwrap();
        assert_eq!(reopened.page_content(0).unwrap().fields[0].value, saved);
        let pdf = Pdf::new(filled.clone()).unwrap();
        let selected = widget(&pdf).get::<Array>(b"I");
        let selected = selected.map(|indices| indices.iter::<i32>().collect::<Vec<_>>());
        assert_eq!(selected.unwrap_or_default(), indices);
        assert_eq!(highlighted(filled).is_some(), !indices.is_empty());
    }
    let one = highlighted(fill(&document, "2"));
    let all = highlighted(fill(&document, "One\n2\nThree"));
    assert!(all > one.map(|height| height * 2), "{one:?} {all:?}");

    let unknown = document.filled_pdf(&form_updates(&[("f", "One\nFour")]));
    assert!(matches!(unknown, Err(Error::UnsupportedContent)));

    // Such an option cannot be one of several lines.
    let ambiguous = form(&MULTIPLE.replace("(Three)", "(Th\\nree)"), "");
    assert!(ambiguous.page_content(0).unwrap().fields[0].read_only);
}

#[test]
fn a_list_with_an_empty_value_cannot_be_changed_if_it_takes_several() {
    for (flags, is_read_only) in [(1 << 21, true), (0, false)] {
        let field = format!("/FT /Ch /Ff {flags} /Opt [[() (None)] (One)] /MK << >>");
        let content = form(&field, "").page_content(0).unwrap();
        assert_eq!(content.fields[0].read_only, is_read_only);
    }
}

#[test]
fn a_list_for_one_value_reads_the_first_of_several() {
    let field = "/FT /Ch /Opt [(One) (Two)] /V [(Two) (One)]";
    let field = &form(field, "").page_content(0).unwrap().fields[0];
    assert!(!field.multiple && !field.read_only);
    assert_eq!(field.value, "Two");
}
