//! What the fields of a form show, for the PDF and for a live preview.

use std::fmt::Display;
use std::sync::Arc;

use crate::display::{
    ContentKey, Fill, FillRule, FilledPath, FilledRect, GlyphRun, LineCap, Segment, StrokedPath,
    VectorPath,
};
use crate::error::Error;
use crate::ir::{Document, Field, FieldOption, FormField, FormRect, Node, TableChild};
use crate::table::row_cells;
use crate::text::{
    ParagraphStyle, TextAlign, TextDirection, TextWrapMode, Typesetter, WhiteSpaceCollapse,
};

const BLACK: Fill = gray(0.0);
const WHITE: Fill = gray(1.0);
const BUTTON: Fill = gray(0.9);
/// The background of the selected options of a list, like in PDF readers.
const SELECTED: Fill = Fill {
    r: 0.6,
    g: 0.757,
    b: 0.855,
    opacity: 1.0,
};
/// The space that readers keep between the sides of a field and its text.
pub(crate) const TEXT_INSET: f32 = 2.0;
/// The largest text of a field whose rectangle decides about its size.
const MAX_FRAMED_TEXT: f32 = 12.0;

const fn gray(value: f32) -> Fill {
    Fill {
        r: value,
        g: value,
        b: value,
        opacity: 1.0,
    }
}

/// A field in the layout with the style of its text.
#[derive(Debug)]
pub(crate) struct FieldBox {
    pub(crate) field: Field,
    pub(crate) text: ParagraphStyle,
    pub(crate) fill: Fill,
}

/// Where a field is on a page: the part of a box that readers make
/// interactive.
#[derive(Debug, Clone)]
pub(crate) struct FieldArea {
    pub(crate) rect: FormRect,
    /// The place of the text on the page.
    pub(crate) content: FormRect,
    pub(crate) field: Arc<FieldBox>,
    /// The box whose structure element takes the widget.
    pub(crate) key: ContentKey,
}

/// A field on a page of the finished document.
pub(crate) struct Placed<'a> {
    pub(crate) field: &'a Field,
    pub(crate) rect: FormRect,
    pub(crate) look: Look<'a>,
    pub(crate) key: Option<ContentKey>,
}

/// How a field looks. The places are relative to its rectangle.
pub(crate) enum Look<'a> {
    /// With a white background and a black border.
    Framed,
    /// On top of a box of the layout, which has the background and borders.
    Styled {
        content: FormRect,
        style: &'a FieldBox,
    },
}

/// Something that a field shows, relative to its rectangle.
pub(crate) enum FieldItem {
    Rect(FilledRect),
    Path(FilledPath),
    Stroke(StrokedPath),
    Glyphs(GlyphRun),
}

impl<'a> Placed<'a> {
    pub(crate) fn framed(field: &'a FormField) -> Self {
        Self {
            field: &field.field,
            rect: field.rect,
            look: Look::Framed,
            key: None,
        }
    }

    pub(crate) fn styled(area: &'a FieldArea) -> Self {
        let FormRect { x, y, .. } = area.rect;
        Self {
            field: &area.field.field,
            rect: area.rect,
            look: Look::Styled {
                content: FormRect {
                    x: area.content.x - x,
                    y: area.content.y - y,
                    ..area.content
                },
                style: &area.field,
            },
            key: Some(area.key),
        }
    }

    /// The size and color of the text that is typed into the field.
    pub(crate) fn typed_text(&self) -> (f32, Fill) {
        match &self.look {
            Look::Framed => (framed_text_size(self.field, self.rect.height), BLACK),
            Look::Styled { style, .. } => (style.text.font_size, style.fill),
        }
    }

