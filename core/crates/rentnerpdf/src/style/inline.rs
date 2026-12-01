//! Typed `style` objects to declarations. Shorthands come before longhands
//! (`padding` before `paddingTop`), so the more specific property wins.

use super::color::{Color, parse_color};
use super::decl::{
    Align, BorderStyle, BreakBetween, BreakInside, Corner, Decl, Display, Distribute,
    FlexDirection, FlexWrap, FontStyle, GridTemplate, Hyphens, LengthOrAuto, LineHeight, ObjectFit,
    ObjectPosition, Side, Size, TextAlign, TextDecorationLine, TextTransform, TextWrapStyle,
    VerticalAlign, parse_font_stretch, parse_font_variation_settings,
};
use super::theme::{Theme, parse_font_family, parse_line_height};
use super::units::Length;
use super::utilities::{parse_length, parse_track_list};
use crate::ir;

/// An invalid typed style value; the property is ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlineIssue {
    /// The property name as written in the IR, for example `paddingTop`.
    pub(crate) property: &'static str,
    pub(crate) message: String,
}

/// Declarations of a typed `style` object in cascade order, and the
/// properties that were ignored.
pub(crate) fn declarations(style: &ir::Style, theme: &Theme) -> (Vec<Decl>, Vec<InlineIssue>) {
    let mut builder = Builder {
        theme,
        decls: Vec::new(),
        issues: Vec::new(),
    };
    builder.boxes(style);
    builder.flex_and_grid(style);
    builder.paint(style);
    builder.text(style);
    builder.paging(style);
    builder.images(style);
    builder.tables(style);
    (builder.decls, builder.issues)
}

struct Builder<'t> {
    theme: &'t Theme,
    decls: Vec<Decl>,
    issues: Vec<InlineIssue>,
}

type Parsed<T> = Result<T, String>;
/// A size property: IR name, value, declaration and whether it is a maximum.
type SizeProperty<'s> = (
    &'static str,
    Option<&'s ir::StyleLength>,
    fn(Size) -> Decl,
    bool,
);
/// A grid template property: IR name, value and declaration.
type TemplateProperty<'s> = (&'static str, Option<&'s str>, fn(GridTemplate) -> Decl);

