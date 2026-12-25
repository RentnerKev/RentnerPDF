//! Parser for the arguments of CSS's `linear-gradient()`, `radial-gradient()`
//! and `conic-gradient()`, as arbitrary values of Tailwind's utilities use
//! them: `bg-linear-[25deg,red_5%,yellow_60%]`.

use super::{
    GradientFunction, GradientImage, GradientShape, LinearDirection, MAX_GRADIENT_STOPS,
    RadialExtent, RadialSize, SpecifiedStop, StopColor,
};
use crate::style::color::{ColorError, ColorSpace, HueMethod, Interpolation, parse_color};
use crate::style::units::{Length, UnitContext, split_number};
use crate::style::utilities::parse_length;
use crate::style::values::{split_top_level, split_whitespace_top_level, truncated};

/// Why a gradient could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GradientError {
    Invalid(String),
    /// Valid CSS that RentnerPDF does not support.
    Unsupported(String),
}

type Parsed<T> = Result<T, GradientError>;

const CENTER: [Length; 2] = [Length::percent(50.0), Length::percent(50.0)];

fn invalid<T>(text: &str, what: &str) -> Parsed<T> {
    Err(GradientError::Invalid(format!(
        "`{}` is not {what}",
        truncated(text)
    )))
}

/// Whether a color uses the syntax from before CSS Color 4: hex, `rgb()`,
/// `hsl()` or a name.
pub(super) fn is_legacy_color(text: &str) -> bool {
    let text = text.trim_start();
    match text.split_once('(') {
        Some((name, _)) => ["rgb", "rgba", "hsl", "hsla"]
            .iter()
            .any(|legacy| name.eq_ignore_ascii_case(legacy)),
        None => !text.eq_ignore_ascii_case("currentcolor"),
    }
}

/// Parses `[<shape and position>,] [<stop>, …]`; both parts are optional.
pub(crate) fn parse_gradient(
    text: &str,
    function: GradientFunction,
    units: &UnitContext,
) -> Parsed<GradientImage> {
    let mut image = GradientImage {
        shape: function.initial_shape(),
        interpolation: None,
        stops: Box::default(),
    };
    let parts = split_top_level(text, ',');
    let mut parts = parts.iter().map(|part| part.trim()).peekable();
    if let Some(first) = parts.next_if(|first| !starts_with_color(first)) {
        (image.shape, image.interpolation) = parse_prelude(first, function, units)?;
    }
    let mut stops = Vec::new();
    for part in parts {
        parse_stop(part, function, units, &mut stops)?;
        if stops.len() > MAX_GRADIENT_STOPS {
            return Err(GradientError::Unsupported(format!(
                "a gradient can have at most {MAX_GRADIENT_STOPS} stops"
            )));
        }
    }
    image.stops = stops.into();
    Ok(image)
}

/// Parses `in <space> [<method> hue]`.
pub(crate) fn parse_interpolation(text: &str) -> Parsed<Interpolation> {
    let words = split_whitespace_top_level(text);
    match take_interpolation(&words)? {
        Some((interpolation, [])) => Ok(interpolation),
        _ => invalid(text, "a color interpolation such as `in oklch`"),
    }
}

/// The modifier of `bg-linear-to-r/oklch` or `bg-linear-to-r/longer`.
pub(crate) fn parse_named_interpolation(name: &str) -> Parsed<Interpolation> {
    match parse_hue_method(name) {
        Some(hue) => Ok(Interpolation {
            space: ColorSpace::Oklch,
            hue,
        }),
        None => parse_space(name).map(Interpolation::new),
    }
}

impl GradientFunction {
    /// The shape without a prelude: from top to bottom, the ellipse through
    /// the corners, or the circle that starts at the top.
    pub(crate) const fn initial_shape(self) -> GradientShape {
        match self {
            Self::Linear => GradientShape::Linear(LinearDirection::Angle(180.0)),
            Self::Radial => GradientShape::Radial {
                size: RadialSize::Extent {
                    circle: false,
                    extent: RadialExtent::FarthestCorner,
                },
                center: CENTER,
            },
            Self::Conic => GradientShape::Conic {
                from: 0.0,
                center: CENTER,
            },
        }
    }

