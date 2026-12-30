//! The fields of a form: their widgets with the initial appearance.

use super::geom::Rect;
use crate::pdf::annotation::{Annotation, WidgetAction, WidgetAnnotation};
use crate::pdf::form::{
    Alignment, FieldKind, FieldTree, FormField as PdfField, VariableAppearance, VariableText,
};
use crate::pdf::tagging::Identifier;
use crate::pdf::{NormalizedF32, Page, Stream, Surface, rgb};

use super::vector::{self, Fonts};
use super::{draw_glyph_run, draw_rect, draw_stroke, pdf_fill};
use crate::display::ContentKey;
use crate::error::{Error, ErrorCode};
use crate::forms::{FieldItem, Look, Placed};
use crate::hash::FxHashMap;
use crate::ir::{ButtonAction, Field, FieldOption, FormField};
use crate::text::{TextAlign, Typesetter};

/// Validate the actual output geometry and preserve declaration order within each page.
pub(crate) fn placements(
    fields: &[FormField],
    page_count: usize,
    page_size: impl Fn(usize) -> Option<(f32, f32)>,
) -> Result<Vec<(usize, &FormField)>, Error> {
    let mut placed = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let (number, rect) = (field.page, field.rect);
        let page_index = (number - 1) as usize;
        let Some((width, height)) = page_size(page_index) else {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "physical page {number} does not exist in the {}-page output",
                    page_count
                ),
            )
            .at(format!("formFields[{index}].page")));
        };
        if rect.x + rect.width > width || rect.y + rect.height > height {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                "field rectangle extends beyond its physical page",
            )
            .at(format!("formFields[{index}].rect")));
        }
        placed.push((page_index, field));
    }
    placed.sort_by_key(|(page, _)| *page);
    Ok(placed)
}

/// The fields of the document in the order in which their first widget was
/// painted. A field that repeats on every page and a group of choices have
/// several widgets.
#[derive(Default)]
pub(super) struct Fields {
    fields: Vec<PdfField>,
    names: FxHashMap<String, usize>,
}

/// The page surface owns the builders of the appearances: a widget waits
/// until the surface is finished and the page can accept annotations.
pub(super) struct Widget<'a> {
    field: &'a Field,
    pub(super) key: Option<ContentKey>,
    text: VariableText,
    annotation: Annotation,
}

impl<'a> Widget<'a> {
    pub(super) fn label(&self) -> &'a str {
        self.field.label()
    }
}

impl Fields {
    pub(super) fn attach(&mut self, page: &mut Page<'_>, widget: Widget<'_>) -> Identifier {
        let Widget {
            field,
            text,
            annotation,
            ..
        } = widget;
        let known = field.name().and_then(|name| self.names.get(name));
        let index = known.copied().unwrap_or_else(|| {
            let index = self.fields.len();
            if let Some(name) = field.name() {
                self.names.insert(name.to_owned(), index);
            }
            self.fields.push(pdf_field(field, text));
            index
        });
        let owner = &mut self.fields[index];
        if let Field::Radio(choice) = field {
            // The first choices do not know which one is selected.
            if let FieldKind::Radio { selected } = &mut owner.kind
                && choice.checked
            {
                *selected = Some(choice.value.clone());
            }
            owner.required |= choice.required;
            owner.read_only |= choice.read_only;
            if let Some(label) = &choice.group_label {
                owner.alt_name.clone_from(label);
            }
        }
        page.add_widget_annotation(owner, annotation)
    }

    /// The fields as a tree; `None` without fields.
    pub(super) fn into_tree(self) -> Option<FieldTree> {
        if self.fields.is_empty() {
            return None;
        }
        let mut tree = FieldTree::new();
        // A button without a name gets the first number that is free.
        let mut names = (1..)
            .map(|number| format!("button-{number}"))
            .filter(|name| !self.names.contains_key(name));
        for mut field in self.fields {
            if field.name.is_empty() {
                field.name = names.next().unwrap_or_default();
            }
            tree.push(field);
        }
        Some(tree)
    }
}

fn pdf_field(field: &Field, style: VariableText) -> PdfField {
    let options = |options: &[FieldOption]| {
        options
            .iter()
            .map(|option| (option.value().to_owned(), option.label().to_owned()))
            .collect()
    };
    let (required, read_only, kind) = match field {
        Field::Text(text) => {
            let kind = FieldKind::Text {
                value: text.value.clone(),
                multiline: text.multiline,
                password: text.password,
                max_length: text.max_length.and_then(|length| length.try_into().ok()),
                style,
            };
            (text.required, text.read_only, kind)
        }
        Field::Checkbox(checkbox) => {
            let checked = checkbox.checked;
            let kind = FieldKind::Checkbox { checked };
            (checkbox.required, checkbox.read_only, kind)
        }
        Field::Radio(_) => (false, false, FieldKind::Radio { selected: None }),
        Field::Select(select) => {
            let kind = FieldKind::Choice {
                options: options(&select.options),
                values: select.value.iter().cloned().collect(),
                combo: true,
                editable: select.editable,
                multiple: false,
                style,
            };
            (select.required, select.read_only, kind)
        }
        Field::List(list) => {
            let kind = FieldKind::Choice {
                options: options(&list.options),
                values: list.values.clone(),
                combo: false,
                editable: false,
                multiple: list.multiple,
                style,
            };
            (list.required, list.read_only, kind)
        }
        Field::Button(_) => (false, false, FieldKind::Push),
    };
    // The label of a choice belongs to its widget: the group has a label of its
    // own or its name.
    let label = match field {
        Field::Radio(choice) => &choice.name,
        _ => field.label(),
    };
    PdfField {
        required,
        read_only,
        ..PdfField::new(
            field.name().unwrap_or_default().to_owned(),
            label.to_owned(),
            kind,
        )
    }
}

