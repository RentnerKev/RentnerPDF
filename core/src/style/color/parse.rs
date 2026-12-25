//! Parser for the CSS color syntax used by Tailwind v4 themes and arbitrary values.

use super::convert::{
    hsl_to_srgb, linear_to_srgb, oklab_to_linear_srgb, oklab_to_oklch, oklch_to_oklab,
    srgb_to_linear, srgb_to_oklab,
};
use super::gamut::{is_srgb, oklab_to_srgb_mapped};
use super::{Color, ColorKeyword, Rgba, parse_hex, parse_keyword};
use crate::style::units::split_number;
use crate::style::values::{
    CssValueSyntax, function_arguments, split_top_level_with, split_whitespace_top_level,
};

/// Maximum nesting of `color-mix()`.
const MAX_MIX_DEPTH: usize = 4;
/// OKLab/OKLCH percentage reference for `a`, `b` and chroma (`100%` = 0.4).
const OK_PERCENT_REFERENCE: f64 = 0.4;

/// Why a color could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ColorError {
    /// Syntax error or out-of-range component.
    Invalid(String),
    /// Valid CSS that RentnerPDF does not support (yet).
    Unsupported(String),
}

#[derive(Debug, Clone, Copy)]
enum Parsed {
    Srgb { rgb: [f64; 3], alpha: f64 },
    Oklab { lab: [f64; 3], alpha: f64 },
    Oklch { lch: [f64; 3], alpha: f64 },
    Current { alpha: f64 },
}

/// Components written as `none`. They count as zero, except that
/// `color-mix()` takes them from the other color (CSS Color 4 §12.4).
#[derive(Debug, Clone, Copy, Default)]
struct Missing {
    /// The channels in the order of the color's own syntax: `rgb()`,
    /// `oklab()`, `oklch()` or a `color-mix()` result in its space.
    channels: [bool; 3],
    /// The hue of `hsl()`, which is stored as sRGB.
    hsl_hue: bool,
    alpha: bool,
}

impl Missing {
    fn of(channels: [Component; 3], alpha: Option<Component>) -> Self {
        Self {
            channels: channels.map(|channel| channel == Component::None),
            hsl_hue: false,
            alpha: alpha == Some(Component::None),
        }
    }

    /// The missing components of `parsed` in `space`, then alpha. A missing
    /// component carries over to an analogous one (CSS Color 4 §12.2):
    /// the same channel, OK lightness or a hue; others count as zero.
    fn in_space(self, parsed: &Parsed, space: MixSpace) -> [bool; 4] {
        let [lightness, ..] = self.channels;
        let [a, b, c] = match (parsed, space) {
            (Parsed::Srgb { .. }, MixSpace::Srgb | MixSpace::SrgbLinear)
            | (Parsed::Oklab { .. }, MixSpace::Oklab)
            | (Parsed::Oklch { .. }, MixSpace::Oklch) => self.channels,
            (Parsed::Oklab { .. }, MixSpace::Oklch) | (Parsed::Oklch { .. }, MixSpace::Oklab) => {
                [lightness, false, false]
            }
            (Parsed::Srgb { .. }, MixSpace::Oklch) => [false, false, self.hsl_hue],
            _ => [false; 3],
        };
        [a, b, c, self.alpha]
    }
}

impl Parsed {
    fn alpha(&self) -> f64 {
        match self {
            Self::Srgb { alpha, .. }
            | Self::Oklab { alpha, .. }
            | Self::Oklch { alpha, .. }
            | Self::Current { alpha } => *alpha,
        }
    }

    fn to_color(self) -> Color {
        let alpha = self.alpha().clamp(0.0, 1.0) as f32;
        let rgb = match self {
            Self::Current { .. } => return Color::Current { alpha },
            Self::Srgb { rgb, .. } => rgb.map(|channel| channel.clamp(0.0, 1.0)),
            Self::Oklab { lab, .. } => oklab_to_srgb_mapped(lab),
            Self::Oklch { lch, .. } => oklab_to_srgb_mapped(oklch_to_oklab(lch)),
        };
        let [r, g, b] = rgb.map(|channel| channel as f32);
        Color::Rgba(Rgba::new(r, g, b, alpha))
    }
}

