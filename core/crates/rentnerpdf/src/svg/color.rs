//! Colors (CSS Color 4 as SVG uses it): the named colors, `transparent`,
//! hex notation, `rgb()`/`rgba()`, `hsl()`/`hsla()` and `currentColor`.
//! Only arithmetic is used, so every platform computes the same channels.

use super::number::Scanner;
use super::transform::degrees;
use crate::style::{ColorKeyword, parse_hex, parse_keyword};

/// A parsed color value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Color {
    /// Gamma-encoded sRGB channels and alpha, each `0.0..=1.0`.
    Rgba([f32; 3], f32),
    /// The element's `color` property.
    Current,
}

impl Color {
    pub(super) const BLACK: Self = Self::Rgba([0.0, 0.0, 0.0], 1.0);
}

pub(super) fn parse_color(text: &str) -> Option<Color> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        let (rgb, alpha) = parse_hex(hex)?;
        return Some(Color::Rgba(
            rgb.map(channel_from_byte),
            channel_from_byte(alpha),
        ));
    }
    if let Some(open) = text.find('(') {
        let name = text.get(..open)?.trim().to_ascii_lowercase();
        let arguments = text.get(open + 1..)?.strip_suffix(')')?;
        return match name.as_str() {
            "rgb" | "rgba" => parse_rgb(arguments),
            "hsl" | "hsla" => parse_hsl(arguments),
            _ => None,
        };
    }
    Some(match parse_keyword(text)? {
        ColorKeyword::Rgb(rgb) => Color::Rgba(rgb.map(channel_from_byte), 1.0),
        ColorKeyword::Transparent => Color::Rgba([0.0; 3], 0.0),
        ColorKeyword::Current => Color::Current,
    })
}

fn channel_from_byte(value: u8) -> f32 {
    f32::from(value) / 255.0
}

/// The arguments of a color function: comma-separated (legacy) or
/// space-separated with an optional `/ alpha`. Values keep their `%`.
fn arguments(text: &str) -> Option<Vec<(f64, bool)>> {
    let mut scanner = Scanner::new(text);
    let mut values = Vec::new();
    scanner.skip_spaces();
    while !scanner.is_end() {
        let mut value = scanner.number()?;
        let percent = scanner.eat(b'%');
        // Hue units: `deg`, `grad`, `rad` or `turn` in any case, converted
        // to the degrees of a bare hue.
        let unit = scanner.rest();
        let len = unit.bytes().take_while(u8::is_ascii_alphabetic).count();
        if !percent && len > 0 {
            value = degrees((value, unit.get(..len)?))?;
            for _ in 0..len {
                scanner.advance();
            }
        }
        values.push((value, percent));
        scanner.skip_spaces();
        if !scanner.eat(b',') {
            scanner.eat(b'/');
        }
        scanner.skip_spaces();
    }
    Some(values)
}

fn alpha(value: Option<&(f64, bool)>) -> f32 {
    match value {
        None => 1.0,
        Some((value, true)) => (*value / 100.0).clamp(0.0, 1.0) as f32,
        Some((value, false)) => value.clamp(0.0, 1.0) as f32,
    }
}

fn parse_rgb(text: &str) -> Option<Color> {
    let values = arguments(text)?;
    if !(3..=4).contains(&values.len()) {
        return None;
    }
    let channel = |(value, percent): &(f64, bool)| {
        let fraction = if *percent {
            value / 100.0
        } else {
            value / 255.0
        };
        fraction.clamp(0.0, 1.0) as f32
    };
    Some(Color::Rgba(
        [
            channel(values.first()?),
            channel(values.get(1)?),
            channel(values.get(2)?),
        ],
        alpha(values.get(3)),
    ))
}

fn parse_hsl(text: &str) -> Option<Color> {
    let values = arguments(text)?;
    if !(3..=4).contains(&values.len()) {
        return None;
    }
    let (hue, _) = values.first()?;
    let (saturation, _) = values.get(1)?;
    let (lightness, _) = values.get(2)?;
    let hue = hue.rem_euclid(360.0) / 60.0;
    let saturation = (saturation / 100.0).clamp(0.0, 1.0);
    let lightness = (lightness / 100.0).clamp(0.0, 1.0);
    // CSS Color 4, §7.1.
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match hue {
        h if h < 1.0 => (chroma, x, 0.0),
        h if h < 2.0 => (x, chroma, 0.0),
        h if h < 3.0 => (0.0, chroma, x),
        h if h < 4.0 => (0.0, x, chroma),
        h if h < 5.0 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |value: f64| (value + m).clamp(0.0, 1.0) as f32;
    Some(Color::Rgba(
        [channel(r), channel(g), channel(b)],
        alpha(values.get(3)),
    ))
}
