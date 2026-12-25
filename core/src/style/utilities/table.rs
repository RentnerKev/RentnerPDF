//! The utility tables. The support matrix is generated from these arrays.

use crate::ir::{OverflowWrap, WordBreak};
use crate::style::decl::{
    Align, AspectRatio, BorderStyle, BreakBetween, BreakInside, Corner, Decl, Display, Distribute,
    FlexDirection, FlexWrap, FontStyle, GridLine, Hyphens, NumericVariant, ObjectFit,
    ObjectPosition, Overflow, Position, Side, Size, TextAlign, TextDecorationLine, TextOverflow,
    TextTransform, TextWrapStyle, VerticalAlign,
};
use crate::style::gradient::{GradientFunction, GradientStop};
use crate::text::{TextWrapMode, WhiteSpaceCollapse};

/// How a functional utility turns its value into declarations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Emit {
    Padding(&'static [Side]),
    Margin(&'static [Side]),
    Inset(&'static [Side]),
    Gap,
    GapX,
    GapY,
    Width,
    Height,
    Size,
    MinWidth,
    MinHeight,
    MaxWidth,
    MaxHeight,
    Aspect,
    Basis,
    Background,
    /// `bg-linear-*`, `bg-radial-*` and `bg-conic-*`.
    Gradient(GradientFunction),
    /// `bg-gradient-to-*`, the name of `bg-linear-to-*` in Tailwind CSS v3.
    GradientAlias,
    /// Color or position of a gradient stop.
    GradientStop(GradientStop),
    /// Font size (+ paired line height) or text color.
    Text,
    /// Border width or color.
    Border(&'static [Side]),
    /// Outline width or color.
    Outline,
    OutlineOffset,
    DecorationColor,
    /// Font weight or family.
    Font,
    /// `font-stretch` keyword or percentage.
    FontStretch,
    Leading,
    Tracking,
    Indent,
    Rounded(&'static [Corner]),
    GridCols,
    GridRows,
    ColSpan,
    ColStart,
    ColEnd,
    RowSpan,
    RowStart,
    RowEnd,
    Flex,
    Grow,
    Shrink,
    Order,
    Opacity,
    Widows,
    Orphans,
    LineClamp,
}

/// A functional utility root, for example `p` in `p-4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Functional {
    pub(crate) root: &'static str,
    pub(crate) emit: Emit,
    /// Accepts a leading `-` (`-mt-2`).
    pub(crate) negative: bool,
}

const fn functional(root: &'static str, emit: Emit) -> Functional {
    Functional {
        root,
        emit,
        negative: false,
    }
}

const fn signed(root: &'static str, emit: Emit) -> Functional {
    Functional {
        root,
        emit,
        negative: true,
    }
}

const TOP: &[Side] = &[Side::Top];
const RIGHT: &[Side] = &[Side::Right];
const BOTTOM: &[Side] = &[Side::Bottom];
const LEFT: &[Side] = &[Side::Left];
const START: &[Side] = &[Side::InlineStart];
const END: &[Side] = &[Side::InlineEnd];

pub(crate) const FUNCTIONAL: &[Functional] = &[
    functional("p", Emit::Padding(Side::ALL)),
    functional("px", Emit::Padding(Side::X)),
    functional("py", Emit::Padding(Side::Y)),
    functional("pt", Emit::Padding(TOP)),
    functional("pr", Emit::Padding(RIGHT)),
    functional("pb", Emit::Padding(BOTTOM)),
    functional("pl", Emit::Padding(LEFT)),
    functional("ps", Emit::Padding(START)),
    functional("pe", Emit::Padding(END)),
    // Tailwind 4.3 block-axis logical utilities; RentnerPDF lays out in
    // horizontal-tb writing mode, so block-start is top.
    functional("pbs", Emit::Padding(TOP)),
    functional("pbe", Emit::Padding(BOTTOM)),
    signed("m", Emit::Margin(Side::ALL)),
    signed("mx", Emit::Margin(Side::X)),
    signed("my", Emit::Margin(Side::Y)),
    signed("mt", Emit::Margin(TOP)),
    signed("mr", Emit::Margin(RIGHT)),
    signed("mb", Emit::Margin(BOTTOM)),
    signed("ml", Emit::Margin(LEFT)),
    signed("ms", Emit::Margin(START)),
    signed("me", Emit::Margin(END)),
    signed("mbs", Emit::Margin(TOP)),
    signed("mbe", Emit::Margin(BOTTOM)),
    signed("inset", Emit::Inset(Side::ALL)),
    signed("inset-x", Emit::Inset(Side::X)),
    signed("inset-y", Emit::Inset(Side::Y)),
    signed("top", Emit::Inset(TOP)),
    signed("right", Emit::Inset(RIGHT)),
    signed("bottom", Emit::Inset(BOTTOM)),
    signed("left", Emit::Inset(LEFT)),
    signed("start", Emit::Inset(START)),
    signed("end", Emit::Inset(END)),
    signed("inset-s", Emit::Inset(START)),
    signed("inset-e", Emit::Inset(END)),
    signed("inset-bs", Emit::Inset(TOP)),
    signed("inset-be", Emit::Inset(BOTTOM)),
    functional("gap", Emit::Gap),
    functional("gap-x", Emit::GapX),
    functional("gap-y", Emit::GapY),
    functional("w", Emit::Width),
    functional("h", Emit::Height),
    functional("size", Emit::Size),
    functional("min-w", Emit::MinWidth),
    functional("min-h", Emit::MinHeight),
    functional("max-w", Emit::MaxWidth),
    functional("max-h", Emit::MaxHeight),
    functional("inline", Emit::Width),
    functional("block", Emit::Height),
    functional("min-inline", Emit::MinWidth),
    functional("min-block", Emit::MinHeight),
    functional("max-inline", Emit::MaxWidth),
    functional("max-block", Emit::MaxHeight),
    functional("aspect", Emit::Aspect),
    functional("basis", Emit::Basis),
    functional("bg", Emit::Background),
    signed("bg-linear", Emit::Gradient(GradientFunction::Linear)),
    signed("bg-conic", Emit::Gradient(GradientFunction::Conic)),
    functional("bg-radial", Emit::Gradient(GradientFunction::Radial)),
    functional("bg-gradient", Emit::GradientAlias),
    functional("from", Emit::GradientStop(GradientStop::From)),
    functional("via", Emit::GradientStop(GradientStop::Via)),
    functional("to", Emit::GradientStop(GradientStop::To)),
    functional("text", Emit::Text),
    functional("border", Emit::Border(Side::ALL)),
    functional("border-x", Emit::Border(Side::X)),
    functional("border-y", Emit::Border(Side::Y)),
    functional("border-t", Emit::Border(TOP)),
    functional("border-r", Emit::Border(RIGHT)),
    functional("border-b", Emit::Border(BOTTOM)),
    functional("border-l", Emit::Border(LEFT)),
    functional("border-s", Emit::Border(START)),
    functional("border-e", Emit::Border(END)),
    functional("border-bs", Emit::Border(TOP)),
    functional("border-be", Emit::Border(BOTTOM)),
    functional("outline", Emit::Outline),
    signed("outline-offset", Emit::OutlineOffset),
    functional("decoration", Emit::DecorationColor),
    functional("font", Emit::Font),
    functional("font-stretch", Emit::FontStretch),
    functional("leading", Emit::Leading),
    signed("tracking", Emit::Tracking),
    signed("indent", Emit::Indent),
    functional("rounded", Emit::Rounded(Corner::ALL)),
    functional(
        "rounded-t",
        Emit::Rounded(&[Corner::TopLeft, Corner::TopRight]),
    ),
    functional(
        "rounded-r",
        Emit::Rounded(&[Corner::TopRight, Corner::BottomRight]),
    ),
    functional(
        "rounded-b",
        Emit::Rounded(&[Corner::BottomRight, Corner::BottomLeft]),
    ),
    functional(
        "rounded-l",
        Emit::Rounded(&[Corner::TopLeft, Corner::BottomLeft]),
    ),
    functional(
        "rounded-s",
        Emit::Rounded(&[Corner::StartStart, Corner::EndStart]),
    ),
    functional(
        "rounded-e",
        Emit::Rounded(&[Corner::StartEnd, Corner::EndEnd]),
    ),
    functional("rounded-tl", Emit::Rounded(&[Corner::TopLeft])),
    functional("rounded-tr", Emit::Rounded(&[Corner::TopRight])),
    functional("rounded-br", Emit::Rounded(&[Corner::BottomRight])),
    functional("rounded-bl", Emit::Rounded(&[Corner::BottomLeft])),
    functional("rounded-ss", Emit::Rounded(&[Corner::StartStart])),
    functional("rounded-se", Emit::Rounded(&[Corner::StartEnd])),
    functional("rounded-es", Emit::Rounded(&[Corner::EndStart])),
    functional("rounded-ee", Emit::Rounded(&[Corner::EndEnd])),
    functional("grid-cols", Emit::GridCols),
    functional("grid-rows", Emit::GridRows),
    functional("col-span", Emit::ColSpan),
    signed("col-start", Emit::ColStart),
    signed("col-end", Emit::ColEnd),
    functional("row-span", Emit::RowSpan),
    signed("row-start", Emit::RowStart),
    signed("row-end", Emit::RowEnd),
    functional("flex", Emit::Flex),
    functional("grow", Emit::Grow),
    functional("shrink", Emit::Shrink),
    signed("order", Emit::Order),
    functional("opacity", Emit::Opacity),
    functional("widows", Emit::Widows),
    functional("orphans", Emit::Orphans),
    functional("line-clamp", Emit::LineClamp),
];

/// A utility without a value.
pub(crate) struct Static {
    pub(crate) name: &'static str,
    pub(crate) decls: &'static [Decl],
}

const fn utility(name: &'static str, decls: &'static [Decl]) -> Static {
    Static { name, decls }
}

const AUTO: Size = Size::Auto;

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

/// Real Tailwind utilities without a PDF implementation, by prefix.
pub(crate) struct Unsupported {
    pub(crate) prefix: &'static str,
    /// `true` when the utility has no meaning on paper at all.
    pub(crate) no_effect: bool,
    pub(crate) advice: &'static str,
}

const fn unsupported(prefix: &'static str, advice: &'static str) -> Unsupported {
    Unsupported {
        prefix,
        no_effect: false,
        advice,
    }
}

const fn no_effect(prefix: &'static str) -> Unsupported {
    Unsupported {
        prefix,
        no_effect: true,
        advice: "has no effect on paper",
    }
}

pub(crate) const UNSUPPORTED: &[Unsupported] = &[
    unsupported("space-x-", "use gap-x-* on a flex or grid container"),
    unsupported("space-y-", "use gap-y-* on a flex or grid container"),
    unsupported("divide-", "use border-* on the children"),
    unsupported("shadow", "shadows are not supported yet; use border-*"),
    unsupported(
        "inset-shadow",
        "shadows are not supported yet; use border-*",
    ),
    unsupported("text-shadow", "text shadows are not supported"),
    unsupported("drop-shadow", "filters are not supported"),
    unsupported("ring", "use border-* (rings are box shadows)"),
    unsupported("inset-ring", "use border-* (rings are box shadows)"),
    unsupported("blur", "filters are not supported"),
    unsupported("backdrop-", "filters are not supported"),
    unsupported("rotate-", "transforms are not supported yet"),
    unsupported("scale-", "transforms are not supported yet"),
    unsupported(
        "translate-",
        "transforms are not supported yet; use relative + top/left",
    ),
    unsupported("skew-", "transforms are not supported yet"),
    unsupported("transform", "transforms are not supported yet"),
    unsupported(
        "fixed",
        "use the Page header/footer props for content on every page",
    ),
    unsupported("sticky", "use repeat-header on tables"),
    unsupported("float-", "floats are not supported; use flex"),
    unsupported("clear-", "floats are not supported; use flex"),
    unsupported("z-", "stacking order follows document order"),
    unsupported("columns-", "multi-column layout is not supported yet"),
    unsupported(
        "object-",
        "use object-contain, object-cover, object-fill, object-none, object-scale-down or a keyword position such as object-top-left",
    ),
    unsupported(
        "list-",
        "list markers are not drawn; write the marker as a Text with role=\"label\" in a View with role=\"listitem\"",
    ),
    unsupported(
        "align-",
        "use align-top, align-middle, align-bottom or align-baseline",
    ),
    unsupported("table", "use the Table component"),
    unsupported("border-collapse", "use the Table component"),
    unsupported("border-separate", "use the Table component"),
    unsupported("border-spacing", "use the Table component"),
    unsupported("container", "use w-full or explicit print units"),
    unsupported("mix-blend-", "blend modes are not supported"),
    unsupported("bg-blend-", "blend modes are not supported"),
    unsupported("filter", "filters are not supported"),
    unsupported("contents", "display: contents is not supported"),
    unsupported("flow-root", "use block"),
    unsupported("sr-only", "visually hidden text is not supported yet"),
    unsupported("place-", "use items-*, justify-* and content-*"),
    // Safe and last-baseline alignment (Tailwind 4.1+).
    unsupported(
        "items-center-safe",
        "safe alignment is not supported yet; use items-center",
    ),
    unsupported(
        "items-end-safe",
        "safe alignment is not supported yet; use items-end",
    ),
    unsupported("items-baseline-last", "use items-baseline"),
    unsupported(
        "self-center-safe",
        "safe alignment is not supported yet; use self-center",
    ),
    unsupported(
        "self-end-safe",
        "safe alignment is not supported yet; use self-end",
    ),
    unsupported("self-baseline-last", "use self-baseline"),
    unsupported(
        "justify-center-safe",
        "safe alignment is not supported yet; use justify-center",
    ),
    unsupported(
        "justify-end-safe",
        "safe alignment is not supported yet; use justify-end",
    ),
    unsupported(
        "justify-baseline",
        "baseline distribution is not supported; use justify-start",
    ),
    unsupported(
        "content-center-safe",
        "safe alignment is not supported yet; use content-center",
    ),
    unsupported(
        "content-end-safe",
        "safe alignment is not supported yet; use content-end",
    ),
    unsupported(
        "content-baseline",
        "baseline distribution is not supported; use content-start",
    ),
    unsupported(
        "invisible",
        "visibility is not supported yet; use hidden to remove the box",
    ),
    unsupported(
        "collapse",
        "visibility is not supported yet; use hidden to remove the box",
    ),
    unsupported("inline-table", "use the Table component"),
    unsupported("justify-items-", "use items-* on grid children"),
    unsupported("justify-self-", "use self-*"),
    unsupported("mask-", "masks are not supported"),
    unsupported("fill-", "set SVG paint in the SVG markup"),
    unsupported("stroke-", "set SVG paint in the SVG markup"),
    unsupported("perspective", "transforms are not supported yet"),
    unsupported("origin-", "transforms are not supported yet"),
    unsupported("backface-", "transforms are not supported yet"),
    unsupported("zoom-", "zoom is not supported; use print units"),
    unsupported("brightness-", "filters are not supported"),
    unsupported("contrast-", "filters are not supported"),
    unsupported("grayscale", "filters are not supported"),
    unsupported("hue-rotate-", "filters are not supported"),
    unsupported("invert", "filters are not supported"),
    unsupported("saturate-", "filters are not supported"),
    unsupported("sepia", "filters are not supported"),
    unsupported(
        "auto-cols-",
        "implicit grid tracks are not supported yet; use grid-cols-*",
    ),
    unsupported(
        "auto-rows-",
        "implicit grid tracks are not supported yet; use grid-rows-*",
    ),
    unsupported(
        "grid-flow-",
        "grid auto-placement order is not supported yet",
    ),
    unsupported(
        "box-",
        "boxes always use border-box sizing, as with Tailwind's preflight",
    ),
    unsupported("tab-", "tab size is not supported yet"),
    unsupported("caption-", "use the Table component"),
    unsupported("underline-offset-", "underline offset is not supported yet"),
    unsupported(
        "decoration-solid",
        "decoration styles are not supported yet",
    ),
    unsupported(
        "decoration-double",
        "decoration styles are not supported yet",
    ),
    unsupported(
        "decoration-dotted",
        "decoration styles are not supported yet",
    ),
    unsupported(
        "decoration-dashed",
        "decoration styles are not supported yet",
    ),
    unsupported("decoration-wavy", "decoration styles are not supported yet"),
    unsupported(
        "decoration-auto",
        "decoration thickness is not supported yet",
    ),
    unsupported(
        "decoration-from-font",
        "decoration thickness is not supported yet",
    ),
    unsupported("overflow-x-", "per-axis overflow is not supported yet"),
    unsupported("overflow-y-", "per-axis overflow is not supported yet"),
    unsupported("bg-auto", "background images are not supported"),
    unsupported("bg-cover", "background images are not supported"),
    unsupported("bg-contain", "background images are not supported"),
    unsupported("bg-top", "background images are not supported"),
    unsupported("bg-bottom", "background images are not supported"),
    unsupported("bg-left", "background images are not supported"),
    unsupported("bg-right", "background images are not supported"),
    unsupported("bg-center", "background images are not supported"),
    unsupported("bg-repeat", "background images are not supported"),
    unsupported("bg-no-repeat", "background images are not supported"),
    unsupported("bg-clip-", "background clipping is not supported"),
    unsupported("bg-origin-", "background images are not supported"),
    unsupported("bg-fixed", "background images are not supported"),
    unsupported("bg-local", "background images are not supported"),
    unsupported("bg-scroll", "background images are not supported"),
    unsupported("bg-size-", "background images are not supported"),
    unsupported("bg-position-", "background images are not supported"),
    no_effect("overflow-auto"),
    no_effect("overflow-scroll"),
    no_effect("scrollbar-"),
    no_effect("placeholder-"),
    no_effect("contain-"),
    no_effect("content-none"),
    no_effect("@container"),
    no_effect("cursor-"),
    no_effect("select-"),
    no_effect("pointer-events-"),
    no_effect("transition"),
    no_effect("duration-"),
    no_effect("ease-"),
    no_effect("delay-"),
    no_effect("animate-"),
    no_effect("will-change-"),
    no_effect("touch-"),
    no_effect("scroll-"),
    no_effect("snap-"),
    no_effect("overscroll-"),
    no_effect("resize"),
    no_effect("appearance-"),
    no_effect("caret-"),
    no_effect("accent-"),
    no_effect("scheme-"),
    no_effect("field-sizing-"),
    no_effect("antialiased"),
    no_effect("subpixel-antialiased"),
    no_effect("not-sr-only"),
    no_effect("forced-color-adjust-"),
    // Boxes are always visible; stacking contexts matter for blend modes only.
    no_effect("visible"),
    no_effect("isolate"),
    no_effect("isolation-"),
];