/// Parses hex, named colors, `rgb()`, `hsl()`, `oklch()`, `oklab()` and
/// `color-mix(in srgb|srgb-linear|oklab|oklch, …)` and converts to sRGB.
///
/// # Errors
///
/// Returns [`ColorError::Invalid`] for malformed input and
/// [`ColorError::Unsupported`] for valid but unsupported CSS (`lab()`, `color()`, `url()`).
pub(crate) fn parse_color(text: &str) -> Result<Color, ColorError> {
    parse_at_depth(text, 0).map(|(parsed, _)| parsed.to_color())
}

/// The OKLab coordinates of a color outside of sRGB, which gradients mix
/// before they are fitted into sRGB, as browsers do.
pub(crate) fn wide_oklab(text: &str) -> Option<[f64; 3]> {
    let lab = match parse_at_depth(text, 0).ok()?.0 {
        Parsed::Oklab { lab, .. } => lab,
        Parsed::Oklch { lch, .. } => oklch_to_oklab(lch),
        Parsed::Srgb { .. } | Parsed::Current { .. } => return None,
    };
    (!is_srgb(lab)).then_some(lab)
}

fn invalid(text: &str) -> ColorError {
    ColorError::Invalid(text.to_owned())
}

fn lowercase<'a>(text: &str, buffer: &'a mut [u8]) -> Option<&'a [u8]> {
    let bytes = buffer.get_mut(..text.len())?;
    bytes.copy_from_slice(text.as_bytes());
    bytes.make_ascii_lowercase();
    Some(bytes)
}

fn parse_at_depth(text: &str, depth: usize) -> Result<(Parsed, Missing), ColorError> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        let (rgb, alpha) = parse_hex(hex).ok_or_else(|| invalid(text))?;
        let parsed = Parsed::Srgb {
            rgb: rgb.map(channel_from_byte),
            alpha: channel_from_byte(alpha),
        };
        return Ok((parsed, Missing::default()));
    }
    if let Some(open) = text.find('(') {
        let function = text.get(..open).ok_or_else(|| invalid(text))?;
        let mut buffer = [0; "light-dark".len()];
        let name = lowercase(function, &mut buffer).ok_or_else(|| invalid(text))?;
        let arguments = function_arguments(text, function).ok_or_else(|| invalid(text))?;
        return match name {
            b"rgb" | b"rgba" => parse_rgb(arguments).ok_or_else(|| invalid(text)),
            b"hsl" | b"hsla" => parse_hsl(arguments).ok_or_else(|| invalid(text)),
            b"oklch" => parse_oklch(arguments).ok_or_else(|| invalid(text)),
            b"oklab" => parse_oklab(arguments).ok_or_else(|| invalid(text)),
            b"color-mix" if depth < MAX_MIX_DEPTH => parse_mix(arguments, depth + 1),
            b"color-mix" => Err(ColorError::Unsupported(
                "color-mix() nested too deeply".into(),
            )),
            b"lab" | b"lch" | b"hwb" | b"color" | b"light-dark" | b"url" | b"var" => {
                let name = function.to_ascii_lowercase();
                Err(ColorError::Unsupported(format!(
                    "{name}() is not supported in PDF colors"
                )))
            }
            _ => Err(invalid(text)),
        };
    }
    let parsed = match parse_keyword(text).ok_or_else(|| invalid(text))? {
        ColorKeyword::Rgb(rgb) => Parsed::Srgb {
            rgb: rgb.map(channel_from_byte),
            alpha: 1.0,
        },
        ColorKeyword::Transparent => Parsed::Srgb {
            rgb: [0.0; 3],
            alpha: 0.0,
        },
        ColorKeyword::Current => Parsed::Current { alpha: 1.0 },
    };
    Ok((parsed, Missing::default()))
}

