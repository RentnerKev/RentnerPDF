//! The shadows of a box, as Tailwind builds its `box-shadow` from `shadow-*`,
//! `inset-shadow-*`, `ring-*`, `inset-ring-*` and `ring-offset-*`.

mod parse;

use std::sync::Arc;

use super::color::{Color, Rgba};
use super::units::Length;

pub(crate) use parse::parse_shadows;

/// The shadows of one value such as `shadow-[0_1px_red,0_2px_blue]`.
pub(crate) const MAX_SHADOWS: usize = 16;
/// Longer lengths in points reach past every page.
const MAX_LENGTH: f32 = 14_400.0;
/// `--tw-ring-offset-color` before a utility sets it.
const RING_OFFSET_COLOR: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);

/// Whether a utility sets the shadows around a box or those inside of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShadowSide {
    Outer,
    Inset,
}

/// One shadow of a value; its lengths have no percentages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SpecifiedShadow {
    pub(crate) inset: bool,
    pub(crate) offset: [Length; 2],
    pub(crate) blur: Length,
    pub(crate) spread: Length,
    pub(crate) color: Color,
}

/// The shadows of one utility, the topmost first.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ShadowList {
    pub(crate) shadows: Box<[SpecifiedShadow]>,
    /// The opacity modifier. It replaces the opacity of the shadows' own
    /// colors and applies to the color of another utility.
    pub(crate) opacity: Option<f32>,
}

/// The width of a ring and the theme's color for rings without one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ring {
    pub(crate) width: Length,
    pub(crate) color: Color,
}

/// What one shadow utility sets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ShadowDecl {
    Shadows(ShadowSide, Arc<ShadowList>),
    /// `None` goes back to the shadows' own colors.
    ShadowColor(ShadowSide, Option<Color>),
    Ring(ShadowSide, Ring),
    RingColor(ShadowSide, Color),
    /// Rings and their offsets are drawn inside of the box.
    RingInset,
    RingOffset(Length),
    RingOffsetColor(Color),
}

/// What the utilities of one side set.
#[derive(Debug, Clone, PartialEq, Default)]
struct SideStyle {
    list: Option<Arc<ShadowList>>,
    color: Option<Color>,
    ring: Option<Ring>,
    ring_color: Option<Color>,
}

/// The specified shadows of one node.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ShadowStyle {
    outer: SideStyle,
    inset: SideStyle,
    is_ring_inset: bool,
    ring_offset: Option<Length>,
    ring_offset_color: Option<Color>,
}

/// A visible shadow with lengths in points and an sRGB color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxShadow {
    pub(crate) inset: bool,
    pub(crate) offset: [f32; 2],
    pub(crate) blur: f32,
    pub(crate) spread: f32,
    pub(crate) color: Rgba,
}

impl SideStyle {
    /// The shadows of the utilities, the topmost first.
    fn shadows(&self) -> impl DoubleEndedIterator<Item = SpecifiedShadow> {
        let list = self.list.as_deref();
        let opacity = list.and_then(|list| list.opacity);
        list.map_or(&[][..], |list| &list.shadows)
            .iter()
            .map(move |shadow| SpecifiedShadow {
                color: match self.color {
                    Some(color) => color.with_alpha_factor(opacity.unwrap_or(1.0)),
                    None => shadow.color,
                },
                ..*shadow
            })
    }

    fn is_set(&self) -> bool {
        self.list.is_some() || self.ring.is_some()
    }
}

impl ShadowStyle {
    fn side_mut(&mut self, side: ShadowSide) -> &mut SideStyle {
        match side {
            ShadowSide::Outer => &mut self.outer,
            ShadowSide::Inset => &mut self.inset,
        }
    }

    pub(super) fn apply(&mut self, decl: &ShadowDecl) {
        match decl {
            ShadowDecl::Shadows(side, list) => self.side_mut(*side).list = Some(Arc::clone(list)),
            ShadowDecl::ShadowColor(side, color) => self.side_mut(*side).color = *color,
            ShadowDecl::Ring(side, ring) => self.side_mut(*side).ring = Some(*ring),
            ShadowDecl::RingColor(side, color) => self.side_mut(*side).ring_color = Some(*color),
            ShadowDecl::RingInset => self.is_ring_inset = true,
            ShadowDecl::RingOffset(width) => self.ring_offset = Some(*width),
            ShadowDecl::RingOffsetColor(color) => self.ring_offset_color = Some(*color),
        }
    }

    /// The visible shadows in the order in which they are painted. `current`
    /// is the element's text color and `font_size` its font size in points.
    pub(crate) fn resolve(&self, current: Rgba, font_size: f32) -> Vec<BoxShadow> {
        let Self { outer, inset, .. } = self;
        let ring = |ring: Ring, color: Option<Color>, inset, extra| SpecifiedShadow {
            inset,
            offset: [Length::ZERO; 2],
            blur: Length::ZERO,
            spread: ring.width + extra,
            color: color.unwrap_or(ring.color),
        };
        let offset = self.ring_offset.unwrap_or(Length::ZERO);
        let outer_ring = outer
            .ring
            .map(|width| ring(width, outer.ring_color, self.is_ring_inset, offset));
        // Like Tailwind's variables, an offset alone sets no shadow.
        let ring_offset = self
            .ring_offset
            .filter(|_| outer.is_set() || inset.is_set())
            .map(|width| {
                let color = Color::Rgba(RING_OFFSET_COLOR);
                let line = Ring { width, color };
                let color = self.ring_offset_color;
                ring(line, color, self.is_ring_inset, Length::ZERO)
            });
        let inset_ring = inset
            .ring
            .map(|width| ring(width, inset.ring_color, true, Length::ZERO));
        // `box-shadow` starts with the topmost one: the inset shadows, the
        // inset ring, the ring's offset, the ring, then the outer shadows.
        outer
            .shadows()
            .rev()
            .chain(outer_ring)
            .chain(ring_offset)
            .chain(inset_ring)
            .chain(inset.shadows().rev())
            .map(|shadow| shadow.resolve(current, font_size))
            .filter(BoxShadow::is_visible)
            .collect()
    }
}

impl SpecifiedShadow {
    fn resolve(self, current: Rgba, font_size: f32) -> BoxShadow {
        let points = |length: Length| {
            length
                .resolve(0.0, font_size)
                .clamp(-MAX_LENGTH, MAX_LENGTH)
        };
        BoxShadow {
            inset: self.inset,
            offset: self.offset.map(points),
            blur: points(self.blur).max(0.0),
            spread: points(self.spread),
            color: self.color.resolve(current),
        }
    }
}

impl BoxShadow {
    /// Whether any of it can be seen: a sharp shadow must reach past the
    /// edge of the box.
    fn is_visible(&self) -> bool {
        self.color.a > 0.0 && (self.blur > 0.0 || self.spread > 0.0 || self.offset != [0.0; 2])
    }
}
