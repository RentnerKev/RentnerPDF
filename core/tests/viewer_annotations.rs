//! Highlights and comments that the viewer adds to a PDF. They must be at
//! the same place in the viewer and in hayro, an independent renderer, also
//! on rotated and cropped pages.
#![allow(
    clippy::unwrap_used,
    reason = "the synthetic fixtures and expected pixels are valid"
)]

mod common;

use common::pdf::{pdf_of, stream};
use common::raster::rasterize_page;
use hayro::RenderCache;
use rentnerpdf::geometry::Rect;
use rentnerpdf::viewer::{Document, Error};

const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [0; 3];
const YELLOW: [u8; 3] = [255, 222, 77];

enum Mark<'a> {
    Highlight(&'a [[f32; 5]]),
    Comment(f32, f32, &'a str),
}

fn encode(marks: &[(u32, Mark)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (page, mark) in marks {
        let (kind, numbers) = match mark {
            Mark::Highlight(boxes) => (0_u32, boxes.concat()),
            Mark::Comment(x, y, _) => (1, vec![*x, *y]),
        };
        out.extend(kind.to_le_bytes());
        out.extend(page.to_le_bytes());
        if let Mark::Highlight(boxes) = mark {
            out.extend((boxes.len() as u32).to_le_bytes());
        }
        out.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        if let Mark::Comment(_, _, text) = mark {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.as_bytes());
        }
    }
    out
}

/// One page with `content`. `page` are more entries of the page and
/// `objects` follow as object 5.
fn page_with(page: &str, content: &str, objects: &[&str]) -> Vec<u8> {
    let mut all = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R {page} >>").into_bytes(),
        stream("", content.as_bytes()),
    ];
    all.extend(objects.iter().map(|object| object.as_bytes().to_vec()));
    pdf_of(&all)
}

fn annotate(source: &[u8], marks: &[(u32, Mark)]) -> Result<Vec<u8>, Error> {
    Document::open(source.to_vec())
        .unwrap()
        .annotated_pdf(&encode(marks))
}

/// Checks pixels at points of the page, as both renderers show it.
#[track_caller]
fn assert_pixels(pdf: &[u8], expected: &[(f64, f64, [u8; 3])]) {
    const SCALE: f64 = 4.0;
    let independent = hayro::hayro_syntax::Pdf::new(pdf.to_vec()).expect("hayro opens the PDF");
    let independent = rasterize_page(&independent.pages()[0], &RenderCache::new(), SCALE as f32);
    let frame = Document::open(pdf.to_vec())
        .unwrap()
        .render_page(0, SCALE, None)
        .unwrap();
    assert_eq!(
        (independent.width, independent.height),
        (frame.width(), frame.height())
    );
    for &(x, y, color) in expected {
        let (column, row) = ((x * SCALE) as u32, (y * SCALE) as u32);
        let start = ((row * frame.width() + column) * 4) as usize;
        let own = &frame.rgba()[start..start + 3];
        let other = independent.pixel(column, row);
        for (name, pixel) in [("viewer", own), ("hayro", &other[..])] {
            assert!(
                pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2),
                "{name} has {pixel:?} instead of {color:?} at {x}, {y}"
            );
        }
    }
}

/// The page has a black square of 10 pt in the middle of the crop box.
fn turned(rotation: u16) -> Vec<u8> {
    page_with(
        &format!("/MediaBox [0 0 300 300] /CropBox [40 30 240 130] /Rotate {rotation}"),
        "0 g 135 75 10 10 re f",
        &[],
    )
}