    pub(crate) fn alignment(&self) -> TextAlign {
        let (align, direction) = match &self.look {
            Look::Framed => return TextAlign::Left,
            Look::Styled { style, .. } => (style.text.text_align, style.text.direction),
        };
        let is_rtl = direction == TextDirection::Rtl;
        match align {
            TextAlign::Start | TextAlign::Justify if is_rtl => TextAlign::Right,
            TextAlign::End if !is_rtl => TextAlign::Right,
            TextAlign::Right => TextAlign::Right,
            TextAlign::Center => TextAlign::Center,
            _ => TextAlign::Left,
        }
    }

    /// What the field shows; for a box to tick or select, its mark.
    /// `origin` is the place of the top left corner of the field.
    pub(crate) fn items(
        &self,
        origin: (f32, f32),
        typesetter: &mut Typesetter<'_>,
    ) -> Result<Vec<FieldItem>, Error> {
        match self.field {
            Field::Text(text) if text.password => {
                let dots = "\u{2022}".repeat(text.value.chars().count());
                self.line(&dots, origin, typesetter)
            }
            Field::Text(text) if text.multiline => self.lines(&text.value, origin, typesetter),
            Field::Text(text) => self.line(&text.value, origin, typesetter),
            Field::Checkbox(_) => Ok(vec![self.check(origin)]),
            Field::Radio(_) => Ok(vec![self.dot(origin)]),
            Field::Select(select) => {
                let value = select.value.as_deref().unwrap_or_default();
                self.line(label_of(&select.options, value), origin, typesetter)
            }
            Field::List(list) => {
                let is_selected = |option: &FieldOption| {
                    let value = option.value();
                    list.values.iter().any(|selected| selected == value)
                };
                self.options(&list.options, is_selected, origin, typesetter)
            }
            Field::Button(button) => match self.look {
                Look::Framed => self.line(&button.label, origin, typesetter),
                // The box of the layout shows its content.
                Look::Styled { .. } => Ok(Vec::new()),
            },
        }
    }

    /// The background and the border of a field without a box of its own.
    pub(crate) fn frame(&self, (x, y): (f32, f32)) -> Vec<FieldItem> {
        if matches!(self.look, Look::Styled { .. }) {
            return Vec::new();
        }
        let (width, height) = (self.rect.width, self.rect.height);
        let line = width.min(height).min(1.5);
        let stroke = |path, width| {
            FieldItem::Stroke(StrokedPath {
                path,
                width,
                fill: BLACK,
                cap: LineCap::Butt,
                dash: None,
            })
        };
        if matches!(self.field, Field::Radio(_)) {
            // The line of a rectangle is half outside of the field and cut off.
            let line = line * 0.5;
            let radius = (width.min(height) - line) * 0.5;
            let path = circle(x + width * 0.5, y + height * 0.5, radius);
            return vec![
                FieldItem::Path(FilledPath {
                    path: path.clone(),
                    rule: FillRule::NonZero,
                    fill: WHITE,
                }),
                stroke(path, line),
            ];
        }
        let background = FilledRect {
            x,
            y,
            width,
            height,
            fill: match self.field {
                Field::Button(_) => BUTTON,
                _ => WHITE,
            },
        };
        let path = VectorPath {
            segments: vec![
                Segment::MoveTo(x, y),
                Segment::LineTo(x + width, y),
                Segment::LineTo(x + width, y + height),
                Segment::LineTo(x, y + height),
                Segment::Close,
            ],
        };
        vec![FieldItem::Rect(background), stroke(path, line)]
    }

    /// The style and the place of the text.
    fn text(&self, (left, top): (f32, f32)) -> (ParagraphStyle, FormRect, Fill) {
        let (size, fill) = self.typed_text();
        match &self.look {
            Look::Framed => {
                let (width, height) = (self.rect.width, self.rect.height);
                let is_block = is_block(self.field);
                let x = (width * 0.1).min(3.0);
                let y = if is_block {
                    (height * 0.1).min(3.0)
                } else {
                    0.0
                };
                let content = FormRect {
                    x: left + x,
                    y: top + y,
                    width: (width - 2.0 * x).max(0.0),
                    height: (height - 2.0 * y).max(0.0),
                };
                let style = ParagraphStyle {
                    font_size: size,
                    text_align: match self.field {
                        Field::Button(_) => TextAlign::Center,
                        _ => TextAlign::default(),
                    },
                    ..ParagraphStyle::default()
                };
                (style, content, fill)
            }
            Look::Styled { content, style } => {
                let content = FormRect {
                    x: left + content.x,
                    y: top + content.y,
                    ..*content
                };
                (style.text.clone(), content, fill)
            }
        }
    }

