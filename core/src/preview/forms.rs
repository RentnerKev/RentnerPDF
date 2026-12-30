//! Form fields with the appearance that the PDF writer gives their widgets,
//! and the icons of notes.

use std::cell::RefCell;

use crate::display::{DisplayItem, DisplayPage};
use crate::error::Error;
use crate::forms::{FieldItem, Placed};
use crate::ir::{Field, FormField, FormRect};
use crate::layout::Prepared;
use crate::notes;
use crate::output::field_placements;
use crate::text::{TextContext, Typesetter};

use super::page::{PageWriter, rectangle};
use super::sink::op;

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

    /// Adds the fields of page `index`: those of its layout, then the ones
    /// with a place of their own. The notes are above them.
    pub(super) fn draw(
        &self,
        index: usize,
        page: &DisplayPage,
        out: &mut PageWriter<'_, '_>,
    ) -> Result<(), Error> {
        for area in &page.fields {
            self.field(&Placed::styled(area), out)?;
        }
        for (_, field) in self.placed.iter().filter(|(page, _)| *page == index) {
            self.field(&Placed::framed(field), out)?;
        }
        for area in &page.notes {
            out.comment(area);
            for item in notes::icon_items(area) {
                out.shape(&item)?;
            }
        }
        Ok(())
    }

    /// The field, cut at its rectangle like an appearance stream.
    fn field(&self, field: &Placed<'_>, out: &mut PageWriter<'_, '_>) -> Result<(), Error> {
        let FormRect {
            x,
            y,
            width,
            height,
        } = field.rect;
        let area = [x, y, width, height];
        out.ops.u8(op::PUSH_CLIP);
        out.ops.u8(0);
        out.ops.path(rectangle(area).as_ref());
        draw(field.frame((x, y)), out)?;
        let mark = match field.field {
            Field::Checkbox(checkbox) => Some((1, checkbox.checked)),
            Field::Radio(choice) => Some((2, choice.checked)),
            _ => None,
        };
        if mark.is_none_or(|(_, checked)| checked) {
            draw(field.items((x, y), &mut self.typesetter.borrow_mut())?, out)?;
        }
        out.ops.u8(op::POP);
        // The other kinds are only text on the page.
        let text = match field.field {
            Field::Text(text) if !text.password => Some(&text.value),
            _ => None,
        };
        if mark.is_none() && text.is_none() {
            return Ok(());
        }
        out.field_count += 1;
        let fields = &mut out.fields;
        fields.f32s(&area);
        fields.block(field.field.name().unwrap_or_default().as_bytes());
        fields.block(field.field.label().as_bytes());
        if let Some((kind, checked)) = mark {
            fields.u8(kind);
            fields.u8(u8::from(checked));
        } else if let Some(value) = text {
            fields.u8(0);
            fields.block(value.as_bytes());
        }
        Ok(())
    }
}

fn draw(items: Vec<FieldItem>, out: &mut PageWriter<'_, '_>) -> Result<(), Error> {
    for item in items {
        match item {
            FieldItem::Rect(rect) => out.shape(&DisplayItem::Rect(rect))?,
            FieldItem::Path(path) => out.shape(&DisplayItem::Path(Box::new(path)))?,
            FieldItem::Stroke(path) => out.shape(&DisplayItem::Stroke(Box::new(path)))?,
            FieldItem::Glyphs(run) => out.glyphs(&run.as_ref())?,
        }
    }
    Ok(())
}
