//! Form fields with the appearance that the PDF writer gives their widgets.

use std::cell::RefCell;

use crate::display::{Fill, LineCap, LineJoin, Segment, VectorPath};
use crate::error::Error;
use crate::ir::{FormField, FormRect};
use crate::layout::Prepared;
use crate::output::{field_placements, field_text_size, vector_path};
use crate::text::{ParagraphStyle, TextContext, Typesetter};

use super::graphic;
use super::page::{PageWriter, rectangle};
use super::sink::op;

const BLACK: Fill = gray(0.0);
const WHITE: Fill = gray(1.0);

const fn gray(value: f32) -> Fill {
    Fill {
        r: value,
        g: value,
        b: value,
        opacity: 1.0,
    }
}

/// The fields of a document by page.
pub(super) struct Fields<'a> {
    placed: Vec<(usize, &'a FormField)>,
    typesetter: RefCell<Typesetter<'a>>,
}

impl<'a> Fields<'a> {
    /// # Errors
    ///
    /// The errors of the export for fields outside of their page.
    pub(super) fn new(
        fields: &'a [FormField],
        layout: &Prepared,
        text: TextContext<'a>,
    ) -> Result<Self, Error> {
        Ok(Self {
            placed: field_placements(fields, layout.page_count(), |index| layout.page_size(index))?,
            typesetter: RefCell::new(Typesetter::new(text)),
        })
    }

    /// Adds the fields of page `index`.
    pub(super) fn draw(&self, index: usize, page: &mut PageWriter<'_, '_>) -> Result<(), Error> {
        let fields = self.placed.iter().filter(|(page, _)| *page == index);
        for (_, field) in fields {
            let (name, label, _, rect) = field.placement();
            page.field_count += 1;
            page.fields.f32s(&[rect.x, rect.y, rect.width, rect.height]);
            page.fields.block(name.as_bytes());
            page.fields.block(label.as_bytes());
            self.frame(page, rect);
            match field {
                FormField::Text { value, .. } => {
                    page.fields.u8(0);
                    page.fields.block(value.as_bytes());
                    self.value(page, rect, value)?;
                }
                FormField::Checkbox { checked, .. } => {
                    page.fields.u8(1);
                    page.fields.u8(u8::from(*checked));
                    if *checked {
                        check(page, rect);
                    }
                }
            }
            page.ops.u8(op::POP);
        }
        Ok(())
    }

    /// The white box with its border, cut at the field like an appearance
    /// stream. The clip stays open for the content.
    fn frame(&self, page: &mut PageWriter<'_, '_>, rect: FormRect) {
        let area = [rect.x, rect.y, rect.width, rect.height];
        let path = rectangle(area);
        page.ops.u8(op::PUSH_CLIP);
        page.ops.u8(0);
        page.ops.path(path.as_ref());
        page.ops.u8(op::RECT);
        page.ops.f32s(&area);
        page.ops.fill(WHITE);
        stroke(page, rect.width.min(rect.height).min(1.5), path.as_ref());
    }

    fn value(
        &self,
        page: &mut PageWriter<'_, '_>,
        rect: FormRect,
        value: &str,
    ) -> Result<(), Error> {
        if value.is_empty() {
            return Ok(());
        }
        let style = ParagraphStyle {
            font_size: field_text_size(rect.height),
            ..ParagraphStyle::default()
        };
        let (shaped, line) = self.typesetter.borrow_mut().shape_line(value, &style)?;
        let x = rect.x + (rect.width * 0.1).min(3.0);
        let baseline = rect.y + (rect.height - line.height()) * 0.5 + line.baseline();
        for run in shaped.paragraph.glyph_runs(&line, x, baseline, BLACK)? {
            page.glyphs(&run.as_ref())?;
        }
        Ok(())
    }
}

fn check(page: &mut PageWriter<'_, '_>, rect: FormRect) {
    let at = |x: f32, y: f32| (rect.x + x * rect.width, rect.y + y * rect.height);
    let (start, corner, end) = (at(0.18, 0.5), at(0.4, 0.73), at(0.82, 0.25));
    let path = vector_path(&VectorPath {
        segments: vec![
            Segment::MoveTo(start.0, start.1),
            Segment::LineTo(corner.0, corner.1),
            Segment::LineTo(end.0, end.1),
        ],
    });
    stroke(page, rect.width.min(rect.height) * 0.12, path.as_ref());
}

/// A stroke with the PDF's initial line style.
fn stroke(page: &mut PageWriter<'_, '_>, width: f32, path: Option<&crate::geometry::BezPath>) {
    page.ops.u8(op::STROKE);
    graphic::stroke_style(
        &mut page.ops,
        width,
        LineCap::Butt,
        LineJoin::Miter,
        10.0,
        None,
    );
    page.ops.fill(BLACK);
    page.ops.path(path);
}
