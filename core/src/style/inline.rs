//! Typed `style` objects to declarations. Shorthands come before longhands
//! (`padding` before `paddingTop`), so the more specific property wins.

use std::borrow::Cow;

use super::align::{Align, Alignment, Distribute};
use super::color::{Color, parse_color};
use super::decl::{
    BorderStyle, BreakBetween, BreakInside, Corner, Decl, Display, FlexDirection, FlexWrap,
    FontStyle, GridTemplate, Hyphens, LengthOrAuto, LineHeight, ObjectFit, ObjectPosition, Side,
    Size, TextAlign, TextDecorationLine, TextTransform, TextWrapStyle, VerticalAlign,
    parse_font_stretch, parse_font_variation_settings,
};
use super::list::{LIST_STYLE_TYPES, ListStylePosition, ListStyleType};
use super::theme::{Theme, is_line_height_multiplier, parse_font_family, parse_line_height};
use super::units::Length;
use super::utilities::{parse_length, parse_track_list};
use crate::ir;
use crate::text::{TextWrapMode, WhiteSpaceCollapse};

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
        parser: Parser { theme },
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
    parser: Parser<'t>,
    decls: Vec<Decl>,
    issues: Vec<InlineIssue>,
}

struct Parser<'t> {
    theme: &'t Theme,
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

impl Parser<'_> {
    fn css<'a>(&self, text: &'a str) -> Parsed<Cow<'a, str>> {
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
}

