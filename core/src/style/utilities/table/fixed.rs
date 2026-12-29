//! Utilities without a value, such as `flex` and `italic`.

use crate::ir::{OverflowWrap, WordBreak};
use crate::style::align::{Align, Alignment, Distribute};
use crate::style::background::{BackgroundDecl, BackgroundRepeat, BackgroundSize};
use crate::style::between::BetweenDecl;
use crate::style::decl::{
    AspectRatio, BorderStyle, BreakBetween, BreakInside, Decl, Display, FlexDirection, FlexWrap,
    FontStyle, GridLine, Hyphens, LengthOrAuto, NumericVariant, ObjectFit, ObjectPosition,
    Overflow, Position, Size, TextAlign, TextDecorationLine, TextDecorationStyle, TextOverflow,
    TextTransform, TextWrapStyle, VerticalAlign,
};
use crate::style::list::{ListStylePosition, ListStyleType, Numbering, Symbol};
use crate::style::shadow::{ShadowDecl, ShadowSide};
use crate::style::transform::{Axis, TransformDecl};
use crate::style::units::Length;
use crate::text::{TextWrapMode, WhiteSpaceCollapse};

/// A utility without a value.
pub(crate) struct Static {
    pub(crate) name: &'static str,
    pub(crate) decls: &'static [Decl],
}

const fn utility(name: &'static str, decls: &'static [Decl]) -> Static {
    Static { name, decls }
}

const AUTO: Size = Size::Auto;

/// `transform-origin` in percent of the box.
const fn origin(x: f32, y: f32) -> TransformDecl {
    TransformDecl::Origin([Length::percent(x), Length::percent(y)])
}

/// `background-position` in percent of the free space.
const fn place(x: f32, y: f32) -> BackgroundDecl {
    BackgroundDecl::Position([Length::percent(x), Length::percent(y)])
}

const fn background_size(size: BackgroundSize) -> BackgroundDecl {
    BackgroundDecl::Size(size)
}

const fn repeat(x: BackgroundRepeat, y: BackgroundRepeat) -> BackgroundDecl {
    BackgroundDecl::Repeat([x, y])
}