    /// `text` in the middle of the field.
    fn line(
        &self,
        text: &str,
        origin: (f32, f32),
        typesetter: &mut Typesetter<'_>,
    ) -> Result<Vec<FieldItem>, Error> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let (style, content, fill) = self.text(origin);
        let (shaped, line) = typesetter.shape_line(text, &style)?;
        let space = (content.width - line.width()).max(0.0);
        let align = match (&self.look, self.field) {
            (Look::Framed, Field::Button(_)) => TextAlign::Center,
            _ => self.alignment(),
        };
        let x = content.x
            + match align {
                TextAlign::Center => space * 0.5,
                TextAlign::Right => space,
                _ => 0.0,
            };
        let baseline = content.y + (content.height - line.height()) * 0.5 + line.baseline();
        let runs = shaped.paragraph.glyph_runs(&line, x, baseline, fill)?;
        Ok(runs.into_iter().map(FieldItem::Glyphs).collect())
    }

    /// `text` with its line breaks from the top of the field.
    fn lines(
        &self,
        text: &str,
        origin: (f32, f32),
        typesetter: &mut Typesetter<'_>,
    ) -> Result<Vec<FieldItem>, Error> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let (style, content, fill) = self.text(origin);
        let style = ParagraphStyle {
            max_width: content.width,
            white_space_collapse: WhiteSpaceCollapse::Preserve,
            text_wrap_mode: TextWrapMode::Wrap,
            ..style
        };
        let paragraph = typesetter.paragraph(text, &style)?;
        let mut items = Vec::new();
        for line in paragraph.lines.iter() {
            let baseline = content.y + line.top() + line.baseline();
            let runs = paragraph
                .shaped
                .glyph_runs(line, content.x + line.x(), baseline, fill)?;
            items.extend(runs.into_iter().map(FieldItem::Glyphs));
        }
        Ok(items)
    }

    /// The first options of a list that have a place in the field.
    fn options(
        &self,
        options: &[FieldOption],
        is_selected: impl Fn(&FieldOption) -> bool,
        origin: (f32, f32),
        typesetter: &mut Typesetter<'_>,
    ) -> Result<Vec<FieldItem>, Error> {
        let (style, content, fill) = self.text(origin);
        let height = style.line_height.resolve(style.font_size);
        if height.is_nan() || height <= 0.0 {
            return Ok(Vec::new());
        }
        let bottom = content.y + content.height + 0.01;
        let mut items = Vec::new();
        let mut y = content.y;
        for option in options {
            // The first one is shown in every case, cut off at the end.
            if y > content.y && y + height > bottom {
                break;
            }
            if is_selected(option) {
                items.push(FieldItem::Rect(FilledRect {
                    x: content.x,
                    y,
                    width: content.width,
                    height,
                    fill: SELECTED,
                }));
            }
            let (shaped, line) = typesetter.shape_line(option.label(), &style)?;
            let space = (content.width - line.width()).max(0.0);
            let x = content.x
                + match self.alignment() {
                    TextAlign::Center => space * 0.5,
                    TextAlign::Right => space,
                    _ => 0.0,
                };
            let baseline = y + (height - line.height()) * 0.5 + line.baseline();
            let runs = shaped.paragraph.glyph_runs(&line, x, baseline, fill)?;
            items.extend(runs.into_iter().map(FieldItem::Glyphs));
            y += height;
        }
        Ok(items)
    }

    /// The tick of a selected box.
    fn check(&self, (x, y): (f32, f32)) -> FieldItem {
        let (_, fill) = self.typed_text();
        let (width, height) = (self.rect.width, self.rect.height);
        FieldItem::Stroke(StrokedPath {
            path: VectorPath {
                segments: vec![
                    Segment::MoveTo(x + 0.18 * width, y + 0.50 * height),
                    Segment::LineTo(x + 0.40 * width, y + 0.73 * height),
                    Segment::LineTo(x + 0.82 * width, y + 0.25 * height),
                ],
            },
            width: width.min(height) * 0.12,
            fill,
            cap: LineCap::Butt,
            dash: None,
        })
    }

    /// The dot of a selected choice.
    fn dot(&self, (x, y): (f32, f32)) -> FieldItem {
        let (_, fill) = self.typed_text();
        let (width, height) = (self.rect.width, self.rect.height);
        FieldItem::Path(FilledPath {
            path: circle(x + width * 0.5, y + height * 0.5, width.min(height) * 0.25),
            rule: FillRule::NonZero,
            fill,
        })
    }
}