impl Builder<'_> {
    /// Adds the declarations for one property, or an issue for a bad value.
    fn property<T>(
        &mut self,
        property: &'static str,
        value: Option<T>,
        decls: impl FnOnce(&Self, T) -> Parsed<Vec<Decl>>,
    ) {
        let Some(value) = value else {
            return;
        };
        match decls(self, value) {
            Ok(mut decls) => self.decls.append(&mut decls),
            Err(message) => self.issues.push(InlineIssue { property, message }),
        }
    }

    fn css(&self, text: &str) -> Parsed<String> {
        self.theme
            .substitute(text)
            .ok_or_else(|| format!("cannot resolve the variables in `{text}`"))
    }

    fn length(&self, value: &ir::StyleLength) -> Parsed<Length> {
        match value {
            ir::StyleLength::Points(points) if points.is_finite() => Ok(Length::pt(*points)),
            ir::StyleLength::Points(points) => Err(format!("`{points}` is not a length")),
            ir::StyleLength::Css(text) => {
                let resolved = self.css(text)?;
                parse_length(&resolved, self.theme.units())
                    .ok_or_else(|| format!("`{text}` is not a length"))
            }
        }
    }

    fn length_or_auto(&self, value: &ir::StyleLength) -> Parsed<LengthOrAuto> {
        if matches!(value, ir::StyleLength::Css(text) if text.trim() == "auto") {
            return Ok(LengthOrAuto::Auto);
        }
        self.length(value).map(LengthOrAuto::Length)
    }

    fn size(&self, value: &ir::StyleLength, maximum: bool) -> Parsed<Size> {
        if let ir::StyleLength::Css(text) = value {
            match text.trim() {
                "auto" if !maximum => return Ok(Size::Auto),
                "none" if maximum => return Ok(Size::None),
                "min-content" => return Ok(Size::MinContent),
                "max-content" => return Ok(Size::MaxContent),
                "fit-content" => return Ok(Size::FitContent),
                _ => {}
            }
        }
        self.length(value).map(Size::Length)
    }

    fn color(&self, text: &str) -> Parsed<Color> {
        let resolved = self.css(text)?;
        parse_color(&resolved).map_err(|_| format!("`{text}` is not a supported color"))
    }

    fn boxes(&mut self, style: &ir::Style) {
        self.property("display", style.display, |_, display| {
            Ok(vec![Decl::Display(match display {
                ir::Display::Block => Display::Block,
                ir::Display::Inline => Display::Inline,
                ir::Display::InlineBlock => Display::InlineBlock,
                ir::Display::Flex => Display::Flex,
                ir::Display::InlineFlex => Display::InlineFlex,
                ir::Display::Grid => Display::Grid,
                ir::Display::InlineGrid => Display::InlineGrid,
                ir::Display::None => Display::None,
            })])
        });
        let sizes: [SizeProperty<'_>; 6] = [
            ("width", style.width.as_ref(), Decl::Width, false),
            ("height", style.height.as_ref(), Decl::Height, false),
            ("minWidth", style.min_width.as_ref(), Decl::MinWidth, false),
            (
                "minHeight",
                style.min_height.as_ref(),
                Decl::MinHeight,
                false,
            ),
            ("maxWidth", style.max_width.as_ref(), Decl::MaxWidth, true),
            (
                "maxHeight",
                style.max_height.as_ref(),
                Decl::MaxHeight,
                true,
            ),
        ];
        for (property, value, decl, maximum) in sizes {
            self.property(property, value, |builder, value| {
                Ok(vec![decl(builder.size(value, maximum)?)])
            });
        }
        let paddings: [(&'static str, &Option<ir::StyleLength>, &[Side]); 5] = [
            ("padding", &style.padding, Side::ALL),
            ("paddingTop", &style.padding_top, &[Side::Top]),
            ("paddingRight", &style.padding_right, &[Side::Right]),
            ("paddingBottom", &style.padding_bottom, &[Side::Bottom]),
            ("paddingLeft", &style.padding_left, &[Side::Left]),
        ];
        for (property, value, sides) in paddings {
            self.property(property, value.as_ref(), |builder, value| {
                let length = builder.length(value)?;
                Ok(sides
                    .iter()
                    .map(|side| Decl::Padding(*side, length))
                    .collect())
            });
        }
        let margins: [(&'static str, &Option<ir::StyleLength>, &[Side]); 5] = [
            ("margin", &style.margin, Side::ALL),
            ("marginTop", &style.margin_top, &[Side::Top]),
            ("marginRight", &style.margin_right, &[Side::Right]),
            ("marginBottom", &style.margin_bottom, &[Side::Bottom]),
            ("marginLeft", &style.margin_left, &[Side::Left]),
        ];
        for (property, value, sides) in margins {
            self.property(property, value.as_ref(), |builder, value| {
                let margin = builder.length_or_auto(value)?;
                Ok(sides
                    .iter()
                    .map(|side| Decl::Margin(*side, margin))
                    .collect())
            });
        }
    }

    fn flex_and_grid(&mut self, style: &ir::Style) {
        self.property("flexDirection", style.flex_direction, |_, direction| {
            Ok(vec![Decl::FlexDirection(match direction {
                ir::FlexDirection::Row => FlexDirection::Row,
                ir::FlexDirection::RowReverse => FlexDirection::RowReverse,
                ir::FlexDirection::Column => FlexDirection::Column,
                ir::FlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
            })])
        });
        self.property("flexWrap", style.flex_wrap, |_, wrap| {
            Ok(vec![Decl::FlexWrap(match wrap {
                ir::FlexWrap::Nowrap => FlexWrap::NoWrap,
                ir::FlexWrap::Wrap => FlexWrap::Wrap,
                ir::FlexWrap::WrapReverse => FlexWrap::WrapReverse,
            })])
        });
        self.property("flexGrow", style.flex_grow, |_, grow| {
            non_negative(grow).map(|grow| vec![Decl::FlexGrow(grow)])
        });
        self.property("flexShrink", style.flex_shrink, |_, shrink| {
            non_negative(shrink).map(|shrink| vec![Decl::FlexShrink(shrink)])
        });
        self.property("flexBasis", style.flex_basis.as_ref(), |builder, basis| {
            Ok(vec![Decl::FlexBasis(builder.size(basis, false)?)])
        });
        self.property("alignItems", style.align_items, |_, align| {
            Ok(vec![Decl::AlignItems(match align {
                ir::AlignItems::Start | ir::AlignItems::FlexStart => Align::Start,
                ir::AlignItems::End | ir::AlignItems::FlexEnd => Align::End,
                ir::AlignItems::Center => Align::Center,
                ir::AlignItems::Baseline => Align::Baseline,
                ir::AlignItems::Stretch => Align::Stretch,
            })])
        });
        self.property("alignSelf", style.align_self, |_, align| {
            Ok(vec![Decl::AlignSelf(match align {
                ir::AlignSelf::Auto => Align::Auto,
                ir::AlignSelf::Start | ir::AlignSelf::FlexStart => Align::Start,
                ir::AlignSelf::End | ir::AlignSelf::FlexEnd => Align::End,
                ir::AlignSelf::Center => Align::Center,
                ir::AlignSelf::Baseline => Align::Baseline,
                ir::AlignSelf::Stretch => Align::Stretch,
            })])
        });
        self.property("justifyContent", style.justify_content, |_, justify| {
            Ok(vec![Decl::JustifyContent(match justify {
                ir::JustifyContent::Normal => Distribute::Normal,
                ir::JustifyContent::Start | ir::JustifyContent::FlexStart => Distribute::Start,
                ir::JustifyContent::End | ir::JustifyContent::FlexEnd => Distribute::End,
                ir::JustifyContent::Center => Distribute::Center,
                ir::JustifyContent::SpaceBetween => Distribute::SpaceBetween,
                ir::JustifyContent::SpaceAround => Distribute::SpaceAround,
                ir::JustifyContent::SpaceEvenly => Distribute::SpaceEvenly,
                ir::JustifyContent::Stretch => Distribute::Stretch,
            })])
        });
        self.property("gap", style.gap.as_ref(), |builder, gap| {
            let gap = builder.length(gap)?;
            Ok(vec![Decl::RowGap(gap), Decl::ColumnGap(gap)])
        });
        self.property("rowGap", style.row_gap.as_ref(), |builder, gap| {
            Ok(vec![Decl::RowGap(builder.length(gap)?)])
        });
        self.property("columnGap", style.column_gap.as_ref(), |builder, gap| {
            Ok(vec![Decl::ColumnGap(builder.length(gap)?)])
        });
        let templates: [TemplateProperty<'_>; 2] = [
            (
                "gridTemplateColumns",
                style.grid_template_columns.as_deref(),
                Decl::GridTemplateColumns,
            ),
            (
                "gridTemplateRows",
                style.grid_template_rows.as_deref(),
                Decl::GridTemplateRows,
            ),
        ];
        for (property, value, decl) in templates {
            self.property(property, value, |builder, text| {
                if text.trim() == "none" {
                    return Ok(vec![decl(GridTemplate::None)]);
                }
                let resolved = builder.css(text)?;
                let mut tracks = Vec::new();
                parse_track_list(&resolved, builder.theme.units(), &mut tracks)
                    .ok_or_else(|| format!("`{text}` is not a track list"))?;
                Ok(vec![decl(GridTemplate::Tracks(tracks.into()))])
            });
        }
    }

    fn paint(&mut self, style: &ir::Style) {
        self.property(
            "backgroundColor",
            style.background_color.as_deref(),
            |builder, text| Ok(vec![Decl::BackgroundColor(builder.color(text)?)]),
        );
        self.property(
            "borderWidth",
            style.border_width.as_ref(),
            |builder, width| {
                let width = builder.length(width)?;
                Ok(Side::ALL
                    .iter()
                    .map(|side| Decl::BorderWidth(*side, width))
                    .collect())
            },
        );
        self.property(
            "borderColor",
            style.border_color.as_deref(),
            |builder, text| {
                let color = builder.color(text)?;
                Ok(Side::ALL
                    .iter()
                    .map(|side| Decl::BorderColor(*side, color))
                    .collect())
            },
        );
        self.property("borderStyle", style.border_style, |_, border| {
            Ok(vec![Decl::BorderStyle(match border {
                ir::BorderStyle::Solid => BorderStyle::Solid,
                ir::BorderStyle::Dashed => BorderStyle::Dashed,
                ir::BorderStyle::Dotted => BorderStyle::Dotted,
                ir::BorderStyle::Double => BorderStyle::Double,
                ir::BorderStyle::Hidden => BorderStyle::Hidden,
                ir::BorderStyle::None => BorderStyle::None,
            })])
        });
        self.property(
            "borderRadius",
            style.border_radius.as_ref(),
            |builder, radius| {
                let radius = builder.length(radius)?;
                Ok(Corner::ALL
                    .iter()
                    .map(|corner| Decl::Radius(*corner, radius))
                    .collect())
            },
        );
        self.property("opacity", style.opacity, |_, opacity| {
            if (0.0..=1.0).contains(&opacity) {
                Ok(vec![Decl::Opacity(opacity)])
            } else {
                Err(format!("opacity `{opacity}` is outside 0 to 1"))
            }
        });
    }

    fn text(&mut self, style: &ir::Style) {
        self.property("color", style.color.as_deref(), |builder, text| {
            Ok(vec![Decl::Color(builder.color(text)?)])
        });
        self.property(
            "fontFamily",
            style.font_family.as_deref(),
            |builder, text| {
                let families = parse_font_family(&builder.css(text)?);
                if families.is_empty() {
                    return Err("a font family is required".into());
                }
                Ok(vec![Decl::FontFamily(families)])
            },
        );
        self.property("fontSize", style.font_size.as_ref(), |builder, size| {
            Ok(vec![Decl::FontSize(builder.length(size)?)])
        });
        self.property("fontWeight", style.font_weight, |_, weight| {
            if (1..=1000).contains(&weight) {
                Ok(vec![Decl::FontWeight(weight)])
            } else {
                Err(format!("font weight `{weight}` is outside 1 to 1000"))
            }
        });
        self.property("fontStyle", style.font_style, |_, font_style| {
            Ok(vec![Decl::FontStyle(match font_style {
                ir::FontStyle::Normal => FontStyle::Normal,
                ir::FontStyle::Italic => FontStyle::Italic,
            })])
        });
        self.property(
            "fontStretch",
            style.font_stretch.as_ref(),
            |builder, stretch| {
                let percent = match stretch {
                    ir::FontStretch::Percent(percent) => {
                        Some(*percent).filter(|percent| (50.0..=200.0).contains(percent))
                    }
                    ir::FontStretch::Css(text) => parse_font_stretch(&builder.css(text)?),
                };
                percent
                    .map(|percent| vec![Decl::FontStretch(percent)])
                    .ok_or_else(|| {
                        "not a font-stretch keyword or a percentage from 50 to 200".into()
                    })
            },
        );
        self.property(
            "fontVariationSettings",
            style.font_variation_settings.as_deref(),
            |builder, text| {
                parse_font_variation_settings(&builder.css(text)?)
                    .map(|settings| vec![Decl::FontVariationSettings(settings)])
                    .ok_or_else(|| format!("`{text}` is not a font-variation-settings value"))
            },
        );
        self.property(
            "lineHeight",
            style.line_height.as_ref(),
            |builder, value| {
                let line_height = match value {
                    ir::LineHeight::Multiplier(multiplier)
                        if multiplier.is_finite() && *multiplier >= 0.0 =>
                    {
                        LineHeight::Multiplier(*multiplier)
                    }
                    ir::LineHeight::Multiplier(multiplier) => {
                        return Err(format!("`{multiplier}` is not a line height"));
                    }
                    ir::LineHeight::Css(text) => {
                        parse_line_height(&builder.css(text)?, builder.theme.units())
                            .ok_or_else(|| format!("`{text}` is not a line height"))?
                    }
                };
                Ok(vec![Decl::LineHeight(line_height)])
            },
        );
        self.property(
            "letterSpacing",
            style.letter_spacing.as_ref(),
            |builder, spacing| Ok(vec![Decl::LetterSpacing(builder.length(spacing)?)]),
        );
        self.property("textAlign", style.text_align, |_, align| {
            Ok(vec![Decl::TextAlign(match align {
                ir::TextAlign::Left => TextAlign::Left,
                ir::TextAlign::Center => TextAlign::Center,
                ir::TextAlign::Right => TextAlign::Right,
                ir::TextAlign::Justify => TextAlign::Justify,
                ir::TextAlign::Start => TextAlign::Start,
                ir::TextAlign::End => TextAlign::End,
            })])
        });
        self.property("textDecoration", style.text_decoration, |_, line| {
            Ok(vec![Decl::TextDecorationLine(match line {
                ir::TextDecoration::None => TextDecorationLine::None,
                ir::TextDecoration::Underline => TextDecorationLine::Underline,
                ir::TextDecoration::Overline => TextDecorationLine::Overline,
                ir::TextDecoration::LineThrough => TextDecorationLine::LineThrough,
            })])
        });
        self.property("textTransform", style.text_transform, |_, transform| {
            Ok(vec![Decl::TextTransform(match transform {
                ir::TextTransform::None => TextTransform::None,
                ir::TextTransform::Uppercase => TextTransform::Uppercase,
                ir::TextTransform::Lowercase => TextTransform::Lowercase,
                ir::TextTransform::Capitalize => TextTransform::Capitalize,
            })])
        });
        self.property("hyphens", style.hyphens, |_, hyphens| {
            Ok(vec![Decl::Hyphens(match hyphens {
                ir::Hyphens::None => Hyphens::None,
                ir::Hyphens::Manual => Hyphens::Manual,
                ir::Hyphens::Auto => Hyphens::Auto,
            })])
        });
        self.property("textWrapStyle", style.text_wrap_style, |_, wrap| {
            Ok(vec![Decl::TextWrapStyle(match wrap {
                ir::TextWrapStyle::Auto => TextWrapStyle::Auto,
                ir::TextWrapStyle::Balance => TextWrapStyle::Balance,
                ir::TextWrapStyle::Pretty => TextWrapStyle::Pretty,
            })])
        });
    }

    fn paging(&mut self, style: &ir::Style) {
        let between = |value: ir::BreakBetween| match value {
            ir::BreakBetween::Auto => BreakBetween::Auto,
            ir::BreakBetween::Avoid => BreakBetween::Avoid,
            ir::BreakBetween::AvoidPage => BreakBetween::AvoidPage,
            ir::BreakBetween::Page => BreakBetween::Page,
            ir::BreakBetween::Left => BreakBetween::Left,
            ir::BreakBetween::Right => BreakBetween::Right,
            ir::BreakBetween::Column => BreakBetween::Column,
            ir::BreakBetween::All => BreakBetween::All,
        };
        self.property("breakBefore", style.break_before, |_, value| {
            Ok(vec![Decl::BreakBefore(between(value))])
        });
        self.property("breakAfter", style.break_after, |_, value| {
            Ok(vec![Decl::BreakAfter(between(value))])
        });
        self.property("breakInside", style.break_inside, |_, value| {
            Ok(vec![Decl::BreakInside(match value {
                ir::BreakInside::Auto => BreakInside::Auto,
                ir::BreakInside::Avoid => BreakInside::Avoid,
                ir::BreakInside::AvoidPage => BreakInside::AvoidPage,
                ir::BreakInside::AvoidColumn => BreakInside::AvoidColumn,
            })])
        });
        self.property("widows", style.widows, |_, lines| {
            line_count(lines).map(|lines| vec![Decl::Widows(lines)])
        });
        self.property("orphans", style.orphans, |_, lines| {
            line_count(lines).map(|lines| vec![Decl::Orphans(lines)])
        });
    }

    fn images(&mut self, style: &ir::Style) {
        self.property("objectFit", style.object_fit, |_, fit| {
            Ok(vec![Decl::ObjectFit(match fit {
                ir::ObjectFit::Fill => ObjectFit::Fill,
                ir::ObjectFit::Contain => ObjectFit::Contain,
                ir::ObjectFit::Cover => ObjectFit::Cover,
                ir::ObjectFit::None => ObjectFit::None,
                ir::ObjectFit::ScaleDown => ObjectFit::ScaleDown,
            })])
        });
        self.property("objectPosition", style.object_position, |_, position| {
            let (x, y) = match position {
                ir::ObjectPosition::Center => (0.5, 0.5),
                ir::ObjectPosition::Top => (0.5, 0.0),
                ir::ObjectPosition::Bottom => (0.5, 1.0),
                ir::ObjectPosition::Left => (0.0, 0.5),
                ir::ObjectPosition::Right => (1.0, 0.5),
                ir::ObjectPosition::TopLeft => (0.0, 0.0),
                ir::ObjectPosition::TopRight => (1.0, 0.0),
                ir::ObjectPosition::BottomLeft => (0.0, 1.0),
                ir::ObjectPosition::BottomRight => (1.0, 1.0),
            };
            Ok(vec![Decl::ObjectPosition(ObjectPosition { x, y })])
        });
    }

    fn tables(&mut self, style: &ir::Style) {
        self.property("verticalAlign", style.vertical_align, |_, align| {
            Ok(vec![Decl::VerticalAlign(match align {
                ir::VerticalAlign::Baseline => VerticalAlign::Baseline,
                ir::VerticalAlign::Top => VerticalAlign::Top,
                ir::VerticalAlign::Middle => VerticalAlign::Middle,
                ir::VerticalAlign::Bottom => VerticalAlign::Bottom,
                ir::VerticalAlign::TextTop => VerticalAlign::TextTop,
                ir::VerticalAlign::TextBottom => VerticalAlign::TextBottom,
                ir::VerticalAlign::Sub => VerticalAlign::Sub,
                ir::VerticalAlign::Super => VerticalAlign::Super,
            })])
        });
    }
}

fn non_negative(value: f32) -> Parsed<f32> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(format!("`{value}` is not a non-negative number"))
    }
}

fn line_count(lines: u16) -> Parsed<u16> {
    if (1..=1000).contains(&lines) {
        Ok(lines)
    } else {
        Err(format!("`{lines}` is not a line count from 1 to 1000"))
    }
}