    const fn prelude(self) -> &'static str {
        match self {
            Self::Linear => "a gradient direction such as `25deg` or `to right`",
            Self::Radial => "a radial shape such as `circle at top`",
            Self::Conic => "a conic position such as `from 45deg at center`",
        }
    }
}

fn starts_with_color(part: &str) -> bool {
    split_whitespace_top_level(part)
        .iter()
        .any(|word| !matches!(parse_color(word), Err(ColorError::Invalid(_))))
}

fn parse_prelude(
    text: &str,
    function: GradientFunction,
    units: &UnitContext,
) -> Parsed<(GradientShape, Option<Interpolation>)> {
    let words = split_whitespace_top_level(text);
    // `in <space>` comes before or after the rest.
    let start = words
        .iter()
        .position(|word| word.eq_ignore_ascii_case("in"))
        .unwrap_or(words.len());
    let (before, rest) = words.split_at(start);
    let (interpolation, after) = match take_interpolation(rest)? {
        Some((interpolation, after)) => (Some(interpolation), after),
        None => (None, rest),
    };
    let words = match (before, after) {
        (words, []) | ([], words) => words,
        _ => return invalid(text, function.prelude()),
    };
    let shape = match function {
        _ if words.is_empty() && interpolation.is_some() => Some(function.initial_shape()),
        GradientFunction::Linear => linear(words),
        GradientFunction::Radial => radial(words, units),
        GradientFunction::Conic => conic(words, units),
    };
    match shape {
        Some(shape) => Ok((shape, interpolation)),
        None => invalid(text, function.prelude()),
    }
}

/// Splits `in <space> [<method> hue]` off the start of `words`.
fn take_interpolation<'a, 'b>(
    words: &'a [&'b str],
) -> Parsed<Option<(Interpolation, &'a [&'b str])>> {
    let [first, name, rest @ ..] = words else {
        return Ok(None);
    };
    if !first.eq_ignore_ascii_case("in") {
        return Ok(None);
    }
    let mut interpolation = Interpolation::new(parse_space(name)?);
    let [method, hue, after @ ..] = rest else {
        return Ok(Some((interpolation, rest)));
    };
    if !hue.eq_ignore_ascii_case("hue") {
        return Ok(Some((interpolation, rest)));
    }
    let Some(method) = parse_hue_method(method) else {
        return invalid(method, "a hue interpolation such as `longer`");
    };
    if !matches!(interpolation.space, ColorSpace::Hsl | ColorSpace::Oklch) {
        return invalid(name, "a color space with a hue");
    }
    interpolation.hue = method;
    Ok(Some((interpolation, after)))
}

fn parse_hue_method(name: &str) -> Option<HueMethod> {
    Some(match name.to_ascii_lowercase().as_str() {
        "shorter" => HueMethod::Shorter,
        "longer" => HueMethod::Longer,
        "increasing" => HueMethod::Increasing,
        "decreasing" => HueMethod::Decreasing,
        _ => return None,
    })
}

fn parse_space(name: &str) -> Parsed<ColorSpace> {
    match name.to_ascii_lowercase().as_str() {
        "srgb" => Ok(ColorSpace::Srgb),
        "srgb-linear" => Ok(ColorSpace::SrgbLinear),
        "hsl" => Ok(ColorSpace::Hsl),
        "oklab" => Ok(ColorSpace::Oklab),
        "oklch" => Ok(ColorSpace::Oklch),
        space @ ("lab" | "lch" | "hwb" | "xyz" | "xyz-d50" | "xyz-d65" | "display-p3"
        | "display-p3-linear" | "a98-rgb" | "prophoto-rgb" | "rec2020") => {
            Err(GradientError::Unsupported(format!(
                "gradients in {space} are not supported; use oklab, oklch, hsl, srgb or srgb-linear"
            )))
        }
        _ => invalid(name, "a color space"),
    }
}