#[test]
fn highlights_cover_the_same_lines_on_turned_pages() {
    for rotation in [0, 90, 180, 270] {
        let source = turned(rotation);
        let (width, height) = Document::open(source.clone())
            .unwrap()
            .page_size(0)
            .unwrap();
        let (x, y) = (width as f32 / 2.0, height as f32 / 2.0);
        // Two lines that overlap by 2 pt, and a line that runs upwards.
        let pdf = annotate(
            &source,
            &[(
                0,
                Mark::Highlight(&[
                    [x - 40.0, y - 10.0, 60.0, 12.0, 0.0],
                    [x - 40.0, y, 30.0, 12.0, 0.0],
                    [10.0, 60.0, 40.0, 12.0, -90.0],
                ]),
            )],
        )
        .unwrap();
        assert!(pdf.starts_with(&source), "the source stays as it is");
        let (x, y) = (width / 2.0, height / 2.0);
        assert_pixels(
            &pdf,
            &[
                (x, y - 2.0, BLACK),
                (x - 30.0, y - 5.0, YELLOW),
                (x - 30.0, y + 1.0, YELLOW),
                (x - 30.0, y + 11.0, YELLOW),
                (x + 15.0, y - 9.0, YELLOW),
                (x + 15.0, y + 5.0, WHITE),
                (x - 45.0, y, WHITE),
                (16.0, 22.0, YELLOW),
                (16.0, 58.0, YELLOW),
                (16.0, 18.0, WHITE),
                (24.0, 40.0, WHITE),
            ],
        );
    }
}

#[test]
fn the_size_of_a_unit_does_not_move_annotations() {
    // hayro does not know this entry, so only the viewer shows the page.
    let source = page_with("/MediaBox [0 0 100 60] /UserUnit 2 /Rotate 90", "", &[]);
    let marks = [
        (0, Mark::Highlight(&[[20.0, 100.0, 50.0, 12.0, 0.0]])),
        (0, Mark::Comment(60.0, 30.0, "Here")),
    ];
    let document = Document::open(annotate(&source, &marks).unwrap()).unwrap();
    let frame = document.render_page(0, 1.0, None).unwrap();
    let is_yellow = |x: u32, y: u32| {
        let start = ((y * frame.width() + x) * 4) as usize;
        frame.rgba()[start..start + 3] == YELLOW
    };
    let row: Vec<_> = (0..120).filter(|&x| is_yellow(x, 106)).collect();
    assert_eq!(row, (20..70).collect::<Vec<_>>());
    let column: Vec<_> = (0..200).filter(|&y| is_yellow(40, y)).collect();
    assert_eq!(column, (100..112).collect::<Vec<_>>());
    let comments = document.page_content(0).unwrap().comments;
    assert_eq!(comments[0].rect, Rect::new(60.0, 30.0, 80.0, 50.0));
}

#[test]
fn comments_stand_upright_and_keep_their_text() {
    let text = "Bitte prüfen: \u{20ac} 12,50?\n\n(Danke) \u{1f44d} \u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    for rotation in [0, 90, 180, 270] {
        let source = turned(rotation);
        let pdf = annotate(
            &source,
            &[
                (0, Mark::Comment(20.0, 30.0, text)),
                (0, Mark::Comment(1000.0, -5.0, "Corner")),
            ],
        )
        .unwrap();
        // The bubble, its tail at the lower left, and nothing beside the tail.
        assert_pixels(
            &pdf,
            &[
                (30.0, 43.2, YELLOW),
                (26.0, 45.5, YELLOW),
                (34.0, 47.5, WHITE),
                (22.5, 47.5, WHITE),
                (18.0, 40.0, WHITE),
            ],
        );
        let document = Document::open(pdf).unwrap();
        let (width, _) = document.page_size(0).unwrap();
        let comments = document.page_content(0).unwrap().comments;
        let found: Vec<_> = comments
            .iter()
            .map(|comment| {
                let rect = comment.rect;
                let sides = [rect.x0, rect.y0, rect.width(), rect.height()];
                (comment.text.as_str(), sides.map(f64::round))
            })
            .collect();
        assert_eq!(
            found,
            [
                (text, [20.0, 30.0, 20.0, 20.0]),
                ("Corner", [width - 20.0, 0.0, 20.0, 20.0])
            ]
        );
    }
}

