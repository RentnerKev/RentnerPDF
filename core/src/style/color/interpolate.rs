//! Interpolation between two colors of a gradient (CSS Color 4 §12), and its
//! approximation by the straight sRGB ramps that PDF and canvas draw.

use super::Rgba;
use super::convert::{
    hsl_to_srgb, linear_to_srgb, oklab_to_oklch, oklab_to_srgb, oklch_to_oklab, srgb_to_hsl,
    srgb_to_linear, srgb_to_oklab,
};

/// Chroma or saturation below which a color has no hue of its own.
const ACHROMATIC: f64 = 1e-4;
/// How often a ramp is halved at most.
const MAX_DEPTH: u32 = 8;

/// The space in which colors are mixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorSpace {
    Srgb,
    SrgbLinear,
    Hsl,
    Oklab,
    Oklch,
}

/// The way around the hue circle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HueMethod {
    Shorter,
    Longer,
    Increasing,
    Decreasing,
}

/// `in <space> [<method> hue]`; spaces without a hue ignore the method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Interpolation {
    pub(crate) space: ColorSpace,
    pub(crate) hue: HueMethod,
}

impl Interpolation {
    /// Tailwind CSS v4's default, and CSS's for colors that are not all sRGB.
    pub(crate) const OKLAB: Self = Self::new(ColorSpace::Oklab);
    /// CSS's default for `#rgb`, `rgb()`, `hsl()` and named colors.
    pub(crate) const SRGB: Self = Self::new(ColorSpace::Srgb);

    pub(crate) const fn new(space: ColorSpace) -> Self {
        Self {
            space,
            hue: HueMethod::Shorter,
        }
    }
}

/// A color to mix with another one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MixColor {
    pub(crate) color: Rgba,
    /// OKLab coordinates of a color outside of sRGB, before `color` was
    /// fitted into it.
    pub(crate) wide: Option<[f64; 3]>,
}

impl From<Rgba> for MixColor {
    fn from(color: Rgba) -> Self {
        Self { color, wide: None }
    }
}

/// A color at a fraction of the way between two gradient stops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RampStop {
    pub(crate) at: f32,
    pub(crate) color: Rgba,
}

/// The way from one color to another: coordinates in the mixing space, all
/// but the hue multiplied by alpha.
struct Mix {
    space: ColorSpace,
    from: [f64; 3],
    to: [f64; 3],
    alpha: [f64; 2],
}

impl ColorSpace {
    /// The index of the hue among the coordinates.
    const fn hue(self) -> Option<usize> {
        match self {
            Self::Hsl => Some(0),
            Self::Oklch => Some(2),
            Self::Srgb | Self::SrgbLinear | Self::Oklab => None,
        }
    }

    fn coordinates(self, MixColor { color, wide }: MixColor) -> [f64; 3] {
        let fitted = [color.r, color.g, color.b].map(f64::from);
        let rgb = || wide.map_or(fitted, oklab_to_srgb);
        let oklab = || wide.unwrap_or_else(|| srgb_to_oklab(fitted));
        match self {
            Self::Srgb => rgb(),
            Self::SrgbLinear => rgb().map(srgb_to_linear),
            Self::Hsl => srgb_to_hsl(rgb()),
            Self::Oklab => oklab(),
            Self::Oklch => oklab_to_oklch(oklab()),
        }
    }

    fn rgb(self, coordinates: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Srgb => coordinates,
            Self::SrgbLinear => coordinates.map(linear_to_srgb),
            Self::Hsl => {
                let [hue, saturation, lightness] = coordinates;
                hsl_to_srgb(hue, saturation, lightness)
            }
            Self::Oklab => oklab_to_srgb(coordinates),
            Self::Oklch => oklab_to_srgb(oklch_to_oklab(coordinates)),
        }
        // Browsers clip what lies outside of sRGB between two stops.
        .map(|channel| channel.clamp(0.0, 1.0))
    }

    /// Gray and transparent colors have no hue.
    fn is_hueless(self, coordinates: [f64; 3], alpha: f64) -> bool {
        // The second coordinate is the saturation or the chroma.
        coordinates[1] < ACHROMATIC || alpha <= 0.0
    }
}

/// Moves two hues to the arc of the method (CSS Color 4 §12.4).
fn fix_hues(from: &mut f64, to: &mut f64, method: HueMethod) {
    let difference = *to - *from;
    match method {
        HueMethod::Shorter if difference > 180.0 => *from += 360.0,
        HueMethod::Shorter if difference < -180.0 => *to += 360.0,
        HueMethod::Longer if difference > 0.0 && difference < 180.0 => *from += 360.0,
        HueMethod::Longer if difference > -180.0 && difference <= 0.0 => *to += 360.0,
        HueMethod::Increasing if difference < 0.0 => *to += 360.0,
        HueMethod::Decreasing if difference > 0.0 => *from += 360.0,
        _ => {}
    }
}

