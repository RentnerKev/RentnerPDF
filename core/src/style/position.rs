//! CSS angles and positions, such as `0.25turn` and `right 10mm`.

use super::units::{Length, UnitContext, split_number};
use super::utilities::parse_length;

/// An angle in degrees; `0` needs no unit.
pub(crate) fn parse_angle(text: &str) -> Option<f32> {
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
pub(super) fn parse_side(word: &str) -> Option<(bool, i8)> {
    Some(match word.to_ascii_lowercase().as_str() {
        "left" => (true, -1),
        "right" => (true, 1),
        "top" => (false, -1),
        "bottom" => (false, 1),
        _ => return None,
    })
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

/// The `background-position`: a `<position>` or three values, a side with its
/// distance and a keyword for the other axis, such as `right 5mm top`.
pub(super) fn parse_background_position(
    words: &[&str],
    units: &UnitContext,
) -> Option<[Length; 2]> {
    let [first, second, third] = words else {
        return parse_position(words, units);
    };
    let (edge, other) = if let Some(edge) = parse_edge_offset(first, second, units) {
        (edge, third)
    } else {
        (parse_edge_offset(second, third, units)?, first)
    };
    let other = parse_offset(other, units).filter(|other| other.is_keyword)?;
    let (horizontal, length) = edge;
    if other.horizontal == Some(horizontal) {
        return None;
    }
    Some(if horizontal {
        [length, other.length]
    } else {
        [other.length, length]
    })
}

/// A CSS `<position>` of one, two or four values.
pub(crate) fn parse_position(words: &[&str], units: &UnitContext) -> Option<[Length; 2]> {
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
