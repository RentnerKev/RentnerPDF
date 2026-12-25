//! Gradients behind a box: what `bg-linear-*`, `bg-radial-*`, `bg-conic-*`,
//! `from-*`, `via-*` and `to-*` set, and the resolved gradient that layout
//! places into a box.

mod parse;

use std::sync::Arc;

use super::color::{Color, Interpolation, MixColor, Ramp, Rgba, ramp, wide_oklab};
use super::units::Length;
use parse::is_legacy_color;

pub(crate) use parse::{
    GradientError, parse_gradient, parse_interpolation, parse_named_interpolation,
};

/// The stops of an arbitrary value such as `bg-linear-[90deg,red,blue]`.
pub(crate) const MAX_GRADIENT_STOPS: usize = 48;
/// The largest number of straight color ramps a gradient is drawn with,
/// which bounds its size in the PDF.
const MAX_RAMPS: usize = 90;
/// The allowed error of a color channel between two stops.
const COLOR_TOLERANCE: f32 = 1.0 / 255.0;

/// The geometry of a gradient; lengths are relative to its box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum GradientShape {
    Linear(LinearDirection),
    Radial {
        size: RadialSize,
        center: [Length; 2],
    },
    Conic {
        /// Degrees clockwise from the top.
        from: f32,
        center: [Length; 2],
    },
}

/// Where a linear gradient points to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LinearDirection {
    /// Degrees clockwise from the top.
    Angle(f32),
    /// A side or a corner: -1 is left or top, 1 is right or bottom.
    Towards { x: i8, y: i8 },
}

/// The ending shape of a radial gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RadialSize {
    Extent { circle: bool, extent: RadialExtent },
    Circle(Length),
    Ellipse([Length; 2]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RadialExtent {
    ClosestSide,
    FarthestSide,
    ClosestCorner,
    FarthestCorner,
}

/// The CSS function whose gradient a utility sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GradientFunction {
    Linear,
    Radial,
    Conic,
}

/// A stop color as written. CSS mixes colors in sRGB when all of them use
/// the syntax from before CSS Color 4 and the gradient names no color space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StopColor {
    pub(crate) color: Color,
    pub(crate) is_legacy: bool,
    /// See [`MixColor::wide`].
    pub(crate) wide: Option<[f64; 3]>,
}

impl StopColor {
    /// The stop color `color` that is written as `text`.
    pub(crate) fn new(color: Color, text: &str) -> Self {
        Self {
            color,
            is_legacy: is_legacy_color(text),
            wide: wide_oklab(text),
        }
    }
}

/// A stop of an arbitrary gradient value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SpecifiedStop {
    pub(crate) color: StopColor,
    /// Percentages of the gradient line; angles of conic gradients become
    /// percentages of the circle.
    pub(crate) position: Option<Length>,
}

/// The value of a `bg-linear-*`, `bg-radial-*` or `bg-conic-*` utility. The
/// stops of `from-*`, `via-*` and `to-*` follow its own ones.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GradientImage {
    pub(crate) shape: GradientShape,
    /// `None` without `in <space>`.
    pub(crate) interpolation: Option<Interpolation>,
    pub(crate) stops: Box<[SpecifiedStop]>,
}

/// Which of Tailwind's three stops a utility sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GradientStop {
    From,
    Via,
    To,
}

/// One of Tailwind's stops; both parts are set by utilities of their own.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct StopStyle {
    pub(crate) color: Option<StopColor>,
    pub(crate) position: Option<Length>,
}

/// The gradient properties of a computed style.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct GradientStyle {
    pub(crate) image: Option<Arc<GradientImage>>,
    pub(crate) from: StopStyle,
    pub(crate) via: StopStyle,
    pub(crate) to: StopStyle,
}

/// A gradient with sRGB colors, ready to be placed into boxes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Gradient {
    pub(crate) shape: GradientShape,
    /// Two or more stop positions; `None` lies between its neighbors.
    pub(crate) positions: Box<[Option<Length>]>,
    /// The colors from each stop to the next one.
    pub(crate) ramps: Box<[Ramp]>,
}

impl GradientStyle {
    pub(crate) fn stop_mut(&mut self, stop: GradientStop) -> &mut StopStyle {
        match stop {
            GradientStop::From => &mut self.from,
            GradientStop::Via => &mut self.via,
            GradientStop::To => &mut self.to,
        }
    }