impl Mix {
    fn new(from: MixColor, to: MixColor, interpolation: Interpolation) -> Self {
        let Interpolation { space, hue: method } = interpolation;
        let mut coordinates = [from, to].map(|color| space.coordinates(color));
        let alpha = [from, to].map(|color| f64::from(color.color.a));
        let hue = space.hue();
        if let Some(hue) = hue {
            let [first, second] = &mut coordinates;
            match (
                space.is_hueless(*first, alpha[0]),
                space.is_hueless(*second, alpha[1]),
            ) {
                (true, false) => first[hue] = second[hue],
                (false, true) => second[hue] = first[hue],
                _ => {}
            }
            fix_hues(&mut first[hue], &mut second[hue], method);
        }
        for (coordinates, alpha) in coordinates.iter_mut().zip(alpha) {
            for (index, value) in coordinates.iter_mut().enumerate() {
                if Some(index) != hue {
                    *value *= alpha;
                }
            }
        }
        let [from, to] = coordinates;
        Self {
            space,
            from,
            to,
            alpha,
        }
    }

    /// The color at `at` (`0.0..=1.0`) with straight alpha. At a transparent
    /// end this is the color the ramp fades to or from.
    fn color(&self, at: f64) -> Rgba {
        let between = |from: f64, to: f64, at: f64| from + (to - from) * at;
        let alpha = between(self.alpha[0], self.alpha[1], at);
        let alpha = if alpha > 0.0 { alpha } else { 0.0 };
        // Close to the transparent end the color no longer changes.
        let near = if alpha > 0.0 {
            at
        } else if self.alpha[0] > 0.0 {
            at.min(1.0 - 1e-6)
        } else {
            at.max(1e-6)
        };
        let divisor = between(self.alpha[0], self.alpha[1], near);
        let hue = self.space.hue();
        let mut coordinates = [0.0; 3];
        for (index, slot) in coordinates.iter_mut().enumerate() {
            let value = between(self.from[index], self.to[index], near);
            *slot = if Some(index) == hue {
                value
            } else if divisor > 0.0 {
                value / divisor
            } else {
                0.0
            };
        }
        let [r, g, b] = self.space.rgb(coordinates).map(|channel| channel as f32);
        Rgba::new(r, g, b, alpha as f32)
    }

    /// Adds the stops after `from` up to `to`, so that straight ramps
    /// between them stay within `tolerance` of the mixed colors.
    fn refine(&self, from: RampStop, to: RampStop, tolerance: f32, depth: u32, out: &mut Ramp) {
        let point = |share: f32| from.at + (to.at - from.at) * share;
        let is_close = |share: f32| {
            let exact = self.color(f64::from(point(share)));
            let straight = lerp(from.color, to.color, share);
            distance(exact, straight) * exact.a <= tolerance
        };
        if depth == 0 || [0.25, 0.5, 0.75].into_iter().all(is_close) {
            out.push(to);
            return;
        }
        let middle = RampStop {
            at: point(0.5),
            color: self.color(f64::from(point(0.5))),
        };
        self.refine(from, middle, tolerance, depth - 1, out);
        self.refine(middle, to, tolerance, depth - 1, out);
    }
}

/// Stops from `at` 0 to 1 with ascending positions.
pub(crate) type Ramp = Vec<RampStop>;

/// The straight sRGB color between two others, as PDF and canvas mix them.
pub(crate) fn lerp(from: Rgba, to: Rgba, at: f32) -> Rgba {
    let between = |from: f32, to: f32| from + (to - from) * at;
    Rgba::new(
        between(from.r, to.r),
        between(from.g, to.g),
        between(from.b, to.b),
        between(from.a, to.a),
    )
}

/// The largest difference of a color channel.
fn distance(first: Rgba, second: Rgba) -> f32 {
    [first.r - second.r, first.g - second.g, first.b - second.b]
        .into_iter()
        .fold(0.0, |most, difference| most.max(difference.abs()))
}

/// The mixed colors between two gradient stops as straight sRGB ramps.
/// `tolerance` is the largest error of a visible channel (`0.0..=1.0`).
pub(crate) fn ramp(
    from: MixColor,
    to: MixColor,
    interpolation: Interpolation,
    tolerance: f32,
) -> Ramp {
    let mix = Mix::new(from, to, interpolation);
    let (from, to) = (from.color, to.color);
    let mut out = Vec::new();
    let first = RampStop {
        at: 0.0,
        color: end_color(from, to),
    };
    let last = RampStop {
        at: 1.0,
        color: end_color(to, from),
    };
    out.push(first);
    mix.refine(first, last, tolerance, MAX_DEPTH, &mut out);
    out
}

/// The color of a ramp's end: its own, or the other end's if it is
/// transparent, since premultiplied colors fade without changing.
fn end_color(color: Rgba, other: Rgba) -> Rgba {
    if color.a > 0.0 {
        color
    } else {
        Rgba { a: 0.0, ..other }
    }
}