impl Builder<'_> {
    /// Adds the declarations for one property, or an issue for a bad value.
    fn property<T>(
        &mut self,
        property: &'static str,
        value: Option<T>,
        append: impl FnOnce(&Parser<'_>, T, &mut Vec<Decl>) -> Parsed<()>,
    ) {
        let Some(value) = value else {
            return;
        };
        let start = self.decls.len();
        if let Err(message) = append(&self.parser, value, &mut self.decls) {
            self.decls.truncate(start);
            self.issues.push(InlineIssue { property, message });
        }
    }

    fn single_property<T>(
        &mut self,
        property: &'static str,
        value: Option<T>,
        parse: impl FnOnce(&Parser<'_>, T) -> Parsed<Decl>,
    ) {
        self.property(property, value, |parser, value, decls| {
            decls.push(parse(parser, value)?);
            Ok(())
        });
    }

    fn boxes(&mut self, style: &ir::Style) {
        self.single_property("display", style.display, |_, display| {
            Ok(Decl::Display(match display {
                ir::Display::Block => Display::Block,
                ir::Display::Inline => Display::Inline,
                ir::Display::InlineBlock => Display::InlineBlock,
                ir::Display::Flex => Display::Flex,
                ir::Display::InlineFlex => Display::InlineFlex,
                ir::Display::Grid => Display::Grid,
                ir::Display::InlineGrid => Display::InlineGrid,
                ir::Display::None => Display::None,
            }))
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
            self.single_property(property, value, |parser, value| {
                Ok(decl(parser.size(value, maximum)?))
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
            self.property(property, value.as_ref(), |parser, value, decls| {
                let length = parser.length(value)?;
                decls.extend(sides.iter().map(|side| Decl::Padding(*side, length)));
                Ok(())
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
            self.property(property, value.as_ref(), |parser, value, decls| {
                let margin = parser.length_or_auto(value)?;
                decls.extend(sides.iter().map(|side| Decl::Margin(*side, margin)));
                Ok(())
            });
        }
    }

    fn flex_and_grid(&mut self, style: &ir::Style) {
        self.single_property("flexDirection", style.flex_direction, |_, direction| {
            Ok(Decl::FlexDirection(match direction {
                ir::FlexDirection::Row => FlexDirection::Row,
                ir::FlexDirection::RowReverse => FlexDirection::RowReverse,
                ir::FlexDirection::Column => FlexDirection::Column,
                ir::FlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
            }))
        });
        self.single_property("flexWrap", style.flex_wrap, |_, wrap| {
            Ok(Decl::FlexWrap(match wrap {
                ir::FlexWrap::Nowrap => FlexWrap::NoWrap,
                ir::FlexWrap::Wrap => FlexWrap::Wrap,
                ir::FlexWrap::WrapReverse => FlexWrap::WrapReverse,
            }))
        });
        self.single_property("flexGrow", style.flex_grow, |_, grow| {
            non_negative(grow).map(Decl::FlexGrow)
        });
        self.single_property("flexShrink", style.flex_shrink, |_, shrink| {
            non_negative(shrink).map(Decl::FlexShrink)
        });
        self.single_property("flexBasis", style.flex_basis.as_ref(), |parser, basis| {
            Ok(Decl::FlexBasis(parser.size(basis, false)?))
        });
        self.single_property("alignItems", style.align_items, |_, align| {
            Ok(Decl::AlignItems(match align {
                ir::AlignItems::Start | ir::AlignItems::FlexStart => Align::At(Alignment::Start),
                ir::AlignItems::End | ir::AlignItems::FlexEnd => Align::At(Alignment::End),
                ir::AlignItems::Center => Align::At(Alignment::Center),
                ir::AlignItems::Baseline => Align::Baseline,
                ir::AlignItems::Stretch => Align::Stretch,
            }))
        });
        self.single_property("alignSelf", style.align_self, |_, align| {
            Ok(Decl::AlignSelf(match align {
                ir::AlignSelf::Auto => Align::Auto,
                ir::AlignSelf::Start | ir::AlignSelf::FlexStart => Align::At(Alignment::Start),
                ir::AlignSelf::End | ir::AlignSelf::FlexEnd => Align::At(Alignment::End),
                ir::AlignSelf::Center => Align::At(Alignment::Center),
                ir::AlignSelf::Baseline => Align::Baseline,
                ir::AlignSelf::Stretch => Align::Stretch,
            }))
        });
        self.single_property("justifyContent", style.justify_content, |_, justify| {
            Ok(Decl::JustifyContent(match justify {
                ir::JustifyContent::Normal => Distribute::Normal,
                ir::JustifyContent::Start | ir::JustifyContent::FlexStart => {
                    Distribute::At(Alignment::Start)
                }
                ir::JustifyContent::End | ir::JustifyContent::FlexEnd => {
                    Distribute::At(Alignment::End)
                }
                ir::JustifyContent::Center => Distribute::At(Alignment::Center),
                ir::JustifyContent::SpaceBetween => Distribute::SpaceBetween,
                ir::JustifyContent::SpaceAround => Distribute::SpaceAround,
                ir::JustifyContent::SpaceEvenly => Distribute::SpaceEvenly,
                ir::JustifyContent::Stretch => Distribute::Stretch,
            }))
        });
        self.property("gap", style.gap.as_ref(), |parser, gap, decls| {
            let gap = parser.length(gap)?;
            decls.extend([Decl::RowGap(gap), Decl::ColumnGap(gap)]);
            Ok(())
        });
        self.single_property("rowGap", style.row_gap.as_ref(), |parser, gap| {
            Ok(Decl::RowGap(parser.length(gap)?))
        });
        self.single_property("columnGap", style.column_gap.as_ref(), |parser, gap| {
            Ok(Decl::ColumnGap(parser.length(gap)?))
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
            self.single_property(property, value, |parser, text| {
                if text.trim() == "none" {
                    return Ok(decl(GridTemplate::None));
                }
                let resolved = parser.css(text)?;
                let tracks = parse_track_list(&resolved, parser.theme.units())
                    .ok_or_else(|| format!("`{text}` is not a track list"))?;
                Ok(decl(GridTemplate::Tracks(tracks.into())))
            });
        }
    }

    fn paint(&mut self, style: &ir::Style) {
        self.single_property(
            "backgroundColor",
            style.background_color.as_deref(),
            |parser, text| Ok(Decl::BackgroundColor(parser.color(text)?)),
        );
        self.property(
            "borderWidth",
            style.border_width.as_ref(),
            |parser, width, decls| {
                let width = parser.length(width)?;
                decls.extend(Side::ALL.iter().map(|side| Decl::BorderWidth(*side, width)));
                Ok(())
            },
        );
        self.property(
            "borderColor",
            style.border_color.as_deref(),
            |parser, text, decls| {
                let color = parser.color(text)?;
                decls.extend(Side::ALL.iter().map(|side| Decl::BorderColor(*side, color)));
                Ok(())
            },
        );
        self.single_property("borderStyle", style.border_style, |_, border| {
            Ok(Decl::BorderStyle(match border {
                ir::BorderStyle::Solid => BorderStyle::Solid,
                ir::BorderStyle::Dashed => BorderStyle::Dashed,
                ir::BorderStyle::Dotted => BorderStyle::Dotted,
                ir::BorderStyle::Double => BorderStyle::Double,
                ir::BorderStyle::Hidden => BorderStyle::Hidden,
                ir::BorderStyle::None => BorderStyle::None,
            }))
        });
        self.property(
            "borderRadius",
            style.border_radius.as_ref(),
            |parser, radius, decls| {
                let radius = parser.length(radius)?;
                decls.extend(
                    Corner::ALL
                        .iter()
                        .map(|corner| Decl::Radius(*corner, radius)),
                );
                Ok(())
            },
        );
        self.single_property("opacity", style.opacity, |_, opacity| {
            if (0.0..=1.0).contains(&opacity) {
                Ok(Decl::Opacity(opacity))
            } else {
                Err(format!("opacity `{opacity}` is outside 0 to 1"))
            }
        });
    }

    fn text(&mut self, style: &ir::Style) {
        self.single_property("color", style.color.as_deref(), |parser, text| {
            Ok(Decl::Color(parser.color(text)?))
        });
        self.single_property(
            "fontFamily",
            style.font_family.as_deref(),
            |parser, text| {
                let families = parse_font_family(&parser.css(text)?);
                if families.is_empty() {
                    return Err("a font family is required".into());
                }
                Ok(Decl::FontFamily(families))
            },
        );
        self.single_property("fontSize", style.font_size.as_ref(), |parser, size| {
            let size = parser.length(size)?;
            // CSS rejects a negative font size, as for classes.
            if size.is_negative() {
                return Err("a font size cannot be negative".into());
            }
            Ok(Decl::FontSize(size))
        });
        self.single_property("fontWeight", style.font_weight, |_, weight| {
            if (1..=1000).contains(&weight) {
                Ok(Decl::FontWeight(weight))
            } else {
                Err(format!("font weight `{weight}` is outside 1 to 1000"))
            }
        });
        self.single_property("fontStyle", style.font_style, |_, font_style| {
            Ok(Decl::FontStyle(match font_style {
                ir::FontStyle::Normal => FontStyle::Normal,
                ir::FontStyle::Italic => FontStyle::Italic,
            }))
        });
        if let Some(value) = style.font_synthesis {
            self.decls.push(Decl::FontSynthesis(value));
        }
        self.single_property(
            "fontStretch",
            style.font_stretch.as_ref(),
            |parser, stretch| {
                let percent = match stretch {
                    ir::FontStretch::Percent(percent) => {
                        Some(*percent).filter(|percent| (50.0..=200.0).contains(percent))
                    }
                    ir::FontStretch::Css(text) => parse_font_stretch(&parser.css(text)?),
                };
                percent.map(Decl::FontStretch).ok_or_else(|| {
                    "not a font-stretch keyword or a percentage from 50 to 200".into()
                })
            },
        );
        self.single_property(
            "fontVariationSettings",
            style.font_variation_settings.as_deref(),
            |parser, text| {
                parse_font_variation_settings(&parser.css(text)?)
                    .map(Decl::FontVariationSettings)
                    .ok_or_else(|| format!("`{text}` is not a font-variation-settings value"))
            },
        );
        self.single_property("lineHeight", style.line_height.as_ref(), |parser, value| {
            let line_height = match value {
                ir::LineHeight::Multiplier(multiplier)
                    if is_line_height_multiplier(*multiplier) =>
                {
                    LineHeight::Multiplier(*multiplier)
                }
                ir::LineHeight::Multiplier(multiplier) => {
                    return Err(format!("`{multiplier}` is not a line height"));
                }
                ir::LineHeight::Css(text) => {
                    parse_line_height(&parser.css(text)?, parser.theme.units())
                        .ok_or_else(|| format!("`{text}` is not a line height"))?
                }
            };
            Ok(Decl::LineHeight(line_height))
        });
        self.single_property(
            "letterSpacing",
            style.letter_spacing.as_ref(),
            |parser, spacing| Ok(Decl::LetterSpacing(parser.length(spacing)?)),
        );
        self.single_property("textAlign", style.text_align, |_, align| {
            Ok(Decl::TextAlign(TextAlign::from(align)))
        });
        self.single_property("textDecoration", style.text_decoration, |_, line| {
            Ok(Decl::TextDecorationLine(match line {
                ir::TextDecoration::None => None,
                ir::TextDecoration::Underline => Some(TextDecorationLine::Underline),
                ir::TextDecoration::Overline => Some(TextDecorationLine::Overline),
                ir::TextDecoration::LineThrough => Some(TextDecorationLine::LineThrough),
            }))
        });
        self.single_property("textTransform", style.text_transform, |_, transform| {
            Ok(Decl::TextTransform(match transform {
                ir::TextTransform::None => TextTransform::None,
                ir::TextTransform::Uppercase => TextTransform::Uppercase,
                ir::TextTransform::Lowercase => TextTransform::Lowercase,
                ir::TextTransform::Capitalize => TextTransform::Capitalize,
            }))
        });
        self.property("whiteSpace", style.white_space, |_, value, decls| {
            let (collapse, wrap) = match value {
                ir::WhiteSpace::Normal => (WhiteSpaceCollapse::Collapse, TextWrapMode::Wrap),
                ir::WhiteSpace::NoWrap => (WhiteSpaceCollapse::Collapse, TextWrapMode::NoWrap),
                ir::WhiteSpace::Pre => (WhiteSpaceCollapse::Preserve, TextWrapMode::NoWrap),
                ir::WhiteSpace::PreLine => (WhiteSpaceCollapse::PreserveBreaks, TextWrapMode::Wrap),
                ir::WhiteSpace::PreWrap => (WhiteSpaceCollapse::Preserve, TextWrapMode::Wrap),
                ir::WhiteSpace::BreakSpaces => {
                    (WhiteSpaceCollapse::BreakSpaces, TextWrapMode::Wrap)
                }
            };
            decls.extend([Decl::WhiteSpaceCollapse(collapse), Decl::TextWrapMode(wrap)]);
            Ok(())
        });
        self.single_property("wordBreak", style.word_break, |_, value| {
            Ok(Decl::WordBreak(value))
        });
        self.single_property("overflowWrap", style.overflow_wrap, |_, value| {
            Ok(Decl::OverflowWrap(value))
        });
        self.single_property("hyphens", style.hyphens, |_, hyphens| {
            Ok(Decl::Hyphens(match hyphens {
                ir::Hyphens::None => Hyphens::None,
                ir::Hyphens::Manual => Hyphens::Manual,
                ir::Hyphens::Auto => Hyphens::Auto,
            }))
        });
        self.single_property("textWrapStyle", style.text_wrap_style, |_, wrap| {
            Ok(Decl::TextWrapStyle(match wrap {
                ir::TextWrapStyle::Auto => TextWrapStyle::Auto,
                ir::TextWrapStyle::Balance => TextWrapStyle::Balance,
                ir::TextWrapStyle::Pretty => TextWrapStyle::Pretty,
            }))
        });
        self.single_property(
            "listStyleType",
            style.list_style_type.as_deref(),
            |parser, text| {
                ListStyleType::parse(&parser.css(text)?)
                    .map(Decl::ListStyleType)
                    .ok_or_else(|| format!("`{text}` is not a marker; use {LIST_STYLE_TYPES}"))
            },
        );
        self.single_property(
            "listStylePosition",
            style.list_style_position,
            |_, position| {
                Ok(Decl::ListStylePosition(match position {
                    ir::ListStylePosition::Outside => ListStylePosition::Outside,
                    ir::ListStylePosition::Inside => ListStylePosition::Inside,
                }))
            },
        );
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
        self.single_property("breakBefore", style.break_before, |_, value| {
            Ok(Decl::BreakBefore(between(value)))
        });
        self.single_property("breakAfter", style.break_after, |_, value| {
            Ok(Decl::BreakAfter(between(value)))
        });
        self.single_property("breakInside", style.break_inside, |_, value| {
            Ok(Decl::BreakInside(match value {
                ir::BreakInside::Auto => BreakInside::Auto,
                ir::BreakInside::Avoid => BreakInside::Avoid,
                ir::BreakInside::AvoidPage => BreakInside::AvoidPage,
                ir::BreakInside::AvoidColumn => BreakInside::AvoidColumn,
            }))
        });
        self.single_property("widows", style.widows, |_, lines| {
            line_count(lines).map(Decl::Widows)
        });
        self.single_property("orphans", style.orphans, |_, lines| {
            line_count(lines).map(Decl::Orphans)
        });
    }

    fn images(&mut self, style: &ir::Style) {
        self.single_property("objectFit", style.object_fit, |_, fit| {
            Ok(Decl::ObjectFit(match fit {
                ir::ObjectFit::Fill => ObjectFit::Fill,
                ir::ObjectFit::Contain => ObjectFit::Contain,
                ir::ObjectFit::Cover => ObjectFit::Cover,
                ir::ObjectFit::None => ObjectFit::None,
                ir::ObjectFit::ScaleDown => ObjectFit::ScaleDown,
            }))
        });
        self.single_property("objectPosition", style.object_position, |_, position| {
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
            Ok(Decl::ObjectPosition(ObjectPosition { x, y }))
        });
    }

    fn tables(&mut self, style: &ir::Style) {
        self.single_property("verticalAlign", style.vertical_align, |_, align| {
            Ok(Decl::VerticalAlign(match align {
                ir::VerticalAlign::Baseline => VerticalAlign::Baseline,
                ir::VerticalAlign::Top => VerticalAlign::Top,
                ir::VerticalAlign::Middle => VerticalAlign::Middle,
                ir::VerticalAlign::Bottom => VerticalAlign::Bottom,
                ir::VerticalAlign::TextTop => VerticalAlign::TextTop,
                ir::VerticalAlign::TextBottom => VerticalAlign::TextBottom,
                ir::VerticalAlign::Sub => VerticalAlign::Sub,
                ir::VerticalAlign::Super => VerticalAlign::Super,
            }))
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