    /// The stops of `from-*`, `via-*` and `to-*`. As in Tailwind, a missing
    /// end is transparent and positions alone set no stops.
    fn utility_stops(&self) -> Vec<SpecifiedStop> {
        let stops = [&self.from, &self.via, &self.to];
        if stops.iter().all(|stop| stop.color.is_none()) {
            return Vec::new();
        }
        let transparent = StopColor {
            color: Color::Rgba(Rgba::TRANSPARENT),
            is_legacy: true,
            wide: None,
        };
        stops
            .into_iter()
            .zip([0.0, 50.0, 100.0])
            .enumerate()
            .filter(|(index, (stop, _))| *index != 1 || stop.color.is_some())
            .map(|(_, (stop, position))| SpecifiedStop {
                color: stop.color.unwrap_or(transparent),
                position: Some(stop.position.unwrap_or(Length::percent(position))),
            })
            .collect()
    }

    /// The gradient to draw, if there is a visible one. `current` is the
    /// element's text color and `font_size` its font size in points.
    pub(crate) fn resolve(&self, current: Rgba, font_size: f32) -> Option<Gradient> {
        let image = self.image.as_ref()?;
        let mut stops = image.stops.to_vec();
        stops.extend(self.utility_stops());
        if stops.len() < 2 {
            return None;
        }
        // A length has no meaning on the circle of a conic gradient; the
        // whole value is invalid then, as in CSS.
        let is_conic = matches!(image.shape, GradientShape::Conic { .. });
        let positions = stops
            .iter()
            .map(|stop| {
                stop.position
                    .map(|position| without_em(position, font_size))
            })
            .collect::<Box<[_]>>();
        if is_conic
            && positions
                .iter()
                .flatten()
                .any(|position| !(position.pt == 0.0 && position.percent.is_finite()))
        {
            return None;
        }
        let colors: Vec<MixColor> = stops
            .iter()
            .map(|stop| MixColor {
                color: stop.color.color.resolve(current),
                wide: stop.color.wide,
            })
            .collect();
        if colors.iter().all(|color| color.color.a <= 0.0) {
            return None;
        }
        let interpolation = image.interpolation.unwrap_or_else(|| {
            if stops.iter().all(|stop| stop.color.is_legacy) {
                Interpolation::SRGB
            } else {
                Interpolation::OKLAB
            }
        });
        Some(Gradient {
            shape: image.shape.without_em(font_size),
            positions,
            ramps: ramps(&colors, interpolation),
        })
    }
}

impl GradientShape {
    fn without_em(self, font_size: f32) -> Self {
        let absolute = |length| without_em(length, font_size);
        match self {
            Self::Linear(_) => self,
            Self::Radial { size, center } => Self::Radial {
                size: match size {
                    RadialSize::Extent { .. } => size,
                    RadialSize::Circle(radius) => RadialSize::Circle(absolute(radius)),
                    RadialSize::Ellipse(radii) => RadialSize::Ellipse(radii.map(absolute)),
                },
                center: center.map(absolute),
            },
            Self::Conic { from, center } => Self::Conic {
                from,
                center: center.map(absolute),
            },
        }
    }
}

impl Gradient {
    /// Whether the gradient hides everything behind it.
    pub(crate) fn is_opaque(&self) -> bool {
        self.ramps.iter().flatten().all(|stop| stop.color.a >= 1.0)
    }
}

fn without_em(length: Length, font_size: f32) -> Length {
    Length {
        pt: length.pt + length.em * font_size,
        percent: length.percent,
        em: 0.0,
    }
}

/// The ramps between neighboring colors. Many stops with long ways between
/// them get a coarser approximation, so that the total stays bounded.
fn ramps(colors: &[MixColor], interpolation: Interpolation) -> Box<[Ramp]> {
    let mut tolerance = COLOR_TOLERANCE;
    loop {
        let ramps: Box<[Ramp]> = colors
            .iter()
            .zip(colors.iter().skip(1))
            .map(|(from, to)| ramp(*from, *to, interpolation, tolerance))
            .collect();
        let count: usize = ramps.iter().map(|ramp| ramp.len().saturating_sub(1)).sum();
        // No channel differs by more than one, so the loop ends.
        if count <= MAX_RAMPS || tolerance >= 1.0 {
            return ramps;
        }
        tolerance *= 1.5;
    }
}