/// An angle in degrees; `0` needs no unit.
fn parse_angle(text: &str) -> Option<f32> {
    let (value, unit) = split_number(text.trim())?;
    let degrees = match unit.to_ascii_lowercase().as_str() {
        "" if value == 0.0 => 0.0,
        "deg" => value,
        "grad" => value * 0.9,
        "turn" => value * 360.0,
        "rad" => value.to_degrees(),
        _ => return None,
    };
    degrees.is_finite().then_some(degrees)
}

/// A side as its direction on the horizontal (`true`) or vertical axis.
fn parse_side(word: &str) -> Option<(bool, i8)> {
    Some(match word.to_ascii_lowercase().as_str() {
        "left" => (true, -1),
        "right" => (true, 1),
        "top" => (false, -1),
        "bottom" => (false, 1),
        _ => return None,
    })
}

fn linear(words: &[&str]) -> Option<GradientShape> {
    let direction = match words {
        [angle] => LinearDirection::Angle(parse_angle(angle)?),
        [to, sides @ ..] if to.eq_ignore_ascii_case("to") && sides.len() <= 2 => {
            let (mut x, mut y) = (0, 0);
            for side in sides {
                let (is_horizontal, direction) = parse_side(side)?;
                let axis = if is_horizontal { &mut x } else { &mut y };
                if *axis != 0 {
                    return None;
                }
                *axis = direction;
            }
            if (x, y) == (0, 0) {
                return None;
            }
            LinearDirection::Towards { x, y }
        }
        _ => return None,
    };
    Some(GradientShape::Linear(direction))
}

/// Splits `… at <position>`; without one, the center is meant.
fn split_position<'a, 'b>(
    words: &'a [&'b str],
    units: &UnitContext,
) -> Option<(&'a [&'b str], [Length; 2])> {
    let Some(at) = words
        .iter()
        .position(|word| word.eq_ignore_ascii_case("at"))
    else {
        return Some((words, CENTER));
    };
    let (before, after) = words.split_at(at);
    Some((before, parse_position(after.get(1..)?, units)?))
}

/// One value of a position and the axis a side limits it to (`true` for x).
struct Offset {
    length: Length,
    horizontal: Option<bool>,
    is_keyword: bool,
}

fn parse_offset(word: &str, units: &UnitContext) -> Option<Offset> {
    if word.eq_ignore_ascii_case("center") {
        return Some(Offset {
            length: Length::percent(50.0),
            horizontal: None,
            is_keyword: true,
        });
    }
    if let Some((horizontal, side)) = parse_side(word) {
        return Some(Offset {
            length: Length::percent(if side < 0 { 0.0 } else { 100.0 }),
            horizontal: Some(horizontal),
            is_keyword: true,
        });
    }
    Some(Offset {
        length: parse_length(word, units)?,
        horizontal: None,
        is_keyword: false,
    })
}

/// `right 10mm`: the axis and the distance from its start.
fn parse_edge_offset(side: &str, distance: &str, units: &UnitContext) -> Option<(bool, Length)> {
    let (horizontal, direction) = parse_side(side)?;
    let distance = parse_length(distance, units)?;
    let length = if direction < 0 {
        distance
    } else {
        Length::percent(100.0) + distance.scale(-1.0)
    };
    Some((horizontal, length))
}

/// A CSS `<position>` of one, two or four values.
fn parse_position(words: &[&str], units: &UnitContext) -> Option<[Length; 2]> {
    match words {
        [word] => {
            let offset = parse_offset(word, units)?;
            Some(if offset.horizontal == Some(false) {
                [Length::percent(50.0), offset.length]
            } else {
                [offset.length, Length::percent(50.0)]
            })
        }
        [first, second] => {
            let (first, second) = (parse_offset(first, units)?, parse_offset(second, units)?);
            if first.horizontal != Some(false) && second.horizontal != Some(true) {
                return Some([first.length, second.length]);
            }
            // Only keywords may change places: `top left`.
            let is_swapped = first.is_keyword
                && second.is_keyword
                && first.horizontal != Some(true)
                && second.horizontal != Some(false);
            is_swapped.then_some([second.length, first.length])
        }
        [first_side, first, second_side, second] => {
            let first = parse_edge_offset(first_side, first, units)?;
            let second = parse_edge_offset(second_side, second, units)?;
            match (first, second) {
                ((true, x), (false, y)) | ((false, y), (true, x)) => Some([x, y]),
                _ => None,
            }
        }
        _ => None,
    }
}

