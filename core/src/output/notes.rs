//! Notes: annotations with an icon as their appearance.

use super::forms::draw_items;
use super::geom::Rect;
use super::vector::Fonts;
use crate::error::{Error, ErrorCode};
use crate::forms::FieldItem;
use crate::notes::{self, ICON_SIZE, NoteArea};
use crate::pdf::Surface;
use crate::pdf::annotation::{Annotation, NoteAnnotation};

/// The surface of the page draws the icon, so the page must not be finished.
pub(super) fn annotation(
    area: &NoteArea,
    surface: &mut Surface<'_>,
    fonts: &mut Fonts<'_>,
) -> Result<Annotation, Error> {
    let square = |x, y| {
        Rect::from_xywh(x, y, ICON_SIZE, ICON_SIZE)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "a note is outside of its page"))
    };
    let (rect, bounds) = (square(area.x, area.y)?, square(0.0, 0.0)?);
    let mut builder = surface.stream_builder();
    let mut inner = builder.surface_with_bbox(bounds.to_pdf());
    let (bubble, [outline, lines]) = notes::icon(&area.note, 0.0, 0.0);
    let items = [
        FieldItem::Path(bubble),
        FieldItem::Stroke(outline),
        FieldItem::Stroke(lines),
    ];
    draw_items(&mut inner, &items, fonts)?;
    inner.finish();
    let note = NoteAnnotation {
        rect: rect.to_pdf(),
        appearance: builder.finish(),
        text: area.note.text.clone(),
        title: area.note.title.clone(),
        color: area.note.color,
        date: area.note.date,
    };
    Ok(note.into())
}
