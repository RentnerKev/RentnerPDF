//! Utilities without a value, such as `flex` and `italic`.

use crate::ir::{OverflowWrap, WordBreak};
use crate::style::between::BetweenDecl;
use crate::style::decl::{
    Align, AspectRatio, BorderStyle, BreakBetween, BreakInside, Decl, Display, Distribute,
    FlexDirection, FlexWrap, FontStyle, GridLine, Hyphens, NumericVariant, ObjectFit,
    ObjectPosition, Overflow, Position, Size, TextAlign, TextDecorationLine, TextOverflow,
    TextTransform, TextWrapStyle, VerticalAlign,
};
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
    utility("items-start", &[Decl::AlignItems(Align::Start)]),
    utility("items-end", &[Decl::AlignItems(Align::End)]),
    utility("items-center", &[Decl::AlignItems(Align::Center)]),
    utility("items-baseline", &[Decl::AlignItems(Align::Baseline)]),
    utility("items-stretch", &[Decl::AlignItems(Align::Stretch)]),
    utility("self-auto", &[Decl::AlignSelf(Align::Auto)]),
    utility("self-start", &[Decl::AlignSelf(Align::Start)]),
    utility("self-end", &[Decl::AlignSelf(Align::End)]),
    utility("self-center", &[Decl::AlignSelf(Align::Center)]),
    utility("self-baseline", &[Decl::AlignSelf(Align::Baseline)]),
    utility("self-stretch", &[Decl::AlignSelf(Align::Stretch)]),
    utility(
        "justify-normal",
        &[Decl::JustifyContent(Distribute::Normal)],
    ),
    utility("justify-start", &[Decl::JustifyContent(Distribute::Start)]),
    utility("justify-end", &[Decl::JustifyContent(Distribute::End)]),
    utility(
        "justify-center",
        &[Decl::JustifyContent(Distribute::Center)],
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
    utility("content-start", &[Decl::AlignContent(Distribute::Start)]),
    utility("content-end", &[Decl::AlignContent(Distribute::End)]),
    utility("content-center", &[Decl::AlignContent(Distribute::Center)]),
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
        &[Decl::TextDecorationLine(TextDecorationLine::Underline)],
    ),
    utility(
        "overline",
        &[Decl::TextDecorationLine(TextDecorationLine::Overline)],
    ),
    utility(
        "line-through",
        &[Decl::TextDecorationLine(TextDecorationLine::LineThrough)],
    ),
    utility(
        "no-underline",
        &[Decl::TextDecorationLine(TextDecorationLine::None)],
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
    utility("overflow-visible", &[Decl::Overflow(Overflow::Visible)]),
    utility("overflow-hidden", &[Decl::Overflow(Overflow::Hidden)]),
    utility("overflow-clip", &[Decl::Overflow(Overflow::Clip)]),
    utility("border-solid", &[Decl::BorderStyle(BorderStyle::Solid)]),
    utility("border-dashed", &[Decl::BorderStyle(BorderStyle::Dashed)]),
    utility("border-dotted", &[Decl::BorderStyle(BorderStyle::Dotted)]),
    utility("border-double", &[Decl::BorderStyle(BorderStyle::Double)]),
    utility("border-hidden", &[Decl::BorderStyle(BorderStyle::Hidden)]),
    utility("border-none", &[Decl::BorderStyle(BorderStyle::None)]),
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