pub(crate) const STATIC: &[Static] = &[
    utility("block", &[Decl::Display(Display::Block)]),
    utility("inline", &[Decl::Display(Display::Inline)]),
    utility("inline-block", &[Decl::Display(Display::InlineBlock)]),
    utility("flex", &[Decl::Display(Display::Flex)]),
    utility("inline-flex", &[Decl::Display(Display::InlineFlex)]),
    utility("grid", &[Decl::Display(Display::Grid)]),
    utility("inline-grid", &[Decl::Display(Display::InlineGrid)]),
    utility("hidden", &[Decl::Display(Display::None)]),
    utility("static", &[Decl::Position(Position::Static)]),
    utility("relative", &[Decl::Position(Position::Relative)]),
    utility("absolute", &[Decl::Position(Position::Absolute)]),
    utility("aspect-auto", &[Decl::AspectRatio(AspectRatio::Auto)]),
    utility(
        "aspect-square",
        &[Decl::AspectRatio(AspectRatio::Ratio(1.0))],
    ),
    utility("flex-row", &[Decl::FlexDirection(FlexDirection::Row)]),
    utility(
        "flex-row-reverse",
        &[Decl::FlexDirection(FlexDirection::RowReverse)],
    ),
    utility("flex-col", &[Decl::FlexDirection(FlexDirection::Column)]),
    utility(
        "flex-col-reverse",
        &[Decl::FlexDirection(FlexDirection::ColumnReverse)],
    ),
    utility("flex-wrap", &[Decl::FlexWrap(FlexWrap::Wrap)]),
    utility(
        "flex-wrap-reverse",
        &[Decl::FlexWrap(FlexWrap::WrapReverse)],
    ),
    utility("flex-nowrap", &[Decl::FlexWrap(FlexWrap::NoWrap)]),
    utility(
        "flex-auto",
        &[
            Decl::FlexGrow(1.0),
            Decl::FlexShrink(1.0),
            Decl::FlexBasis(AUTO),
        ],
    ),
    utility(
        "flex-initial",
        &[
            Decl::FlexGrow(0.0),
            Decl::FlexShrink(1.0),
            Decl::FlexBasis(AUTO),
        ],
    ),
    utility(
        "flex-none",
        &[
            Decl::FlexGrow(0.0),
            Decl::FlexShrink(0.0),
            Decl::FlexBasis(AUTO),
        ],
    ),
    utility(
        "items-start",
        &[Decl::AlignItems(Align::At(Alignment::Start))],
    ),
    utility("items-end", &[Decl::AlignItems(Align::At(Alignment::End))]),
    utility(
        "items-end-safe",
        &[Decl::AlignItems(Align::At(Alignment::SafeEnd))],
    ),
    utility(
        "items-center",
        &[Decl::AlignItems(Align::At(Alignment::Center))],
    ),
    utility(
        "items-center-safe",
        &[Decl::AlignItems(Align::At(Alignment::SafeCenter))],
    ),
    utility("items-baseline", &[Decl::AlignItems(Align::Baseline)]),
    utility("items-stretch", &[Decl::AlignItems(Align::Stretch)]),
    utility("self-auto", &[Decl::AlignSelf(Align::Auto)]),
    utility(
        "self-start",
        &[Decl::AlignSelf(Align::At(Alignment::Start))],
    ),
    utility("self-end", &[Decl::AlignSelf(Align::At(Alignment::End))]),
    utility(
        "self-end-safe",
        &[Decl::AlignSelf(Align::At(Alignment::SafeEnd))],
    ),
    utility(
        "self-center",
        &[Decl::AlignSelf(Align::At(Alignment::Center))],
    ),
    utility(
        "self-center-safe",
        &[Decl::AlignSelf(Align::At(Alignment::SafeCenter))],
    ),
    utility("self-baseline", &[Decl::AlignSelf(Align::Baseline)]),
    utility("self-stretch", &[Decl::AlignSelf(Align::Stretch)]),
    utility("justify-items-normal", &[Decl::JustifyItems(Align::Auto)]),
    utility(
        "justify-items-start",
        &[Decl::JustifyItems(Align::At(Alignment::BoxStart))],
    ),
    utility(
        "justify-items-end",
        &[Decl::JustifyItems(Align::At(Alignment::BoxEnd))],
    ),
    utility(
        "justify-items-end-safe",
        &[Decl::JustifyItems(Align::At(Alignment::SafeBoxEnd))],
    ),
    utility(
        "justify-items-center",
        &[Decl::JustifyItems(Align::At(Alignment::Center))],
    ),
    utility(
        "justify-items-center-safe",
        &[Decl::JustifyItems(Align::At(Alignment::SafeCenter))],
    ),
    utility(
        "justify-items-stretch",
        &[Decl::JustifyItems(Align::Stretch)],
    ),
    utility("justify-self-auto", &[Decl::JustifySelf(Align::Auto)]),
    utility(
        "justify-self-start",
        &[Decl::JustifySelf(Align::At(Alignment::Start))],
    ),
    utility(
        "justify-self-end",
        &[Decl::JustifySelf(Align::At(Alignment::End))],
    ),
    utility(
        "justify-self-end-safe",
        &[Decl::JustifySelf(Align::At(Alignment::SafeEnd))],
    ),
    utility(
        "justify-self-center",
        &[Decl::JustifySelf(Align::At(Alignment::Center))],
    ),
    utility(
        "justify-self-center-safe",
        &[Decl::JustifySelf(Align::At(Alignment::SafeCenter))],
    ),
    utility("justify-self-stretch", &[Decl::JustifySelf(Align::Stretch)]),
    utility(
        "place-items-start",
        &[
            Decl::AlignItems(Align::At(Alignment::BoxStart)),
            Decl::JustifyItems(Align::At(Alignment::BoxStart)),
        ],
    ),
    utility(
        "place-items-end",
        &[
            Decl::AlignItems(Align::At(Alignment::BoxEnd)),
            Decl::JustifyItems(Align::At(Alignment::BoxEnd)),
        ],
    ),
    utility(
        "place-items-end-safe",
        &[
            Decl::AlignItems(Align::At(Alignment::SafeBoxEnd)),
            Decl::JustifyItems(Align::At(Alignment::SafeBoxEnd)),
        ],
    ),
    utility(
        "place-items-center",
        &[
            Decl::AlignItems(Align::At(Alignment::Center)),
            Decl::JustifyItems(Align::At(Alignment::Center)),
        ],
    ),
    utility(
        "place-items-center-safe",
        &[
            Decl::AlignItems(Align::At(Alignment::SafeCenter)),
            Decl::JustifyItems(Align::At(Alignment::SafeCenter)),
        ],
    ),
    utility(
        "place-items-baseline",
        &[
            Decl::AlignItems(Align::Baseline),
            Decl::JustifyItems(Align::Baseline),
        ],
    ),
    utility(
        "place-items-stretch",
        &[
            Decl::AlignItems(Align::Stretch),
            Decl::JustifyItems(Align::Stretch),
        ],
    ),
    utility(
        "place-self-auto",
        &[Decl::AlignSelf(Align::Auto), Decl::JustifySelf(Align::Auto)],
    ),
    utility(
        "place-self-start",
        &[
            Decl::AlignSelf(Align::At(Alignment::BoxStart)),
            Decl::JustifySelf(Align::At(Alignment::BoxStart)),
        ],
    ),
    utility(
        "place-self-end",
        &[
            Decl::AlignSelf(Align::At(Alignment::BoxEnd)),
            Decl::JustifySelf(Align::At(Alignment::BoxEnd)),
        ],
    ),
    utility(
        "place-self-end-safe",
        &[
            Decl::AlignSelf(Align::At(Alignment::SafeBoxEnd)),
            Decl::JustifySelf(Align::At(Alignment::SafeBoxEnd)),
        ],
    ),
    utility(
        "place-self-center",
        &[
            Decl::AlignSelf(Align::At(Alignment::Center)),
            Decl::JustifySelf(Align::At(Alignment::Center)),
        ],
    ),
    utility(
        "place-self-center-safe",
        &[
            Decl::AlignSelf(Align::At(Alignment::SafeCenter)),
            Decl::JustifySelf(Align::At(Alignment::SafeCenter)),
        ],
    ),
    utility(
        "place-self-stretch",
        &[
            Decl::AlignSelf(Align::Stretch),
            Decl::JustifySelf(Align::Stretch),
        ],
    ),
    utility(
        "justify-normal",
        &[Decl::JustifyContent(Distribute::Normal)],
    ),
    utility(
        "justify-start",
        &[Decl::JustifyContent(Distribute::At(Alignment::Start))],
    ),
    utility(
        "justify-end",
        &[Decl::JustifyContent(Distribute::At(Alignment::End))],
    ),
    utility(
        "justify-end-safe",
        &[Decl::JustifyContent(Distribute::At(Alignment::SafeEnd))],
    ),
    utility(
        "justify-center",
        &[Decl::JustifyContent(Distribute::At(Alignment::Center))],
    ),
    utility(
        "justify-center-safe",
        &[Decl::JustifyContent(Distribute::At(Alignment::SafeCenter))],
    ),
    utility(
        "justify-between",
        &[Decl::JustifyContent(Distribute::SpaceBetween)],
    ),
    utility(
        "justify-around",
        &[Decl::JustifyContent(Distribute::SpaceAround)],
    ),
    utility(
        "justify-evenly",
        &[Decl::JustifyContent(Distribute::SpaceEvenly)],
    ),
    utility(
        "justify-stretch",
        &[Decl::JustifyContent(Distribute::Stretch)],
    ),
    utility("content-normal", &[Decl::AlignContent(Distribute::Normal)]),
    utility(
        "content-start",
        &[Decl::AlignContent(Distribute::At(Alignment::Start))],
    ),
    utility(
        "content-end",
        &[Decl::AlignContent(Distribute::At(Alignment::End))],
    ),
    utility(
        "content-end-safe",
        &[Decl::AlignContent(Distribute::At(Alignment::SafeEnd))],
    ),
    utility(
        "content-center",
        &[Decl::AlignContent(Distribute::At(Alignment::Center))],
    ),
    utility(
        "content-center-safe",
        &[Decl::AlignContent(Distribute::At(Alignment::SafeCenter))],
    ),
    utility(
        "content-between",
        &[Decl::AlignContent(Distribute::SpaceBetween)],
    ),
    utility(
        "content-around",
        &[Decl::AlignContent(Distribute::SpaceAround)],
    ),
    utility(
        "content-evenly",
        &[Decl::AlignContent(Distribute::SpaceEvenly)],
    ),
    utility(
        "content-stretch",
        &[Decl::AlignContent(Distribute::Stretch)],
    ),
    utility(
        "place-content-start",
        &[
            Decl::AlignContent(Distribute::At(Alignment::BoxStart)),
            Decl::JustifyContent(Distribute::At(Alignment::BoxStart)),
        ],
    ),
    utility(
        "place-content-end",
        &[
            Decl::AlignContent(Distribute::At(Alignment::BoxEnd)),
            Decl::JustifyContent(Distribute::At(Alignment::BoxEnd)),
        ],
    ),
    utility(
        "place-content-end-safe",
        &[
            Decl::AlignContent(Distribute::At(Alignment::SafeBoxEnd)),
            Decl::JustifyContent(Distribute::At(Alignment::SafeBoxEnd)),
        ],
    ),
    utility(
        "place-content-center",
        &[
            Decl::AlignContent(Distribute::At(Alignment::Center)),
            Decl::JustifyContent(Distribute::At(Alignment::Center)),
        ],
    ),
    utility(
        "place-content-center-safe",
        &[
            Decl::AlignContent(Distribute::At(Alignment::SafeCenter)),
            Decl::JustifyContent(Distribute::At(Alignment::SafeCenter)),
        ],
    ),
    utility(
        "place-content-between",
        &[
            Decl::AlignContent(Distribute::SpaceBetween),
            Decl::JustifyContent(Distribute::SpaceBetween),
        ],
    ),
    utility(
        "place-content-around",
        &[
            Decl::AlignContent(Distribute::SpaceAround),
            Decl::JustifyContent(Distribute::SpaceAround),
        ],
    ),
    utility(
        "place-content-evenly",
        &[
            Decl::AlignContent(Distribute::SpaceEvenly),
            Decl::JustifyContent(Distribute::SpaceEvenly),
        ],
    ),
    utility(
        "place-content-stretch",
        &[
            Decl::AlignContent(Distribute::Stretch),
            Decl::JustifyContent(Distribute::Stretch),
        ],
    ),
    utility(
        "col-auto",
        &[
            Decl::GridColumnStart(GridLine::Auto),
            Decl::GridColumnEnd(GridLine::Auto),
        ],
    ),
    utility(
        "row-auto",
        &[
            Decl::GridRowStart(GridLine::Auto),
            Decl::GridRowEnd(GridLine::Auto),
        ],
    ),
    utility("order-first", &[Decl::Order(i32::MIN)]),
    utility("order-last", &[Decl::Order(i32::MAX)]),
    utility("order-none", &[Decl::Order(0)]),
    utility("text-left", &[Decl::TextAlign(TextAlign::Left)]),
    utility("text-center", &[Decl::TextAlign(TextAlign::Center)]),
    utility("text-right", &[Decl::TextAlign(TextAlign::Right)]),
    utility("text-justify", &[Decl::TextAlign(TextAlign::Justify)]),
    utility("text-start", &[Decl::TextAlign(TextAlign::Start)]),
    utility("text-end", &[Decl::TextAlign(TextAlign::End)]),
    utility("italic", &[Decl::FontStyle(FontStyle::Italic)]),
    utility("not-italic", &[Decl::FontStyle(FontStyle::Normal)]),
    utility(
        "underline",
        &[Decl::TextDecorationLine(Some(
            TextDecorationLine::Underline,
        ))],
    ),
    utility(
        "overline",
        &[Decl::TextDecorationLine(Some(TextDecorationLine::Overline))],
    ),
    utility(
        "line-through",
        &[Decl::TextDecorationLine(Some(
            TextDecorationLine::LineThrough,
        ))],
    ),
    utility("no-underline", &[Decl::TextDecorationLine(None)]),
    utility(
        "underline-offset-auto",
        &[Decl::TextUnderlineOffset(LengthOrAuto::Auto)],
    ),
    utility(
        "decoration-solid",
        &[Decl::TextDecorationStyle(TextDecorationStyle::Solid)],
    ),
    utility(
        "decoration-double",
        &[Decl::TextDecorationStyle(TextDecorationStyle::Double)],
    ),
    utility(
        "decoration-dotted",
        &[Decl::TextDecorationStyle(TextDecorationStyle::Dotted)],
    ),
    utility(
        "decoration-dashed",
        &[Decl::TextDecorationStyle(TextDecorationStyle::Dashed)],
    ),
    utility(
        "decoration-wavy",
        &[Decl::TextDecorationStyle(TextDecorationStyle::Wavy)],
    ),
    utility(
        "decoration-auto",
        &[Decl::TextDecorationThickness(LengthOrAuto::Auto)],
    ),
    utility(
        "decoration-from-font",
        &[Decl::TextDecorationThickness(LengthOrAuto::Auto)],
    ),
    utility(
        "uppercase",
        &[Decl::TextTransform(TextTransform::Uppercase)],
    ),
    utility(
        "lowercase",
        &[Decl::TextTransform(TextTransform::Lowercase)],
    ),
    utility(
        "capitalize",
        &[Decl::TextTransform(TextTransform::Capitalize)],
    ),
    utility("normal-case", &[Decl::TextTransform(TextTransform::None)]),
    // Tailwind writes all four classes as the `text-wrap` shorthand, which
    // sets both `text-wrap-mode` and `text-wrap-style`, so the last of them
    // wins, as in tailwind-merge. It leaves white space collapsing alone.
    utility(
        "text-wrap",
        &[
            Decl::TextWrapMode(TextWrapMode::Wrap),
            Decl::TextWrapStyle(TextWrapStyle::Auto),
        ],
    ),
    utility(
        "text-nowrap",
        &[
            Decl::TextWrapMode(TextWrapMode::NoWrap),
            Decl::TextWrapStyle(TextWrapStyle::Auto),
        ],
    ),
    utility(
        "text-balance",
        &[
            Decl::TextWrapMode(TextWrapMode::Wrap),
            Decl::TextWrapStyle(TextWrapStyle::Balance),
        ],
    ),
    utility(
        "text-pretty",
        &[
            Decl::TextWrapMode(TextWrapMode::Wrap),
            Decl::TextWrapStyle(TextWrapStyle::Pretty),
        ],
    ),
    // `white-space` is a shorthand for `white-space-collapse` and
    // `text-wrap-mode`.
    utility(
        "whitespace-normal",
        &[
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::Collapse),
            Decl::TextWrapMode(TextWrapMode::Wrap),
        ],
    ),
    utility(
        "whitespace-nowrap",
        &[
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::Collapse),
            Decl::TextWrapMode(TextWrapMode::NoWrap),
        ],
    ),
    utility(
        "whitespace-pre",
        &[
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::Preserve),
            Decl::TextWrapMode(TextWrapMode::NoWrap),
        ],
    ),
    utility(
        "whitespace-pre-line",
        &[
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::PreserveBreaks),
            Decl::TextWrapMode(TextWrapMode::Wrap),
        ],
    ),
    utility(
        "whitespace-pre-wrap",
        &[
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::Preserve),
            Decl::TextWrapMode(TextWrapMode::Wrap),
        ],
    ),
    utility(
        "whitespace-break-spaces",
        &[
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::BreakSpaces),
            Decl::TextWrapMode(TextWrapMode::Wrap),
        ],
    ),
    utility("wrap-normal", &[Decl::OverflowWrap(OverflowWrap::Normal)]),
    utility(
        "wrap-break-word",
        &[Decl::OverflowWrap(OverflowWrap::BreakWord)],
    ),
    utility(
        "wrap-anywhere",
        &[Decl::OverflowWrap(OverflowWrap::Anywhere)],
    ),
    utility(
        "break-words",
        &[Decl::OverflowWrap(OverflowWrap::BreakWord)],
    ),
    utility(
        "break-normal",
        &[
            Decl::OverflowWrap(OverflowWrap::Normal),
            Decl::WordBreak(WordBreak::Normal),
        ],
    ),
    utility("break-all", &[Decl::WordBreak(WordBreak::BreakAll)]),
    utility("break-keep", &[Decl::WordBreak(WordBreak::KeepAll)]),
    utility(
        "truncate",
        &[
            Decl::Overflow(Overflow::Hidden),
            Decl::TextOverflow(TextOverflow::Ellipsis),
            Decl::WhiteSpaceCollapse(WhiteSpaceCollapse::Collapse),
            Decl::TextWrapMode(TextWrapMode::NoWrap),
        ],
    ),
    utility(
        "text-ellipsis",
        &[Decl::TextOverflow(TextOverflow::Ellipsis)],
    ),
    utility("text-clip", &[Decl::TextOverflow(TextOverflow::Clip)]),
    utility("hyphens-none", &[Decl::Hyphens(Hyphens::None)]),
    utility("hyphens-manual", &[Decl::Hyphens(Hyphens::Manual)]),
    utility("hyphens-auto", &[Decl::Hyphens(Hyphens::Auto)]),
    utility(
        "normal-nums",
        &[Decl::NumericVariant(NumericVariant::Normal)],
    ),
    utility(
        "tabular-nums",
        &[Decl::NumericVariant(NumericVariant::TabularNums)],
    ),
    utility(
        "proportional-nums",
        &[Decl::NumericVariant(NumericVariant::ProportionalNums)],
    ),
    utility(
        "lining-nums",
        &[Decl::NumericVariant(NumericVariant::LiningNums)],
    ),
    utility(
        "oldstyle-nums",
        &[Decl::NumericVariant(NumericVariant::OldstyleNums)],
    ),
    utility("ordinal", &[Decl::NumericVariant(NumericVariant::Ordinal)]),
    utility(
        "slashed-zero",
        &[Decl::NumericVariant(NumericVariant::SlashedZero)],
    ),
    utility(
        "diagonal-fractions",
        &[Decl::NumericVariant(NumericVariant::DiagonalFractions)],
    ),
    utility(
        "stacked-fractions",
        &[Decl::NumericVariant(NumericVariant::StackedFractions)],
    ),
    utility("bg-none", &[Decl::BackgroundImage(None)]),
    // The image behind a box.
    utility(
        "bg-auto",
        &[Decl::Background(background_size(BackgroundSize::Auto))],
    ),
    utility(
        "bg-cover",
        &[Decl::Background(background_size(BackgroundSize::Cover))],
    ),
    utility(
        "bg-contain",
        &[Decl::Background(background_size(BackgroundSize::Contain))],
    ),
    utility(
        "bg-repeat",
        &[Decl::Background(repeat(
            BackgroundRepeat::Repeat,
            BackgroundRepeat::Repeat,
        ))],
    ),
    utility(
        "bg-no-repeat",
        &[Decl::Background(repeat(
            BackgroundRepeat::Once,
            BackgroundRepeat::Once,
        ))],
    ),
    utility(
        "bg-repeat-x",
        &[Decl::Background(repeat(
            BackgroundRepeat::Repeat,
            BackgroundRepeat::Once,
        ))],
    ),
    utility(
        "bg-repeat-y",
        &[Decl::Background(repeat(
            BackgroundRepeat::Once,
            BackgroundRepeat::Repeat,
        ))],
    ),
    utility(
        "bg-repeat-round",
        &[Decl::Background(repeat(
            BackgroundRepeat::Round,
            BackgroundRepeat::Round,
        ))],
    ),
    utility(
        "bg-repeat-space",
        &[Decl::Background(repeat(
            BackgroundRepeat::Space,
            BackgroundRepeat::Space,
        ))],
    ),
    utility("bg-center", &[Decl::Background(place(50.0, 50.0))]),
    utility("bg-top", &[Decl::Background(place(50.0, 0.0))]),
    utility("bg-bottom", &[Decl::Background(place(50.0, 100.0))]),
    utility("bg-left", &[Decl::Background(place(0.0, 50.0))]),
    utility("bg-right", &[Decl::Background(place(100.0, 50.0))]),
    utility("bg-top-left", &[Decl::Background(place(0.0, 0.0))]),
    utility("bg-top-right", &[Decl::Background(place(100.0, 0.0))]),
    utility("bg-bottom-left", &[Decl::Background(place(0.0, 100.0))]),
    utility("bg-bottom-right", &[Decl::Background(place(100.0, 100.0))]),
    // The names before Tailwind CSS 4.1.
    utility("bg-left-top", &[Decl::Background(place(0.0, 0.0))]),
    utility("bg-right-top", &[Decl::Background(place(100.0, 0.0))]),
    utility("bg-left-bottom", &[Decl::Background(place(0.0, 100.0))]),
    utility("bg-right-bottom", &[Decl::Background(place(100.0, 100.0))]),
    utility("list-none", &[Decl::ListStyleType(ListStyleType::None)]),
    utility(
        "list-disc",
        &[Decl::ListStyleType(ListStyleType::Symbol(Symbol::Disc))],
    ),
    utility(
        "list-decimal",
        &[Decl::ListStyleType(ListStyleType::Numbers(
            Numbering::Decimal,
        ))],
    ),
    utility(
        "list-inside",
        &[Decl::ListStylePosition(ListStylePosition::Inside)],
    ),
    utility(
        "list-outside",
        &[Decl::ListStylePosition(ListStylePosition::Outside)],
    ),
    utility("visible", &[Decl::Visible(true)]),
    utility("invisible", &[Decl::Visible(false)]),
    utility("overflow-visible", &[Decl::Overflow(Overflow::Visible)]),
    utility("overflow-hidden", &[Decl::Overflow(Overflow::Hidden)]),
    utility("overflow-clip", &[Decl::Overflow(Overflow::Clip)]),
    utility("border-solid", &[Decl::BorderStyle(BorderStyle::Solid)]),
    utility("border-dashed", &[Decl::BorderStyle(BorderStyle::Dashed)]),
    utility("border-dotted", &[Decl::BorderStyle(BorderStyle::Dotted)]),
    utility("border-double", &[Decl::BorderStyle(BorderStyle::Double)]),
    utility("border-hidden", &[Decl::BorderStyle(BorderStyle::Hidden)]),
    utility("border-none", &[Decl::BorderStyle(BorderStyle::None)]),
    utility("border-collapse", &[Decl::BorderCollapse(true)]),
    utility("border-separate", &[Decl::BorderCollapse(false)]),
    utility(
        "space-x-reverse",
        &[Decl::Between(BetweenDecl::SpaceReverse(Axis::X))],
    ),
    utility(
        "space-y-reverse",
        &[Decl::Between(BetweenDecl::SpaceReverse(Axis::Y))],
    ),
    utility(
        "divide-x-reverse",
        &[Decl::Between(BetweenDecl::DivideReverse(Axis::X))],
    ),
    utility(
        "divide-y-reverse",
        &[Decl::Between(BetweenDecl::DivideReverse(Axis::Y))],
    ),
    utility(
        "divide-solid",
        &[Decl::Between(BetweenDecl::DivideStyle(BorderStyle::Solid))],
    ),
    utility(
        "divide-dashed",
        &[Decl::Between(BetweenDecl::DivideStyle(BorderStyle::Dashed))],
    ),
    utility(
        "divide-dotted",
        &[Decl::Between(BetweenDecl::DivideStyle(BorderStyle::Dotted))],
    ),
    utility(
        "divide-double",
        &[Decl::Between(BetweenDecl::DivideStyle(BorderStyle::Double))],
    ),
    utility(
        "divide-none",
        &[Decl::Between(BetweenDecl::DivideStyle(BorderStyle::None))],
    ),
    utility("outline-solid", &[Decl::OutlineStyle(BorderStyle::Solid)]),
    utility("outline-dashed", &[Decl::OutlineStyle(BorderStyle::Dashed)]),
    utility("outline-dotted", &[Decl::OutlineStyle(BorderStyle::Dotted)]),
    utility("outline-double", &[Decl::OutlineStyle(BorderStyle::Double)]),
    utility("outline-none", &[Decl::OutlineStyle(BorderStyle::None)]),
    // Tailwind keeps this one visible in forced colors, which paper has not.
    utility("outline-hidden", &[Decl::OutlineStyle(BorderStyle::None)]),
    utility(
        "break-before-auto",
        &[Decl::BreakBefore(BreakBetween::Auto)],
    ),
    utility(
        "break-before-avoid",
        &[Decl::BreakBefore(BreakBetween::Avoid)],
    ),
    utility("break-before-all", &[Decl::BreakBefore(BreakBetween::All)]),
    utility(
        "break-before-avoid-page",
        &[Decl::BreakBefore(BreakBetween::AvoidPage)],
    ),
    utility(
        "break-before-page",
        &[Decl::BreakBefore(BreakBetween::Page)],
    ),
    utility(
        "break-before-left",
        &[Decl::BreakBefore(BreakBetween::Left)],
    ),
    utility(
        "break-before-right",
        &[Decl::BreakBefore(BreakBetween::Right)],
    ),
    utility(
        "break-before-column",
        &[Decl::BreakBefore(BreakBetween::Column)],
    ),
    utility("break-after-auto", &[Decl::BreakAfter(BreakBetween::Auto)]),
    utility(
        "break-after-avoid",
        &[Decl::BreakAfter(BreakBetween::Avoid)],
    ),
    utility("break-after-all", &[Decl::BreakAfter(BreakBetween::All)]),
    utility(
        "break-after-avoid-page",
        &[Decl::BreakAfter(BreakBetween::AvoidPage)],
    ),
    utility("break-after-page", &[Decl::BreakAfter(BreakBetween::Page)]),
    utility("break-after-left", &[Decl::BreakAfter(BreakBetween::Left)]),
    utility(
        "break-after-right",
        &[Decl::BreakAfter(BreakBetween::Right)],
    ),
    utility(
        "break-after-column",
        &[Decl::BreakAfter(BreakBetween::Column)],
    ),
    utility("break-inside-auto", &[Decl::BreakInside(BreakInside::Auto)]),
    utility(
        "break-inside-avoid",
        &[Decl::BreakInside(BreakInside::Avoid)],
    ),
    utility(
        "break-inside-avoid-page",
        &[Decl::BreakInside(BreakInside::AvoidPage)],
    ),
    utility(
        "break-inside-avoid-column",
        &[Decl::BreakInside(BreakInside::AvoidColumn)],
    ),
    // Images: `object-fit` and the `object-position` keywords.
    utility("object-contain", &[Decl::ObjectFit(ObjectFit::Contain)]),
    utility("object-cover", &[Decl::ObjectFit(ObjectFit::Cover)]),
    utility("object-fill", &[Decl::ObjectFit(ObjectFit::Fill)]),
    utility("object-none", &[Decl::ObjectFit(ObjectFit::None)]),
    utility(
        "object-scale-down",
        &[Decl::ObjectFit(ObjectFit::ScaleDown)],
    ),
    utility(
        "object-center",
        &[Decl::ObjectPosition(ObjectPosition { x: 0.5, y: 0.5 })],
    ),
    utility(
        "object-top",
        &[Decl::ObjectPosition(ObjectPosition { x: 0.5, y: 0.0 })],
    ),
    utility(
        "object-bottom",
        &[Decl::ObjectPosition(ObjectPosition { x: 0.5, y: 1.0 })],
    ),
    utility(
        "object-left",
        &[Decl::ObjectPosition(ObjectPosition { x: 0.0, y: 0.5 })],
    ),
    utility(
        "object-right",
        &[Decl::ObjectPosition(ObjectPosition { x: 1.0, y: 0.5 })],
    ),
    utility(
        "object-top-left",
        &[Decl::ObjectPosition(ObjectPosition { x: 0.0, y: 0.0 })],
    ),
    utility(
        "object-top-right",
        &[Decl::ObjectPosition(ObjectPosition { x: 1.0, y: 0.0 })],
    ),
    utility(
        "object-bottom-left",
        &[Decl::ObjectPosition(ObjectPosition { x: 0.0, y: 1.0 })],
    ),
    utility(
        "object-bottom-right",
        &[Decl::ObjectPosition(ObjectPosition { x: 1.0, y: 1.0 })],
    ),
    // Shadows.
    utility(
        "shadow-initial",
        &[Decl::Shadow(ShadowDecl::ShadowColor(
            ShadowSide::Outer,
            None,
        ))],
    ),
    utility(
        "inset-shadow-initial",
        &[Decl::Shadow(ShadowDecl::ShadowColor(
            ShadowSide::Inset,
            None,
        ))],
    ),
    utility("ring-inset", &[Decl::Shadow(ShadowDecl::RingInset)]),
    // Transforms.
    utility("rotate-none", &[Decl::Transform(TransformDecl::RotateNone)]),
    utility("scale-none", &[Decl::Transform(TransformDecl::ScaleNone)]),
    utility(
        "translate-none",
        &[Decl::Transform(TransformDecl::TranslateNone)],
    ),
    utility(
        "transform-none",
        &[Decl::Transform(TransformDecl::SkewNone)],
    ),
    // These only turned transforms on in Tailwind CSS v3 or tune browsers.
    utility("transform", &[]),
    utility("transform-cpu", &[]),
    utility("transform-gpu", &[]),
    utility("origin-center", &[Decl::Transform(origin(50.0, 50.0))]),
    utility("origin-top", &[Decl::Transform(origin(50.0, 0.0))]),
    utility("origin-top-right", &[Decl::Transform(origin(100.0, 0.0))]),
    utility("origin-right", &[Decl::Transform(origin(100.0, 50.0))]),
    utility(
        "origin-bottom-right",
        &[Decl::Transform(origin(100.0, 100.0))],
    ),
    utility("origin-bottom", &[Decl::Transform(origin(50.0, 100.0))]),
    utility("origin-bottom-left", &[Decl::Transform(origin(0.0, 100.0))]),
    utility("origin-left", &[Decl::Transform(origin(0.0, 50.0))]),
    utility("origin-top-left", &[Decl::Transform(origin(0.0, 0.0))]),
    // Tables: where a cell's content sits in its row.
    utility(
        "align-baseline",
        &[Decl::VerticalAlign(VerticalAlign::Baseline)],
    ),
    utility("align-top", &[Decl::VerticalAlign(VerticalAlign::Top)]),
    utility(
        "align-middle",
        &[Decl::VerticalAlign(VerticalAlign::Middle)],
    ),
    utility(
        "align-bottom",
        &[Decl::VerticalAlign(VerticalAlign::Bottom)],
    ),
    utility(
        "align-text-top",
        &[Decl::VerticalAlign(VerticalAlign::TextTop)],
    ),
    utility(
        "align-text-bottom",
        &[Decl::VerticalAlign(VerticalAlign::TextBottom)],
    ),
    utility("align-sub", &[Decl::VerticalAlign(VerticalAlign::Sub)]),
    utility("align-super", &[Decl::VerticalAlign(VerticalAlign::Super)]),
    // RentnerPDF print utilities (registered in tailwind.css for IntelliSense).
    utility("keep-with-next", &[Decl::BreakAfter(BreakBetween::Avoid)]),
    utility("repeat-header", &[Decl::RepeatHeader(true)]),
];
