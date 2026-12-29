//! The utility tables. The support matrix is generated from these arrays.

mod fixed;
mod unsupported;

use crate::style::decl::{Corner, Side};
use crate::style::gradient::{GradientFunction, GradientStop};
use crate::style::shadow::ShadowSide;
use crate::style::transform::Axis;
pub(crate) use fixed::STATIC;
pub(crate) use unsupported::{UNSUPPORTED, Unsupported};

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
    /// Color or thickness of the lines at a text.
    Decoration,
    UnderlineOffset,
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
    /// The shadows of a box or their color.
    Shadow(ShadowSide),
    /// Ring width or color.
    Ring(ShadowSide),
    /// Width or color of the gap below a ring.
    RingOffset,
    /// Margins between the children.
    Space(Axis),
    /// The width of the lines between the children.
    DivideWidth(Axis),
    DivideColor,
    Rotate,
    Scale(&'static [Axis]),
    Skew(&'static [Axis]),
    Translate(&'static [Axis]),
    TransformOrigin,
    /// Size and position of the image behind a box.
    BackgroundSize,
    BackgroundPosition,
    Widows,
    Orphans,
    LineClamp,
    Columns,
    /// The markers of list items.
    List,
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

const BOTH_AXES: &[Axis] = &[Axis::X, Axis::Y];
const X_AXIS: &[Axis] = &[Axis::X];
const Y_AXIS: &[Axis] = &[Axis::Y];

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
    functional("bg-size", Emit::BackgroundSize),
    functional("bg-position", Emit::BackgroundPosition),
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
    signed("space-x", Emit::Space(Axis::X)),
    signed("space-y", Emit::Space(Axis::Y)),
    functional("divide-x", Emit::DivideWidth(Axis::X)),
    functional("divide-y", Emit::DivideWidth(Axis::Y)),
    functional("divide", Emit::DivideColor),
    functional("outline", Emit::Outline),
    signed("outline-offset", Emit::OutlineOffset),
    functional("decoration", Emit::Decoration),
    signed("underline-offset", Emit::UnderlineOffset),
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
    functional("shadow", Emit::Shadow(ShadowSide::Outer)),
    functional("inset-shadow", Emit::Shadow(ShadowSide::Inset)),
    functional("ring", Emit::Ring(ShadowSide::Outer)),
    functional("inset-ring", Emit::Ring(ShadowSide::Inset)),
    functional("ring-offset", Emit::RingOffset),
    signed("rotate", Emit::Rotate),
    signed("scale", Emit::Scale(BOTH_AXES)),
    signed("scale-x", Emit::Scale(X_AXIS)),
    signed("scale-y", Emit::Scale(Y_AXIS)),
    signed("skew", Emit::Skew(BOTH_AXES)),
    signed("skew-x", Emit::Skew(X_AXIS)),
    signed("skew-y", Emit::Skew(Y_AXIS)),
    signed("translate", Emit::Translate(BOTH_AXES)),
    signed("translate-x", Emit::Translate(X_AXIS)),
    signed("translate-y", Emit::Translate(Y_AXIS)),
    functional("origin", Emit::TransformOrigin),
    functional("widows", Emit::Widows),
    functional("orphans", Emit::Orphans),
    functional("line-clamp", Emit::LineClamp),
    functional("columns", Emit::Columns),
    functional("list", Emit::List),
];