/// A circle of four curves.
pub(crate) fn circle(x: f32, y: f32, radius: f32) -> VectorPath {
    // The distance of the control points of a quarter circle.
    let side = radius * 0.552_284_8;
    VectorPath {
        segments: vec![
            Segment::MoveTo(x + radius, y),
            Segment::CubicTo(x + radius, y + side, x + side, y + radius, x, y + radius),
            Segment::CubicTo(x - side, y + radius, x - radius, y + side, x - radius, y),
            Segment::CubicTo(x - radius, y - side, x - side, y - radius, x, y - radius),
            Segment::CubicTo(x + side, y - radius, x + radius, y - side, x + radius, y),
            Segment::Close,
        ],
    }
}

/// Whether the text of a field starts at its top.
pub(crate) fn is_block(field: &Field) -> bool {
    match field {
        Field::Text(text) => text.multiline,
        Field::List(_) => true,
        _ => false,
    }
}

fn framed_text_size(field: &Field, height: f32) -> f32 {
    if is_block(field) {
        MAX_FRAMED_TEXT
    } else {
        (height * 0.65).min(MAX_FRAMED_TEXT)
    }
}

/// The text of the option with `value`, or a value that is not in the list.
fn label_of<'a>(options: &'a [FieldOption], value: &'a str) -> &'a str {
    options
        .iter()
        .find(|option| option.value() == value)
        .map_or(value, FieldOption::label)
}

/// The path of the first field of `document`.
pub(crate) fn first_field(document: &Document) -> Option<String> {
    if !document.form_fields.is_empty() {
        return Some("formFields[0]".to_owned());
    }
    document.pages.iter().enumerate().find_map(|(index, page)| {
        field_among(&page.children, &format_args!("pages[{index}]")).or_else(|| {
            page.regions()
                .find_map(|(slot, node)| field_in(node, &slot.display_path(index)))
        })
    })
}

fn field_among(nodes: &[Node], parent: &dyn Display) -> Option<String> {
    nodes
        .iter()
        .enumerate()
        .find_map(|(index, node)| field_in(node, &format_args!("{parent}.children[{index}]")))
}

fn field_in(node: &Node, path: &dyn Display) -> Option<String> {
    match node {
        Node::View(view) if view.field.is_some() => Some(format!("{path}.field")),
        Node::View(view) => field_among(&view.children, path),
        Node::Table(table) => {
            let rows = table.children.iter().enumerate();
            rows.into_iter()
                .find_map(|(row_index, TableChild::Row(row))| {
                    row_cells(row).enumerate().find_map(|(cell_index, cell)| {
                        let path =
                            format_args!("{path}.children[{row_index}].children[{cell_index}]");
                        field_among(&cell.children, &path)
                    })
                })
        }
        Node::Text(_) | Node::Image(_) | Node::Svg(_) => None,
    }
}