fn channel_from_byte(value: u8) -> f64 {
    f64::from(value) / 255.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Component {
    Number(f64),
    Percent(f64),
    /// Degrees.
    Angle(f64),
    None,
}

fn component(text: &str) -> Option<Component> {
    if text.eq_ignore_ascii_case("none") {
        return Some(Component::None);
    }
    let (value, unit) = split_number(text)?;
    let value = f64::from(value);
    let mut buffer = [0; "grad".len()];
    Some(match lowercase(unit, &mut buffer)? {
        b"" => Component::Number(value),
        b"%" => Component::Percent(value),
        b"deg" => Component::Angle(value),
        b"rad" => Component::Angle(value.to_degrees()),
        b"grad" => Component::Angle(value * 0.9),
        b"turn" => Component::Angle(value * 360.0),
        _ => return None,
    })
}

/// Splits modern (`a b c / alpha`) and legacy (`a, b, c, alpha`) argument lists.
fn components(arguments: &str) -> Option<([Component; 3], Option<Component>)> {
    let ([a, b, c], alpha) = if arguments.contains(',') {
        let mut parts = split_top_level_with(arguments, ',', CssValueSyntax::Tailwind);
        let main = [parts.next()?, parts.next()?, parts.next()?];
        let alpha = parts.next();
        if parts.next().is_some() {
            return None;
        }
        (main, alpha)
    } else {
        let mut halves = split_top_level_with(arguments, '/', CssValueSyntax::Tailwind);
        let main = halves.next()?;
        let alpha = halves.next();
        if halves.next().is_some() {
            return None;
        }
        let parts = split_whitespace_top_level(main);
        let [a, b, c] = parts.as_slice() else {
            return None;
        };
        ([*a, *b, *c], alpha)
    };
    let alpha = match alpha {
        Some(alpha) => Some(component(alpha.trim())?),
        None => None,
    };
    Some((
        [
            component(a.trim())?,
            component(b.trim())?,
            component(c.trim())?,
        ],
        alpha,
    ))
}

fn alpha_value(alpha: Option<Component>) -> Option<f64> {
    match alpha {
        None => Some(1.0),
        Some(Component::Number(value)) => Some(value.clamp(0.0, 1.0)),
        Some(Component::Percent(value)) => Some((value / 100.0).clamp(0.0, 1.0)),
        Some(Component::None) => Some(0.0),
        Some(Component::Angle(_)) => None,
    }
}

fn parse_rgb(arguments: &str) -> Option<(Parsed, Missing)> {
    let (channels, alpha) = components(arguments)?;
    let channel = |component: Component| match component {
        Component::Number(value) => Some((value / 255.0).clamp(0.0, 1.0)),
        Component::Percent(value) => Some((value / 100.0).clamp(0.0, 1.0)),
        Component::None => Some(0.0),
        Component::Angle(_) => None,
    };
    let [r, g, b] = channels;
    let parsed = Parsed::Srgb {
        rgb: [channel(r)?, channel(g)?, channel(b)?],
        alpha: alpha_value(alpha)?,
    };
    Some((parsed, Missing::of(channels, alpha)))
}

fn hue(component: Component) -> Option<f64> {
    match component {
        Component::Number(value) | Component::Angle(value) => Some(value),
        Component::None => Some(0.0),
        Component::Percent(_) => None,
    }
}

fn parse_hsl(arguments: &str) -> Option<(Parsed, Missing)> {
    let ([h, s, l], alpha) = components(arguments)?;
    let fraction = |component: Component| match component {
        Component::Number(value) | Component::Percent(value) => {
            Some((value / 100.0).clamp(0.0, 1.0))
        }
        Component::None => Some(0.0),
        Component::Angle(_) => None,
    };
    let parsed = Parsed::Srgb {
        rgb: hsl_to_srgb(hue(h)?, fraction(s)?, fraction(l)?),
        alpha: alpha_value(alpha)?,
    };
    // Only the hue has an analogous component in a mixing space.
    let missing = Missing {
        channels: [false; 3],
        hsl_hue: h == Component::None,
        alpha: alpha == Some(Component::None),
    };
    Some((parsed, missing))
}

fn lightness(component: Component) -> Option<f64> {
    match component {
        Component::Number(value) => Some(value.clamp(0.0, 1.0)),
        Component::Percent(value) => Some((value / 100.0).clamp(0.0, 1.0)),
        Component::None => Some(0.0),
        Component::Angle(_) => None,
    }
}

fn ok_axis(component: Component) -> Option<f64> {
    match component {
        Component::Number(value) => Some(value),
        Component::Percent(value) => Some(value / 100.0 * OK_PERCENT_REFERENCE),
        Component::None => Some(0.0),
        Component::Angle(_) => None,
    }
}

fn parse_oklch(arguments: &str) -> Option<(Parsed, Missing)> {
    let (channels, alpha) = components(arguments)?;
    let [l, c, h] = channels;
    let parsed = Parsed::Oklch {
        lch: [lightness(l)?, ok_axis(c)?.max(0.0), hue(h)?],
        alpha: alpha_value(alpha)?,
    };
    Some((parsed, Missing::of(channels, alpha)))
}

fn parse_oklab(arguments: &str) -> Option<(Parsed, Missing)> {
    let (channels, alpha) = components(arguments)?;
    let [l, a, b] = channels;
    let parsed = Parsed::Oklab {
        lab: [lightness(l)?, ok_axis(a)?, ok_axis(b)?],
        alpha: alpha_value(alpha)?,
    };
    Some((parsed, Missing::of(channels, alpha)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MixSpace {
    Srgb,
    SrgbLinear,
    Oklab,
    Oklch,
}

/// `color-mix(in <space>, <color> [<p>], <color> [<p>])` with premultiplied alpha
/// and shorter-hue interpolation (CSS Color 5 §2).
fn parse_mix(arguments: &str, depth: usize) -> Result<(Parsed, Missing), ColorError> {
    let mut parts = split_top_level_with(arguments, ',', CssValueSyntax::Tailwind);
    let (Some(space), Some(first), Some(second), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid(arguments));
    };
    let mut words = space.split_whitespace();
    let name = match (words.next(), words.next(), words.next(), words.next()) {
        (Some("in"), Some(name), None, None) => name,
        (Some("in"), Some(name), Some("shorter"), Some("hue")) if words.next().is_none() => name,
        _ => {
            return Err(ColorError::Unsupported(format!(
                "color-mix() interpolation `{space}` is not supported"
            )));
        }
    };
    let mut buffer = [0; "srgb-linear".len()];
    let space = match lowercase(name, &mut buffer) {
        Some(b"srgb") => MixSpace::Srgb,
        Some(b"srgb-linear") => MixSpace::SrgbLinear,
        Some(b"oklab") => MixSpace::Oklab,
        Some(b"oklch") => MixSpace::Oklch,
        _ => {
            let name = name.to_ascii_lowercase();
            return Err(ColorError::Unsupported(format!(
                "color-mix() in {name} is not supported"
            )));
        }
    };
    let (first, first_missing, first_percent) = mix_argument(first, depth)?;
    let (second, second_missing, second_percent) = mix_argument(second, depth)?;
    let (first_weight, second_weight, alpha_multiplier) =
        mix_weights(first_percent, second_percent).ok_or_else(|| invalid(arguments))?;
    if matches!(first, Parsed::Current { .. }) || matches!(second, Parsed::Current { .. }) {
        return Err(ColorError::Unsupported(
            "color-mix() with currentColor is resolved during layout only".into(),
        ));
    }
    let to_space = |parsed: Parsed| -> [f64; 3] {
        let lab = match parsed {
            Parsed::Srgb { rgb, .. } => match space {
                MixSpace::Srgb => return rgb,
                MixSpace::SrgbLinear => return rgb.map(srgb_to_linear),
                MixSpace::Oklab | MixSpace::Oklch => srgb_to_oklab(rgb),
            },
            Parsed::Oklab { lab, .. } => lab,
            Parsed::Oklch { lch, .. } => oklch_to_oklab(lch),
            Parsed::Current { .. } => [0.0; 3],
        };
        match space {
            MixSpace::Srgb => oklab_to_linear_srgb(lab).map(linear_to_srgb),
            MixSpace::SrgbLinear => oklab_to_linear_srgb(lab),
            MixSpace::Oklab => lab,
            MixSpace::Oklch => oklab_to_oklch(lab),
        }
    };
    let (mut alpha1, mut alpha2) = (first.alpha(), second.alpha());
    let (mut coords1, mut coords2) = (to_space(first), to_space(second));
    let missing1 = first_missing.in_space(&first, space);
    let missing2 = second_missing.in_space(&second, space);
    // A component missing in one color takes the other's value (§12.4);
    // missing in both, it stays missing.
    let values1 = coords1.iter_mut().chain([&mut alpha1]);
    let values2 = coords2.iter_mut().chain([&mut alpha2]);
    let mut both = [false; 4];
    for (((value1, value2), missing_in_both), missing) in values1
        .zip(values2)
        .zip(&mut both)
        .zip(missing1.into_iter().zip(missing2))
    {
        match missing {
            (true, false) => *value1 = *value2,
            (false, true) => *value2 = *value1,
            (true, true) => *missing_in_both = true,
            (false, false) => {}
        }
    }
    let [a, b, c, alpha] = both;
    let missing = Missing {
        channels: [a, b, c],
        hsl_hue: false,
        alpha,
    };
    if space == MixSpace::Oklch {
        fix_missing_hue(&mut coords1, alpha1, &mut coords2, alpha2);
    }
    let alpha = alpha1 * first_weight + alpha2 * second_weight;
    let mixed = if alpha <= 0.0 {
        [0.0; 3]
    } else {
        let mut mixed = [0.0; 3];
        for (index, slot) in mixed.iter_mut().enumerate() {
            let (Some(left), Some(right)) = (coords1.get(index), coords2.get(index)) else {
                continue;
            };
            // Hue is not premultiplied (CSS Color 4 §12.3).
            *slot = if space == MixSpace::Oklch && index == 2 {
                left * first_weight + right * second_weight
            } else {
                (left * alpha1 * first_weight + right * alpha2 * second_weight) / alpha
            };
        }
        mixed
    };
    let alpha = alpha * alpha_multiplier;
    let parsed = match space {
        MixSpace::Srgb => Parsed::Srgb { rgb: mixed, alpha },
        MixSpace::SrgbLinear => Parsed::Srgb {
            rgb: mixed.map(linear_to_srgb),
            alpha,
        },
        MixSpace::Oklab => Parsed::Oklab { lab: mixed, alpha },
        MixSpace::Oklch => Parsed::Oklch { lch: mixed, alpha },
    };
    Ok((parsed, missing))
}

/// Achromatic or transparent colors have a powerless hue: take the other one,
/// then use the shorter arc.
fn fix_missing_hue(first: &mut [f64; 3], alpha1: f64, second: &mut [f64; 3], alpha2: f64) {
    let missing = |coords: &[f64; 3], alpha: f64| coords[1] < 1e-6 || alpha <= 0.0;
    match (missing(first, alpha1), missing(second, alpha2)) {
        (true, false) => first[2] = second[2],
        (false, true) => second[2] = first[2],
        _ => {}
    }
    let difference = second[2] - first[2];
    if difference > 180.0 {
        first[2] += 360.0;
    } else if difference < -180.0 {
        second[2] += 360.0;
    }
}

fn mix_argument(text: &str, depth: usize) -> Result<(Parsed, Missing, Option<f64>), ColorError> {
    let tokens = split_whitespace_top_level(text);
    let mut color = None;
    let mut percent = None;
    for token in tokens {
        match component(token) {
            Some(Component::Percent(value)) if percent.is_none() => percent = Some(value),
            _ if color.is_none() => color = Some(parse_at_depth(token, depth)?),
            _ => return Err(invalid(text)),
        }
    }
    let (color, missing) = color.ok_or_else(|| invalid(text))?;
    Ok((color, missing, percent))
}

/// Normalizes `color-mix()` percentages to weights plus an alpha multiplier.
fn mix_weights(first: Option<f64>, second: Option<f64>) -> Option<(f64, f64, f64)> {
    let (first, second) = match (first, second) {
        (None, None) => (50.0, 50.0),
        (Some(first), None) => (first, 100.0 - first),
        (None, Some(second)) => (100.0 - second, second),
        (Some(first), Some(second)) => (first, second),
    };
    if !(0.0..=100.0).contains(&first) || !(0.0..=100.0).contains(&second) {
        return None;
    }
    let sum = first + second;
    if sum <= 0.0 {
        return None;
    }
    Some((first / sum, second / sum, sum.min(100.0) / 100.0))
}
