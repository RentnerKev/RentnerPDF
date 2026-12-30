//! How form fields look without classes, like the style sheet of a browser.

use crate::ir::Field;
use crate::style::color::{Color, Rgba};
use crate::style::computed::{ComputedStyle, Edges};
use crate::style::decl::{Direction, Size, TextAlign};
use crate::style::units::Length;

/// The border: `gray-500` of Tailwind.
const BORDER: Color = Color::Rgba(Rgba::new(0.416, 0.447, 0.51, 1.0));
/// The background of a button: `gray-100`.
const BUTTON: Color = Color::Rgba(Rgba::new(0.953, 0.957, 0.965, 1.0));
/// One CSS pixel.
const PIXEL: Length = Length::pt(0.75);

/// `style` with the look of `field` for what its classes and style leave
/// open.
pub(super) fn with_defaults(
    style: &ComputedStyle,
    field: &Field,
    direction: Direction,
) -> ComputedStyle {
    let mut style = style.clone();
    fill(&mut style.border_width, [PIXEL; 4]);
    fill(&mut style.border_color, [BORDER; 4]);
    match field {
        Field::Checkbox(_) | Field::Radio(_) => {
            let side = Size::Length(Length::pt(10.5));
            style.width.get_or_insert(side);
            style.height.get_or_insert(side);
            style.flex_shrink.get_or_insert(0.0);
            if matches!(field, Field::Radio(_)) {
                round(&mut style, Length::percent(50.0));
            }
        }
        Field::Button(_) => {
            fill(&mut style.padding, [4.5, 9.0, 4.5, 9.0].map(Length::pt));
            style.background_color.get_or_insert(BUTTON);
            style.width.get_or_insert(Size::FitContent);
            if style.text_align.is_none() {
                style.text_align = Some(TextAlign::Center);
                style.sets_inherited = true;
            }
            round(&mut style, Length::pt(3.0));
        }
        Field::Text(_) | Field::List(_) => {
            fill(&mut style.padding, [Length::pt(3.0); 4]);
        }
        Field::Select(_) => {
            // Room for the arrow.
            let end = Length {
                pt: 3.0,
                em: 1.0,
                percent: 0.0,
            };
            let space = Length::pt(3.0);
            let edges = match direction {
                Direction::Ltr => [space, end, space, space],
                Direction::Rtl => [space, space, space, end],
            };
            fill(&mut style.padding, edges);
        }
    }
    style
}

/// What is wrong with a `field` that sets something that nothing uses.
pub(super) fn without_effect(field: &Field) -> Option<&'static str> {
    match field {
        Field::Text(text) if text.rows.is_some() && !text.multiline => {
            Some("`rows` needs `multiline`: this text field has a single line")
        }
        _ => None,
    }
}

fn round(style: &mut ComputedStyle, radius: Length) {
    let corners = &mut style.border_radius;
    corners.top_left.get_or_insert(radius);
    corners.top_right.get_or_insert(radius);
    corners.bottom_right.get_or_insert(radius);
    corners.bottom_left.get_or_insert(radius);
}

fn fill<T>(edges: &mut Edges<T>, [top, right, bottom, left]: [T; 4]) {
    edges.top.get_or_insert(top);
    edges.right.get_or_insert(right);
    edges.bottom.get_or_insert(bottom);
    edges.left.get_or_insert(left);
}
