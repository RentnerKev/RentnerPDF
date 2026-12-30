//! Notes: what they say, where they are and the icon that readers open.

use std::fmt::Display;
use std::sync::Arc;

use crate::display::{
    ContentKey, Fill, FillRule, FilledPath, LineCap, Segment, StrokedPath, VectorPath,
};
use crate::error::{Error, ErrorCode};
use crate::ir::NoteNode;
use crate::limits::Limits;
use crate::metadata;
use crate::pdf::metadata::DateTime;
use crate::style::{Color, parse_color};

/// Width and height of the icon in points.
pub(crate) const ICON_SIZE: f32 = 12.0;
/// The most text of one note, which is also the most that the viewer shows.
pub(crate) const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// The coordinates of the icon below are for this size.
const GRID: f32 = 20.0;
/// The comments of the viewer have this color too.
const COLOR: [f32; 3] = [1.0, 0.87, 0.3];
const LINES: Fill = Fill {
    r: 0.25,
    g: 0.2,
    b: 0.0,
    opacity: 1.0,
};
/// A speech bubble.
const BUBBLE: [(f32, f32); 7] = [
    (1.5, 14.5),
    (5.0, 14.5),
    (5.0, 18.5),
    (9.5, 14.5),
    (18.5, 14.5),
    (18.5, 1.5),
    (1.5, 1.5),
];
/// The heights of the two lines of text in the bubble.
const TEXT: [f32; 2] = [5.5, 10.0];

/// What a note says.
#[derive(Debug, PartialEq)]
pub(crate) struct NoteText {
    pub(crate) text: String,
    pub(crate) title: Option<String>,
    pub(crate) color: [f32; 3],
    pub(crate) date: Option<DateTime>,
}

/// The icon of a note on a page.
#[derive(Clone)]
pub(crate) struct NoteArea {
    pub(crate) x: f32,
    pub(crate) y: f32,
    /// The first note at the same place.
    pub(crate) group: u32,
    pub(crate) note: Arc<NoteText>,
    /// The note, whose structure element takes the annotation.
    pub(crate) key: ContentKey,
}

impl NoteText {
    /// `note`, which was validated.
    pub(crate) fn new(note: &NoteNode) -> Self {
        Self {
            text: line_feeds(&note.text),
            title: note.title.as_deref().map(line_feeds),
            color: note.color.as_deref().and_then(color).unwrap_or(COLOR),
            date: note.date.as_deref().and_then(metadata::date),
        }
    }
}

/// `text` with a line feed between its lines.
pub(crate) fn line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// An opaque color.
fn color(text: &str) -> Option<[f32; 3]> {
    match parse_color(text).ok()? {
        Color::Rgba(color) if color.a >= 1.0 => Some([color.r, color.g, color.b]),
        _ => None,
    }
}

/// Checks `note` at `path`.
pub(crate) fn validate(note: &NoteNode, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    let title = note.title.as_deref().unwrap_or_default();
    for (text, name) in [(note.text.as_str(), "text"), (title, "title")] {
        crate::text::check_text_bytes(text.len(), limits.max_text_bytes.min(MAX_TEXT_BYTES))
            .map_err(|error| error.at(format!("{path}.{name}")))?;
    }
    if note.text.trim().is_empty() {
        let error = Error::new(ErrorCode::InvalidDocument, "a note needs a text");
        return Err(error.at(format!("{path}.text")));
    }
    let max_color = limits.max_class_name_bytes;
    if note
        .color
        .as_ref()
        .is_some_and(|color| color.len() > max_color)
    {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("the color of a note exceeds {max_color} bytes"),
        )
        .at(format!("{path}.color")));
    }
    if let Some(text) = &note.color
        && color(text).is_none()
    {
        return Err(Error::new(
            ErrorCode::InvalidDocument,
            format!("`{text}` is not a CSS color without transparency, which a note needs"),
        )
        .at(format!("{path}.color")));
    }
    match &note.date {
        Some(date) => metadata::check_date(date, "the date of a note", &format!("{path}.date")),
        None => Ok(()),
    }
}

/// The items of the icon of a note.
#[cfg(any(feature = "live-preview", feature = "viewer"))]
pub(crate) fn icon_items(area: &NoteArea) -> impl Iterator<Item = crate::display::DisplayItem> {
    use crate::display::DisplayItem;

    let (bubble, lines) = icon(&area.note, area.x, area.y);
    let bubble = DisplayItem::Path(Box::new(bubble));
    let lines = lines.map(|line| DisplayItem::Stroke(Box::new(line)));
    std::iter::once(bubble).chain(lines)
}

/// The icon of a note with its top left corner at `x` and `y`: the bubble and
/// the lines above it.
pub(crate) fn icon(note: &NoteText, x: f32, y: f32) -> (FilledPath, [StrokedPath; 2]) {
    let scale = ICON_SIZE / GRID;
    let at = |(left, top): (f32, f32)| (x + left * scale, y + top * scale);
    let [first, rest @ ..] = BUBBLE.map(at);
    let mut bubble = vec![Segment::MoveTo(first.0, first.1)];
    bubble.extend(rest.map(|(x, y)| Segment::LineTo(x, y)));
    bubble.push(Segment::Close);
    let bubble = VectorPath { segments: bubble };
    let mut text = Vec::with_capacity(4);
    for top in TEXT {
        let (left, y) = at((5.0, top));
        let (right, _) = at((15.0, top));
        text.extend([Segment::MoveTo(left, y), Segment::LineTo(right, y)]);
    }
    let stroke = |path| StrokedPath {
        path,
        width: scale,
        fill: LINES,
        cap: LineCap::Round,
        dash: None,
    };
    let [r, g, b] = note.color;
    let fill = Fill {
        r,
        g,
        b,
        opacity: 1.0,
    };
    let outline = stroke(bubble.clone());
    let filled = FilledPath {
        path: bubble,
        rule: FillRule::NonZero,
        fill,
    };
    (filled, [outline, stroke(VectorPath { segments: text })])
}
