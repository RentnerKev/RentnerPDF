//! What `space-*` and `divide-*` set on the children of a box: margins and
//! borders between them. As in Tailwind CSS, the rules apply to every child
//! but the last, and a class or typed style of the child itself wins.

use super::color::Color;
use super::decl::{BorderStyle, Decl, LengthOrAuto, Side};
use super::transform::Axis;
use super::units::Length;

/// What one `space-*` or `divide-*` utility sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum BetweenDecl {
    Space(Axis, Length),
    SpaceReverse(Axis),
    DivideWidth(Axis, Length),
    DivideReverse(Axis),
    DivideStyle(BorderStyle),
    DivideColor(Color),
}

/// A value and whether an `!important` class sets it. Such a value also
/// beats the child's own classes that are not important.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rule<T> {
    value: T,
    important: bool,
}

/// The lengths between the children along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Lengths {
    length: Option<Rule<Length>>,
    /// Sets the start side of a child instead of its end side. As Tailwind
    /// sorts its rules, `space-x-reverse` applies wherever it stands in the
    /// class list.
    reverse: bool,
    /// The same for an `!important` length, which also decides about the
    /// side unless the class that reverses it is important as well.
    reverse_important: bool,
}

impl Lengths {
    fn reverse(&mut self, important: bool) {
        self.reverse = true;
        self.reverse_important |= important;
    }

    /// The lengths on the start and end side of a child.
    fn sides(self, important: bool) -> Option<[Length; 2]> {
        let rule = self.length.filter(|rule| rule.important == important)?;
        let reverse = if important {
            self.reverse_important
        } else {
            self.reverse
        };
        Some(if reverse {
            [rule.value, Length::ZERO]
        } else {
            [Length::ZERO, rule.value]
        })
    }
}

/// The specified `space-*` and `divide-*` of one node.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct BetweenStyle {
    /// Per axis: x and y.
    space: [Lengths; 2],
    divide: [Lengths; 2],
    divide_style: Option<Rule<BorderStyle>>,
    divide_color: Option<Rule<Color>>,
}

/// The start and end side of a child on each axis.
const SIDES: [[Side; 2]; 2] = [
    [Side::InlineStart, Side::InlineEnd],
    [Side::Top, Side::Bottom],
];

fn on_axis(lengths: &mut [Lengths; 2], axis: Axis) -> &mut Lengths {
    let [x, y] = lengths;
    match axis {
        Axis::X => x,
        Axis::Y => y,
    }
}

impl BetweenStyle {
    pub(super) fn apply(&mut self, decl: BetweenDecl, important: bool) {
        match decl {
            BetweenDecl::Space(axis, value) => {
                on_axis(&mut self.space, axis).length = Some(Rule { value, important });
            }
            BetweenDecl::SpaceReverse(axis) => on_axis(&mut self.space, axis).reverse(important),
            BetweenDecl::DivideWidth(axis, value) => {
                on_axis(&mut self.divide, axis).length = Some(Rule { value, important });
            }
            BetweenDecl::DivideReverse(axis) => on_axis(&mut self.divide, axis).reverse(important),
            BetweenDecl::DivideStyle(value) => {
                self.divide_style = Some(Rule { value, important });
            }
            BetweenDecl::DivideColor(value) => {
                self.divide_color = Some(Rule { value, important });
            }
        }
    }

    /// Whether it sets margins, which rows and cells of tables do not have.
    pub(super) fn has_space(&self) -> bool {
        self.space.iter().any(|lengths| lengths.length.is_some())
    }

    /// The declarations for a child: those of `!important` classes or those
    /// of the others.
    pub(super) fn declarations(&self, important: bool) -> impl Iterator<Item = Decl> {
        let sides = move |lengths: [Lengths; 2]| {
            lengths
                .into_iter()
                .zip(SIDES)
                .filter_map(move |(lengths, sides)| Some((lengths.sides(important)?, sides)))
                .flat_map(|(lengths, sides)| sides.into_iter().zip(lengths))
        };
        let style = self.divide_style.filter(|rule| rule.important == important);
        let color = self.divide_color.filter(|rule| rule.important == important);
        sides(self.space)
            .map(|(side, length)| Decl::Margin(side, LengthOrAuto::Length(length)))
            .chain(sides(self.divide).map(|(side, width)| Decl::BorderWidth(side, width)))
            .chain(style.map(|rule| Decl::BorderStyle(rule.value)))
            .chain(
                color
                    .into_iter()
                    .flat_map(|rule| Side::ALL.iter().map(move |&side| (side, rule.value)))
                    .map(|(side, color)| Decl::BorderColor(side, color)),
            )
    }
}