fn radial(words: &[&str], units: &UnitContext) -> Option<GradientShape> {
    let (words, center) = split_position(words, units)?;
    let mut circle = None;
    let mut extent = None;
    let mut radii = Vec::new();
    for word in words {
        let (shape, reach) = match word.to_ascii_lowercase().as_str() {
            "circle" => (Some(true), None),
            "ellipse" => (Some(false), None),
            "closest-side" => (None, Some(RadialExtent::ClosestSide)),
            "farthest-side" => (None, Some(RadialExtent::FarthestSide)),
            "closest-corner" => (None, Some(RadialExtent::ClosestCorner)),
            "farthest-corner" => (None, Some(RadialExtent::FarthestCorner)),
            _ => {
                radii.push(parse_length(word, units).filter(|length| !length.is_negative())?);
                continue;
            }
        };
        if (shape.is_some() && circle.is_some()) || (reach.is_some() && extent.is_some()) {
            return None;
        }
        circle = shape.or(circle);
        extent = reach.or(extent);
    }
    let size = match (radii.as_slice(), extent) {
        ([], extent) => RadialSize::Extent {
            circle: circle == Some(true),
            extent: extent.unwrap_or(RadialExtent::FarthestCorner),
        },
        // A circle has no percentages: a box has two sizes.
        ([radius], None) if circle != Some(false) && radius.percent == 0.0 => {
            RadialSize::Circle(*radius)
        }
        ([x, y], None) if circle != Some(true) => RadialSize::Ellipse([*x, *y]),
        _ => return None,
    };
    Some(GradientShape::Radial { size, center })
}

fn conic(words: &[&str], units: &UnitContext) -> Option<GradientShape> {
    let (words, center) = split_position(words, units)?;
    let from = match words {
        [] => 0.0,
        [from, angle] if from.eq_ignore_ascii_case("from") => parse_angle(angle)?,
        _ => return None,
    };
    Some(GradientShape::Conic { from, center })
}

/// Parses `<color> [<position> [<position>]]`, positions also first. Two
/// positions are two stops of the color.
fn parse_stop(
    text: &str,
    function: GradientFunction,
    units: &UnitContext,
    stops: &mut Vec<SpecifiedStop>,
) -> Parsed<()> {
    let what = "a gradient stop such as `red 25%`";
    let mut color = None;
    let mut positions = Vec::new();
    for word in split_whitespace_top_level(text) {
        if let Some(position) = parse_stop_position(word, function, units) {
            positions.push(position);
            continue;
        }
        let parsed = match parse_color(word) {
            Ok(parsed) if color.is_none() => parsed,
            Err(ColorError::Unsupported(message)) => {
                return Err(GradientError::Unsupported(message));
            }
            Ok(_) | Err(ColorError::Invalid(_)) => return invalid(text, what),
        };
        color = Some(StopColor::new(parsed, word));
    }
    match (color, positions.as_slice()) {
        (Some(color), []) => stops.push(SpecifiedStop {
            color,
            position: None,
        }),
        (Some(color), [_] | [_, _]) => {
            stops.extend(positions.into_iter().map(|position| SpecifiedStop {
                color,
                position: Some(position),
            }));
        }
        (None, [_]) => {
            return Err(GradientError::Unsupported(
                "color hints between gradient stops are not supported".into(),
            ));
        }
        _ => return invalid(text, what),
    }
    Ok(())
}

fn parse_stop_position(
    word: &str,
    function: GradientFunction,
    units: &UnitContext,
) -> Option<Length> {
    if function == GradientFunction::Conic {
        return match parse_angle(word) {
            Some(degrees) => Some(Length::percent(degrees / 360.0 * 100.0)),
            None => parse_length(word, units).filter(|length| length.pt == 0.0 && length.em == 0.0),
        };
    }
    parse_length(word, units)
}