#[test]
fn annotations_of_the_page_stay_in_their_order() {
    let link = "<< /Type /Annot /Subtype /Link /Rect [10 10 40 20] \
        /A << /S /URI /URI (https://example.com/) >> >>";
    let note = "<< /Type /Annot /Subtype /Text /Rect [50 10 60 20] /Contents (Old\\rnote) >>";
    for (entry, objects) in [
        ("/Annots [5 0 R 6 0 R % both\n]", vec![link, note]),
        ("/Annots 7 0 R", vec![link, note, "[5 0 R 6 0 R]"]),
        (&format!("/Annots [{link}{note}]"), vec![]),
    ] {
        let source = page_with(&format!("/MediaBox [0 0 100 100] {entry}"), "", &objects);
        let once = annotate(&source, &[(0, Mark::Comment(0.0, 0.0, "New"))]).unwrap();
        let pdf = annotate(&once, &[(0, Mark::Comment(40.0, 0.0, "Newer"))]).unwrap();
        let content = Document::open(pdf).unwrap().page_content(0).unwrap();
        assert_eq!(content.links.len(), 1, "{entry}");
        let texts: Vec<_> = content.comments.iter().map(|item| &item.text).collect();
        assert_eq!(texts, ["Old\nnote", "New", "Newer"], "{entry}");
    }
}

#[test]
fn long_comments_are_shown_up_to_the_limit_of_a_note() {
    const LIMIT: usize = 1024 * 1024;
    // The last one is in UTF-16, which has two bytes for each letter.
    for (length, prefix, letter, is_shown) in [
        (100_000, "", "a", true),
        (LIMIT, "", "a", true),
        (LIMIT + 1, "", "a", false),
        (100_000, "\\376\\377", "\\000a", true),
    ] {
        let text = letter.repeat(length);
        let note = format!("<< /Subtype /Text /Rect [10 10 20 20] /Contents ({prefix}{text}) >>");
        let source = page_with("/MediaBox [0 0 100 100] /Annots [5 0 R]", "", &[&note]);
        let content = Document::open(source).unwrap().page_content(0).unwrap();
        let shown: Vec<_> = content
            .comments
            .iter()
            .map(|item| item.text.len())
            .collect();
        assert_eq!(shown, if is_shown { vec![length] } else { vec![] });
    }
}

#[test]
fn hidden_and_empty_comments_are_left_out() {
    let source = page_with(
        "/MediaBox [0 0 100 100] /Annots [5 0 R 6 0 R 7 0 R 8 0 R]",
        "",
        &[
            "<< /Subtype /Text /Rect [10 10 20 20] /Contents (Hidden) /F 2 >>",
            "<< /Subtype /Highlight /Rect [10 10 20 20] /Contents ( ) >>",
            "<< /Subtype /FreeText /Rect [10 10 20 20] /Contents (Shown on the page) >>",
            "<< /Subtype /Highlight /Rect [10 10 20 20] /Contents (Mark) >>",
        ],
    );
    let content = Document::open(source).unwrap().page_content(0).unwrap();
    let texts: Vec<_> = content.comments.iter().map(|item| &item.text).collect();
    assert_eq!(texts, ["Mark"]);
}

#[test]
fn wrong_input_is_an_error() {
    let source = turned(0);
    assert_eq!(annotate(&source, &[]).unwrap(), source);
    assert_eq!(
        annotate(&source, &[(1, Mark::Comment(0.0, 0.0, "No page"))]),
        Err(Error::PageNotFound)
    );
    for mark in [
        Mark::Highlight(&[[0.0, 0.0, 0.0, 10.0, 0.0]]),
        Mark::Highlight(&[[f32::NAN, 0.0, 10.0, 10.0, 0.0]]),
        Mark::Comment(f32::INFINITY, 0.0, ""),
    ] {
        assert_eq!(annotate(&source, &[(0, mark)]), Err(Error::InvalidPdf));
    }
    assert_eq!(
        annotate(&source, &[(0, Mark::Highlight(&[]))]),
        Err(Error::Limit)
    );
    let long = "x".repeat(64 * 1024 + 1);
    assert_eq!(
        annotate(&source, &[(0, Mark::Comment(0.0, 0.0, &long))]),
        Err(Error::Limit)
    );
    let document = Document::open(source).unwrap();
    let bytes = encode(&[(0, Mark::Comment(1.0, 2.0, "Cut"))]);
    for end in 1..bytes.len() {
        assert_eq!(
            document.annotated_pdf(&bytes[..end]),
            Err(Error::InvalidPdf)
        );
    }
}
