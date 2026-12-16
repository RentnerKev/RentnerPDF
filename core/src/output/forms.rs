//! AcroForm field and widget dictionaries, including their initial appearance.

use super::geom::{PathBuilder, Rect};
use crate::pdf::Page;
use crate::pdf::Stream;
use crate::pdf::Surface;
use crate::pdf::annotation::Annotation;
use crate::pdf::form::{FieldTree, FormField, kind, variable_text::VariableAppearance};
use crate::pdf::rgb;
use crate::pdf::tagging::Identifier;
use crate::pdf::{Fill, Stroke};

use super::draw_glyph_run;
use super::vector::Fonts;
use crate::display::Fill as TextFill;
use crate::error::{Error, ErrorCode};
use crate::ir::FormField as Field;
use crate::text::{ParagraphStyle, Typesetter};

/// Validate the actual output geometry and preserve declaration order within each page.
pub(crate) fn placements(
    fields: &[Field],
    page_count: usize,
    page_size: impl Fn(usize) -> Option<(f32, f32)>,
) -> Result<Vec<(usize, &Field)>, Error> {
    let mut placed = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let (_, _, number, rect) = field.placement();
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

/// The font size of a text field's value.
pub(crate) fn text_size(height: f32) -> f32 {
    (height * 0.65).min(12.0)
}

/// The page surface owns appearance builders. Keep each widget paired with
/// its field until the surface is finished and the page can accept annotations.
pub(super) enum Widget {
    Text(FormField<kind::Text>, Annotation),
    Checkbox(FormField<kind::Checkbox>, Annotation),
}

impl Widget {
    pub(super) fn attach(self, page: &mut Page<'_>, fields: &mut FieldTree) -> Identifier {
        match self {
            Self::Text(mut field, widget) => {
                let id = page.add_widget_annotation(&mut field, widget);
                fields.push(field);
                id
            }
            Self::Checkbox(mut field, widget) => {
                let id = page.add_widget_annotation(&mut field, widget);
                fields.push(field);
                id
            }
        }
    }
}

pub(super) fn widget(
    field: &Field,
    surface: &mut Surface<'_>,
    typesetter: &mut Typesetter<'_>,
    fonts: &mut Fonts<'_>,
) -> Result<Widget, Error> {
    let (name, label, _, area) = field.placement();
    let rect = Rect::from_xywh(area.x, area.y, area.width, area.height)
        .ok_or_else(|| Error::new(ErrorCode::InvalidDocument, "invalid field rectangle"))?;
    let bounds = Rect::from_xywh(0.0, 0.0, rect.width(), rect.height())
        .ok_or_else(|| Error::new(ErrorCode::InvalidDocument, "empty field rectangle"))?;
    match field {
        Field::Text { value, .. } => {
            let size = text_size(bounds.height());
            let field = FormField::text(name.to_owned())
                .with_alt_name(Some(label.to_owned()))
                .with_value(Some(value.clone()))
                .with_default_value(Some(value.clone()))
                .with_appearance(VariableAppearance {
                    font_size: size,
                    ..Default::default()
                });
            let runs = if value.is_empty() {
                Vec::new()
            } else {
                let style = ParagraphStyle {
                    font_size: size,
                    ..Default::default()
                };
                let (shaped, line) = typesetter.shape_line(value, &style)?;
                let baseline = (bounds.height() - line.height()) * 0.5 + line.baseline();
                let fill = TextFill {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    opacity: 1.0,
                };
                shaped
                    .paragraph
                    .glyph_runs(&line, (bounds.width() * 0.1).min(3.0), baseline, fill)?
                    .into_iter()
                    .map(|run| Ok((fonts.get(&run.font)?, run)))
                    .collect::<Result<Vec<_>, Error>>()?
            };
            let stream = appearance(surface, bounds, |inner| {
                inner.start_variable_text();
                for (font, run) in runs {
                    draw_glyph_run(inner, &run.as_ref(), font);
                }
                inner.end_variable_text();
            });
            let widget = field.new_widget(rect.to_pdf(), stream);
            Ok(Widget::Text(field, widget.into()))
        }
        Field::Checkbox { checked, .. } => {
            let field = FormField::checkbox(name.to_owned(), *checked)
                .with_alt_name(Some(label.to_owned()))
                .with_default_checked(Some(*checked));
            let off = appearance(surface, bounds, |_| {});
            let on = appearance(surface, bounds, |inner| {
                let (w, h) = (bounds.width(), bounds.height());
                let mut check = PathBuilder::new();
                check.move_to(0.18 * w, 0.50 * h);
                check.line_to(0.40 * w, 0.73 * h);
                check.line_to(0.82 * w, 0.25 * h);
                if let Some(path) = check.finish() {
                    inner.set_fill(None);
                    inner.set_stroke(Some(Stroke {
                        width: w.min(h) * 0.12,
                        ..Default::default()
                    }));
                    inner.draw_path(&path);
                }
            });
            let widget = field.new_widget(rect.to_pdf(), off, on);
            Ok(Widget::Checkbox(field, widget.into()))
        }
    }
}

fn appearance(
    surface: &mut Surface<'_>,
    bounds: Rect,
    draw: impl FnOnce(&mut Surface<'_>),
) -> Stream {
    let mut builder = surface.stream_builder();
    let mut inner = builder.surface_with_bbox(bounds.to_pdf());
    if let Some(path) = bounds.path() {
        inner.set_fill(Some(Fill {
            paint: rgb::Color::white().into(),
            ..Default::default()
        }));
        inner.set_stroke(Some(Stroke {
            width: bounds.width().min(bounds.height()).min(1.5),
            ..Default::default()
        }));
        inner.draw_path(&path);
        inner.set_stroke(None);
    }
    draw(&mut inner);
    inner.finish();
    builder.finish()
}
