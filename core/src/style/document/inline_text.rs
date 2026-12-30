//! What styles of inline text do not do: a span has no size or position of
//! its own, and nothing is arranged in it.

use crate::style::computed::{ComputedStyle, Edges};
use crate::style::decl::{BorderStyle, Display, LengthOrAuto, Position};
use crate::style::list::ListStyleType;
use crate::style::units::Length;

/// The CSS properties of `style` that have no effect on inline text.
pub(super) fn without_effect(style: &ComputedStyle) -> Vec<&'static str> {
    let ComputedStyle {
        display,
        position,
        inset,
        width,
        height,
        min_width,
        min_height,
        max_width,
        max_height,
        aspect_ratio,
        margin,
        padding,
        outline_width,
        outline_style,
        transform,
        flex_direction,
        flex_wrap,
        flex_grow,
        flex_shrink,
        flex_basis,
        align_items,
        align_self,
        justify_items,
        justify_self,
        align_content,
        justify_content,
        row_gap,
        column_gap,
        grid_template_columns,
        grid_template_rows,
        grid_column_start,
        grid_column_end,
        grid_row_start,
        grid_row_end,
        order,
        text_indent,
        text_align,
        overflow,
        text_overflow,
        line_clamp,
        overflow_wrap,
        word_break,
        hyphens,
        text_wrap_style,
        columns,
        break_before,
        break_after,
        break_inside,
        widows,
        orphans,
        repeat_header,
        list,
        object_fit,
        object_position,
        vertical_align,
        ..
    } = style;
    // `m-1` has an effect at the left and at the right.
    let is_length = |side: Option<LengthOrAuto>| matches!(side, Some(LengthOrAuto::Length(_)));
    let has_sides = is_length(margin.left) || is_length(margin.right);
    let is_auto =
        margin.left == Some(LengthOrAuto::Auto) || margin.right == Some(LengthOrAuto::Auto);
    let has_outline = outline_style.is_some_and(|style| style != BorderStyle::None);
    let marker = list.as_ref().and_then(|list| list.kind.as_ref());
    let has_marker = marker.is_some_and(|kind| *kind != ListStyleType::None);
    let properties = [
        (
            "display",
            display.is_some_and(|value| value != Display::Inline),
        ),
        (
            "position",
            position == &Some(Position::Absolute) || !inset.is_empty(),
        ),
        ("width", width.is_some()),
        ("height", height.is_some()),
        ("min-width", min_width.is_some()),
        ("min-height", min_height.is_some()),
        ("max-width", max_width.is_some()),
        ("max-height", max_height.is_some()),
        ("aspect-ratio", aspect_ratio.is_some()),
        ("margin-top", margin.top.is_some() && !has_sides),
        ("margin-bottom", margin.bottom.is_some() && !has_sides),
        ("margin: auto", is_auto),
        (
            "margin in percent",
            any(
                margin,
                |value| matches!(value, LengthOrAuto::Length(value) if is_percentage(value)),
            ),
        ),
        ("padding in percent", any(padding, is_percentage)),
        ("outline", outline_width.is_some() || has_outline),
        ("transform", transform.is_some()),
        (
            "flex",
            flex_grow.is_some() || flex_shrink.is_some() || flex_basis.is_some(),
        ),
        ("flex-direction", flex_direction.is_some()),
        ("flex-wrap", flex_wrap.is_some()),
        ("align-items", align_items.is_some()),
        ("align-self", align_self.is_some()),
        ("align-content", align_content.is_some()),
        ("justify-items", justify_items.is_some()),
        ("justify-self", justify_self.is_some()),
        ("justify-content", justify_content.is_some()),
        ("gap", row_gap.is_some() || column_gap.is_some()),
        (
            "grid-template",
            grid_template_columns.is_some() || grid_template_rows.is_some(),
        ),
        (
            "grid-column",
            grid_column_start.is_some() || grid_column_end.is_some(),
        ),
        (
            "grid-row",
            grid_row_start.is_some() || grid_row_end.is_some(),
        ),
        ("order", order.is_some()),
        ("text-align", text_align.is_some()),
        ("text-indent", text_indent.is_some()),
        ("vertical-align", vertical_align.is_some()),
        ("overflow", overflow.is_some()),
        ("text-overflow", text_overflow.is_some()),
        ("line-clamp", line_clamp.is_some()),
        ("overflow-wrap", overflow_wrap.is_some()),
        ("word-break", word_break.is_some()),
        ("hyphens", hyphens.is_some()),
        ("text-wrap-style", text_wrap_style.is_some()),
        ("columns", columns.is_some()),
        ("break-before", break_before.is_some()),
        ("break-after", break_after.is_some()),
        ("break-inside", break_inside.is_some()),
        ("widows", widows.is_some()),
        ("orphans", orphans.is_some()),
        ("repeat-header", repeat_header.is_some()),
        ("list-style", has_marker),
        ("object-fit", object_fit.is_some()),
        ("object-position", object_position.is_some()),
    ];
    let mut names = Vec::new();
    names.extend(
        properties
            .iter()
            .filter(|(_, is_set)| *is_set)
            .map(|(name, _)| *name),
    );
    names
}

fn any<T: Copy>(edges: &Edges<T>, is_matching: impl Fn(T) -> bool) -> bool {
    [edges.top, edges.right, edges.bottom, edges.left]
        .into_iter()
        .flatten()
        .any(is_matching)
}

fn is_percentage(length: Length) -> bool {
    length.percent != 0.0
}
