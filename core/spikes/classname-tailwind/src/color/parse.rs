//! Parser for the CSS color syntax used by Tailwind v4 themes and arbitrary values.

use super::convert::{
    hsl_to_srgb, linear_to_srgb, oklab_to_linear_srgb, oklab_to_oklch, oklch_to_oklab,
    srgb_to_linear, srgb_to_oklab,
};
use super::gamut::{GamutMapping, oklab_to_srgb_mapped};
use super::{Color, Rgba};
use crate::units::split_number;
use crate::values::{function_arguments, split_top_level, split_whitespace_top_level};

/// Maximum nesting of `color-mix()`.
const MAX_MIX_DEPTH: usize = 4;
/// OKLab/OKLCH percentage reference for `a`, `b` and chroma (`100%` = 0.4).
const OK_PERCENT_REFERENCE: f64 = 0.4;

/// Why a color could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorError {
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

impl Parsed {
    fn alpha(&self) -> f64 {
        match self {
            Self::Srgb { alpha, .. }
            | Self::Oklab { alpha, .. }
            | Self::Oklch { alpha, .. }
            | Self::Current { alpha } => *alpha,
        }
    }

    fn to_color(self, mapping: GamutMapping) -> Color {
        let alpha = self.alpha().clamp(0.0, 1.0) as f32;
        let rgb = match self {
            Self::Current { .. } => return Color::Current { alpha },
            Self::Srgb { rgb, .. } => rgb.map(|channel| channel.clamp(0.0, 1.0)),
            Self::Oklab { lab, .. } => oklab_to_srgb_mapped(lab, mapping),
            Self::Oklch { lch, .. } => oklab_to_srgb_mapped(oklch_to_oklab(lch), mapping),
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
pub fn parse_color(text: &str, mapping: GamutMapping) -> Result<Color, ColorError> {
    parse_at_depth(text, 0).map(|parsed| parsed.to_color(mapping))
}

fn invalid(text: &str) -> ColorError {
    ColorError::Invalid(text.to_owned())
}

fn parse_at_depth(text: &str, depth: usize) -> Result<Parsed, ColorError> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex).ok_or_else(|| invalid(text));
    }
    let lower = text.to_ascii_lowercase();
    if let Some(open) = lower.find('(') {
        let name = lower.get(..open).unwrap_or_default();
        let arguments = function_arguments(text, name).ok_or_else(|| invalid(text))?;
        return match name {
            "rgb" | "rgba" => parse_rgb(arguments).ok_or_else(|| invalid(text)),
            "hsl" | "hsla" => parse_hsl(arguments).ok_or_else(|| invalid(text)),
            "oklch" => parse_oklch(arguments).ok_or_else(|| invalid(text)),
            "oklab" => parse_oklab(arguments).ok_or_else(|| invalid(text)),
            "color-mix" if depth < MAX_MIX_DEPTH => parse_mix(arguments, depth + 1),
            "color-mix" => Err(ColorError::Unsupported(
                "color-mix() nested too deeply".into(),
            )),
            "lab" | "lch" | "hwb" | "color" | "light-dark" | "url" | "var" => Err(
                ColorError::Unsupported(format!("{name}() is not supported in PDF colors")),
            ),
            _ => Err(invalid(text)),
        };
    }
    named(&lower).ok_or_else(|| invalid(text))
}

fn parse_hex(hex: &str) -> Option<Parsed> {
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |index: usize| -> Option<f64> {
        let character = hex.as_bytes().get(index).copied()?;
        (character as char).to_digit(16).map(f64::from)
    };
    let (rgb, alpha) = match hex.len() {
        3 | 4 => {
            let short = |index| digit(index).map(|value| value * 17.0 / 255.0);
            let alpha = if hex.len() == 4 { short(3)? } else { 1.0 };
            ([short(0)?, short(1)?, short(2)?], alpha)
        }
        6 | 8 => {
            let pair = |index| Some((digit(index)? * 16.0 + digit(index + 1)?) / 255.0);
            let alpha = if hex.len() == 8 { pair(6)? } else { 1.0 };
            ([pair(0)?, pair(2)?, pair(4)?], alpha)
        }
        _ => return None,
    };
    Some(Parsed::Srgb { rgb, alpha })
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
    Some(match unit.to_ascii_lowercase().as_str() {
        "" => Component::Number(value),
        "%" => Component::Percent(value),
        "deg" => Component::Angle(value),
        "rad" => Component::Angle(value.to_degrees()),
        "grad" => Component::Angle(value * 0.9),
        "turn" => Component::Angle(value * 360.0),
        _ => return None,
    })
}

