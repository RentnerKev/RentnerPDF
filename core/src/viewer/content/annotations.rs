//! Highlights and comments: those a revision adds to the pages of a PDF, and
//! the texts of those a page already has.

use std::collections::BTreeMap;
use std::io::Write as _;

use crate::geometry::{Affine, Point, Rect};
use crate::pdf::syntax::decode_text;
use crate::pdf::syntax::object::{Array, Dict, ObjRef, Object};

use super::input::Input;
use super::revision::{DictPatch, Revision, text};
use super::{Document, Error, MAX_COMMENT_BYTES, MAX_REGION_BYTES};

const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_ANNOTATIONS: usize = 4096;
const MAX_BOXES: usize = 4096;
const COLOR: &str = "1 0.87 0.3";
/// Width and height of the icon of a comment in viewer points.
const ICON_SIZE: f64 = 20.0;
/// A speech bubble with two lines of text.
const ICON: &str = "1 0.87 0.3 rg 0.25 0.2 0 RG 1 w 1 j 1 J \
1.5 5.5 m 5 5.5 l 5 1.5 l 9.5 5.5 l 18.5 5.5 l 18.5 18.5 l 1.5 18.5 l h B \
5 14.5 m 15 14.5 l 5 10 m 15 10 l S";
const HIDDEN: u32 = 1 | 2 | 32;

impl Document {
    /// Append a PDF revision with highlights and comments.
    ///
    /// The input contains the annotations as little-endian 32-bit integers
    /// and floats in viewer points. A highlight is 0, the zero-based page, the
    /// number of boxes and for each box x, y, width, height and the clockwise
    /// angle in degrees around x and y. A comment is 1, the page, x, y, the
    /// length of its text and the text in UTF-8.
    pub fn annotated_pdf(&self, annotations: &[u8]) -> Result<Vec<u8>, Error> {
        self.revised_pdf(|revision| annotate(self, annotations, revision))
    }
}

enum Annotation {
    Highlight(Vec<[f64; 5]>),
    Comment { x: f64, y: f64, text: String },
}

fn read(input: &mut Input<'_>) -> Result<(usize, Annotation), Error> {
    let kind = input.word()?;
    let page = input.word()?;
    let annotation = match kind {
        0 => {
            let count = input.word()?;
            if count == 0 || count > MAX_BOXES {
                return Err(Error::Limit);
            }
            let boxes = input.list(count, numbers)?;
            if boxes
                .iter()
                .any(|&[_, _, width, height, _]| width <= 0.0 || height <= 0.0)
            {
                return Err(Error::InvalidPdf);
            }
            Annotation::Highlight(boxes)
        }
        1 => {
            let [x, y] = numbers(input)?;
            let text = input.text()?;
            if text.len() > MAX_REGION_BYTES {
                return Err(Error::Limit);
            }
            Annotation::Comment { x, y, text }
        }
        _ => return Err(Error::InvalidPdf),
    };
    Ok((page, annotation))
}

fn numbers<const N: usize>(input: &mut Input<'_>) -> Result<[f64; N], Error> {
    let mut values = [0.0; N];
    for value in &mut values {
        *value = f64::from(input.number()?);
        if !value.is_finite() || value.abs() > 1.0e6 {
            return Err(Error::InvalidPdf);
        }
    }
    Ok(values)
}

/// Adds annotations, encoded as for [`Document::annotated_pdf`].
pub(in crate::viewer) fn annotate(
    document: &Document,
    annotations: &[u8],
    revision: &mut Revision,
) -> Result<(), Error> {
    if annotations.len() > MAX_INPUT_BYTES {
        return Err(Error::Limit);
    }
    let mut input = Input(annotations);
    let mut pages = BTreeMap::<usize, Vec<ObjRef>>::new();
    let mut icons = BTreeMap::new();
    let mut count = 0;
    while !input.0.is_empty() {
        count += 1;
        if count > MAX_ANNOTATIONS {
            return Err(Error::Limit);
        }
        let (index, annotation) = read(&mut input)?;
        let page = document
            .indexed
            .pages()
            .get(index)
            .ok_or(Error::PageNotFound)?;
        // From viewer points to the coordinates of the page.
        let transform = page.initial_transform(true).inverse();
        let mut body = b"<< /Type /Annot /F 4 ".to_vec();
        if let Some(page) = page.raw().owner() {
            let _ = write!(body, "/P {} {} R ", page.obj_number, page.generation);
        }
        let appearance = match annotation {
            Annotation::Highlight(boxes) => {
                let (entries, appearance) = highlight(transform, &boxes);
                body.extend_from_slice(&entries);
                revision.update.add(appearance)?
            }
            Annotation::Comment { x, y, text: value } => {
                let (width, height) = page.render_dimensions();
                let x = x.min(f64::from(width) - ICON_SIZE).max(0.0);
                let y = y.min(f64::from(height) - ICON_SIZE).max(0.0);
                let area = Rect::new(x, y, x + ICON_SIZE, y + ICON_SIZE);
                let _ = write!(body, "/Subtype /Text /Name /Comment /C [{COLOR}] /Rect ");
                rect(&mut body, transform.transform_rect_bbox(area));
                body.extend_from_slice(b" /Contents ");
                // ISO 32000-1, 12.5.2: a carriage return separates paragraphs.
                body.extend(text(&value.replace("\r\n", "\r").replace('\n', "\r")));
                match icons.get(&page.rotation()) {
                    Some(&icon) => icon,
                    None => {
                        let icon = revision.update.add(icon(transform))?;
                        icons.insert(page.rotation(), icon);
                        icon
                    }
                }
            }
        };
        let _ = write!(body, " /AP << /N {} 0 R >> >>", appearance.obj_number);
        let reference = revision.update.add(body)?;
        pages.entry(index).or_default().push(reference);
    }
    for (index, added) in pages {
        list_annotations(document, index, &added, revision)?;
    }
    Ok(())
}