pub(super) fn widget<'a>(
    placed: &Placed<'a>,
    surface: &mut Surface<'_>,
    typesetter: &mut Typesetter<'_>,
    fonts: &mut Fonts<'_>,
) -> Result<Widget<'a>, Error> {
    let area = placed.rect;
    let rect = Rect::from_xywh(area.x, area.y, area.width, area.height)
        .ok_or_else(|| Error::new(ErrorCode::InvalidDocument, "invalid field rectangle"))?;
    let bounds = Rect::from_xywh(0.0, 0.0, rect.width(), rect.height())
        .ok_or_else(|| Error::new(ErrorCode::InvalidDocument, "empty field rectangle"))?;
    let field = placed.field;
    let frame = placed.frame((0.0, 0.0));
    let items = placed.items((0.0, 0.0), typesetter)?;
    let is_variable = matches!(field, Field::Text(_) | Field::Select(_) | Field::List(_));
    let mut draw = |surface: &mut Surface<'_>, items: &[FieldItem], is_variable: bool| {
        let mut builder = surface.stream_builder();
        let mut inner = builder.surface_with_bbox(bounds.to_pdf());
        draw_items(&mut inner, &frame, fonts)?;
        if is_variable {
            inner.start_variable_text();
        }
        draw_items(&mut inner, items, fonts)?;
        if is_variable {
            inner.end_variable_text();
        }
        inner.finish();
        Ok::<Stream, Error>(builder.finish())
    };
    let shown = draw(surface, &items, is_variable)?;
    let annotation = match field {
        Field::Checkbox(checkbox) => {
            let empty = draw(surface, &[], false)?;
            let state = crate::pdf::form::YES;
            WidgetAnnotation::dual(rect.to_pdf(), checkbox.checked, state, empty, shown)
        }
        Field::Radio(choice) => {
            let empty = draw(surface, &[], false)?;
            WidgetAnnotation::dual(rect.to_pdf(), choice.checked, &choice.value, empty, shown)
                .with_alt_name(choice.label.clone())
        }
        Field::Button(button) => {
            let widget = WidgetAnnotation::simple(rect.to_pdf(), shown);
            widget.with_action(match button.action {
                ButtonAction::Reset => WidgetAction::Reset,
                ButtonAction::Submit => {
                    let url = button.url.as_deref().unwrap_or_default().into();
                    WidgetAction::Submit(crate::navigation::ascii_uri(&url).to_string())
                }
            })
        }
        _ => {
            let widget = WidgetAnnotation::simple(rect.to_pdf(), shown);
            match placed.look {
                Look::Framed => widget,
                Look::Styled { .. } => widget.bare(),
            }
        }
    };
    Ok(Widget {
        field,
        key: placed.key,
        text: variable_text(placed),
        annotation: annotation.into(),
    })
}

/// What viewers need to draw the text again after a change.
fn variable_text(placed: &Placed<'_>) -> VariableText {
    let (font_size, fill) = placed.typed_text();
    let is_black = fill.r == 0.0 && fill.g == 0.0 && fill.b == 0.0;
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let color = rgb::Color::new(channel(fill.r), channel(fill.g), channel(fill.b));
    VariableText {
        appearance: VariableAppearance {
            font_size,
            paint: (!is_black).then(|| color.into()),
            opacity: NormalizedF32::new(fill.opacity).unwrap_or(NormalizedF32::ONE),
            ..VariableAppearance::default()
        },
        alignment: match placed.alignment() {
            TextAlign::Center => Alignment::Center,
            TextAlign::Right => Alignment::Right,
            _ => Alignment::Left,
        },
    }
}

pub(super) fn draw_items(
    surface: &mut Surface<'_>,
    items: &[FieldItem],
    fonts: &mut Fonts<'_>,
) -> Result<(), Error> {
    for item in items {
        match item {
            FieldItem::Rect(rect) => draw_rect(surface, rect),
            FieldItem::Path(item) => {
                if let Some(path) = vector::build(&item.path) {
                    surface.set_fill(Some(pdf_fill(item.fill)));
                    surface.draw_path(&path);
                }
            }
            FieldItem::Stroke(item) => draw_stroke(surface, item),
            FieldItem::Glyphs(run) => draw_glyph_run(surface, &run.as_ref(), fonts.get(&run.font)?),
        }
    }
    Ok(())
}