/// Splits modern (`a b c / alpha`) and legacy (`a, b, c, alpha`) argument lists.
fn components(arguments: &str) -> Option<([Component; 3], Option<Component>)> {
    let (main, alpha) = if arguments.contains(',') {
        let parts = split_top_level(arguments, ',');
        match parts.as_slice() {
            [a, b, c] => (vec![*a, *b, *c], None),
            [a, b, c, alpha] => (vec![*a, *b, *c], Some(*alpha)),
            _ => return None,
        }
    } else {
        let mut halves = split_top_level(arguments, '/').into_iter();
        let main = halves.next()?;
        let alpha = halves.next();
        if halves.next().is_some() {
            return None;
        }
        (split_whitespace_top_level(main), alpha)
    };
    let [a, b, c] = main.as_slice() else {
        return None;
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

fn parse_rgb(arguments: &str) -> Option<Parsed> {
    let (channels, alpha) = components(arguments)?;
    let channel = |component: Component| match component {
        Component::Number(value) => Some((value / 255.0).clamp(0.0, 1.0)),
        Component::Percent(value) => Some((value / 100.0).clamp(0.0, 1.0)),
        Component::None => Some(0.0),
        Component::Angle(_) => None,
    };
    let [r, g, b] = channels;
    Some(Parsed::Srgb {
        rgb: [channel(r)?, channel(g)?, channel(b)?],
        alpha: alpha_value(alpha)?,
    })
}

fn hue(component: Component) -> Option<f64> {
    match component {
        Component::Number(value) | Component::Angle(value) => Some(value),
        Component::None => Some(0.0),
        Component::Percent(_) => None,
    }
}

fn parse_hsl(arguments: &str) -> Option<Parsed> {
    let ([h, s, l], alpha) = components(arguments)?;
    let fraction = |component: Component| match component {
        Component::Number(value) | Component::Percent(value) => {
            Some((value / 100.0).clamp(0.0, 1.0))
        }
        Component::None => Some(0.0),
        Component::Angle(_) => None,
    };
    Some(Parsed::Srgb {
        rgb: hsl_to_srgb(hue(h)?, fraction(s)?, fraction(l)?),
        alpha: alpha_value(alpha)?,
    })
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

fn parse_oklch(arguments: &str) -> Option<Parsed> {
    let ([l, c, h], alpha) = components(arguments)?;
    Some(Parsed::Oklch {
        lch: [lightness(l)?, ok_axis(c)?.max(0.0), hue(h)?],
        alpha: alpha_value(alpha)?,
    })
}

fn parse_oklab(arguments: &str) -> Option<Parsed> {
    let ([l, a, b], alpha) = components(arguments)?;
    Some(Parsed::Oklab {
        lab: [lightness(l)?, ok_axis(a)?, ok_axis(b)?],
        alpha: alpha_value(alpha)?,
    })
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
fn parse_mix(arguments: &str, depth: usize) -> Result<Parsed, ColorError> {
    let parts = split_top_level(arguments, ',');
    let [space, first, second] = parts.as_slice() else {
        return Err(invalid(arguments));
    };
    let space_words: Vec<&str> = space.split_whitespace().collect();
    let space = match space_words.as_slice() {
        ["in", name] | ["in", name, "shorter", "hue"] => match name.to_ascii_lowercase().as_str() {
            "srgb" => MixSpace::Srgb,
            "srgb-linear" => MixSpace::SrgbLinear,
            "oklab" => MixSpace::Oklab,
            "oklch" => MixSpace::Oklch,
            other => {
                return Err(ColorError::Unsupported(format!(
                    "color-mix() in {other} is not supported"
                )));
            }
        },
        _ => {
            return Err(ColorError::Unsupported(format!(
                "color-mix() interpolation `{space}` is not supported"
            )));
        }
    };
    let (first, first_percent) = mix_argument(first, depth)?;
    let (second, second_percent) = mix_argument(second, depth)?;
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
    let (alpha1, alpha2) = (first.alpha(), second.alpha());
    let (mut coords1, mut coords2) = (to_space(first), to_space(second));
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
    Ok(match space {
        MixSpace::Srgb => Parsed::Srgb { rgb: mixed, alpha },
        MixSpace::SrgbLinear => Parsed::Srgb {
            rgb: mixed.map(linear_to_srgb),
            alpha,
        },
        MixSpace::Oklab => Parsed::Oklab { lab: mixed, alpha },
        MixSpace::Oklch => Parsed::Oklch { lch: mixed, alpha },
    })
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

fn mix_argument(text: &str, depth: usize) -> Result<(Parsed, Option<f64>), ColorError> {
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
    let color = color.ok_or_else(|| invalid(text))?;
    Ok((color, percent))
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

fn named(name: &str) -> Option<Parsed> {
    if name == "currentcolor" {
        return Some(Parsed::Current { alpha: 1.0 });
    }
    if name == "transparent" {
        return Some(Parsed::Srgb {
            rgb: [0.0; 3],
            alpha: 0.0,
        });
    }
    // CSS Level 1 keywords plus `orange` and `gray`/`grey`; the full CSS
    // named-color table (148 entries) is data-only work for Phase 1.
    let hex = match name {
        "black" => "000000",
        "white" => "ffffff",
        "red" => "ff0000",
        "green" => "008000",
        "lime" => "00ff00",
        "blue" => "0000ff",
        "yellow" => "ffff00",
        "aqua" | "cyan" => "00ffff",
        "fuchsia" | "magenta" => "ff00ff",
        "silver" => "c0c0c0",
        "gray" | "grey" => "808080",
        "maroon" => "800000",
        "olive" => "808000",
        "purple" => "800080",
        "teal" => "008080",
        "navy" => "000080",
        "orange" => "ffa500",
        _ => return None,
    };
    parse_hex(hex)
}