/// Adds references to the annotations of a page.
fn list_annotations(
    document: &Document,
    index: usize,
    added: &[ObjRef],
    revision: &mut Revision,
) -> Result<(), Error> {
    let page = document
        .indexed
        .pages()
        .get(index)
        .ok_or(Error::PageNotFound)?
        .raw();
    let reference = page.owner().ok_or(Error::UnsupportedContent)?;
    // A damaged file can have the page inside another object.
    let object = document.indexed.xref().get::<Dict>(reference);
    if object.is_none_or(|object| object.data() != page.data()) {
        return Err(Error::UnsupportedContent);
    }
    let mut list = b"[".to_vec();
    if let Some(present) = page.get::<Array>(b"Annots") {
        list.extend_from_slice(present.data());
    }
    for annotation in added {
        let _ = write!(list, "\n{} 0 R", annotation.obj_number);
    }
    list.extend_from_slice(b"\n]");
    revision
        .patches
        .entry(reference)
        .or_insert_with(|| DictPatch::new(page.clone()))
        .set(b"Annots", list);
    Ok(())
}

/// The entries of the annotation and its appearance. One path for all boxes
/// keeps the color even where they overlap.
fn highlight(transform: Affine, boxes: &[[f64; 5]]) -> (Vec<u8>, Vec<u8>) {
    let mut content = format!("/M gs {COLOR} rg\n").into_bytes();
    let mut entries = format!("/Subtype /Highlight /C [{COLOR}] /QuadPoints [").into_bytes();
    let mut bounds: Option<Rect> = None;
    for &[x, y, width, height, angle] in boxes {
        let (sin, cos) = angle.to_radians().sin_cos();
        let corner = |along: f64, down: f64| {
            transform * Point::new(x + along * cos - down * sin, y + along * sin + down * cos)
        };
        let [start, end, below_end, below_start] = [
            corner(0.0, 0.0),
            corner(width, 0.0),
            corner(width, height),
            corner(0.0, height),
        ];
        // Readers expect this order rather than the one around the box.
        for point in [start, end, below_start, below_end] {
            let _ = write!(entries, "{:.3} {:.3} ", point.x, point.y);
        }
        for (point, operator) in [
            (start, "m"),
            (end, "l"),
            (below_end, "l"),
            (below_start, "l"),
        ] {
            let _ = write!(content, "{:.3} {:.3} {operator} ", point.x, point.y);
            let spot = Rect::from_points(point, point);
            bounds = Some(bounds.map_or(spot, |bounds| bounds.union(spot)));
        }
        content.extend_from_slice(b"h\n");
    }
    content.push(b'f');
    let bounds = bounds.unwrap_or_default();
    entries.extend_from_slice(b"] /Rect ");
    rect(&mut entries, bounds);
    let mut settings = b"/BBox ".to_vec();
    rect(&mut settings, bounds);
    settings.extend_from_slice(b" /Resources << /ExtGState << /M << /BM /Multiply >> >> >>");
    (entries, form(&settings, &content))
}

/// The icon of a comment, upright on a page that its viewer turns.
fn icon(transform: Affine) -> Vec<u8> {
    let [a, b, c, d, ..] = transform.as_coeffs();
    let scale = a.hypot(b);
    let mut settings = format!("/BBox [0 0 {ICON_SIZE} {ICON_SIZE}] /Matrix [").into_bytes();
    for value in [a, b, -c, -d] {
        // Adding zero turns -0 into 0.
        let _ = write!(settings, "{:.0} ", (value / scale).round() + 0.0);
    }
    settings.extend_from_slice(b"0 0]");
    form(&settings, ICON.as_bytes())
}

fn form(settings: &[u8], content: &[u8]) -> Vec<u8> {
    let mut body = b"<< /Type /XObject /Subtype /Form ".to_vec();
    body.extend_from_slice(settings);
    let _ = write!(body, " /Length {} >>\nstream\n", content.len());
    body.extend_from_slice(content);
    body.extend_from_slice(b"\nendstream");
    body
}

fn rect(out: &mut Vec<u8>, rect: Rect) {
    let _ = write!(
        out,
        "[{:.3} {:.3} {:.3} {:.3}]",
        rect.x0, rect.y0, rect.x1, rect.y1
    );
}

/// The text and rectangle of an annotation that comments on the page. Links
/// and fields describe themselves there, and a text box shows its text.
pub(super) fn comment(annotation: &Dict) -> Option<(String, Rect)> {
    let is_markup = [
        b"Text".as_slice(),
        b"Highlight",
        b"Underline",
        b"StrikeOut",
        b"Squiggly",
        b"Square",
        b"Circle",
        b"Ink",
        b"Caret",
        b"Stamp",
    ]
    .iter()
    .any(|kind| annotation.name_eq(b"Subtype", kind));
    if !is_markup || annotation.get::<u32>(b"F").unwrap_or(0) & HIDDEN != 0 {
        return None;
    }
    let Object::String(contents) = annotation.get(b"Contents")? else {
        return None;
    };
    // In UTF-16, a text has at most twice as many bytes as in UTF-8.
    if contents.len() / 2 > MAX_COMMENT_BYTES {
        return None;
    }
    let text = crate::notes::line_feeds(&decode_text(&contents));
    let rect = annotation.get::<crate::pdf::syntax::Rect>(b"Rect")?;
    let rect = Rect::new(rect.x0, rect.y0, rect.x1, rect.y1);
    (!text.trim().is_empty()).then_some((text, rect))
}
