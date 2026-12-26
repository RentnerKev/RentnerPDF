//! The syntax of `box-shadow` (CSS Backgrounds 3).

use super::{MAX_SHADOWS, SpecifiedShadow};
use crate::style::color::{Color, ColorError, parse_color};
use crate::style::units::{Length, UnitContext};
use crate::style::utilities::{UtilityError, parse_length};
use crate::style::values::{split_top_level, split_whitespace_top_level};

/// Shadows separated by commas, the topmost first.
pub(crate) fn parse_shadows(
    text: &str,
    units: &UnitContext,
) -> Result<Vec<SpecifiedShadow>, UtilityError> {
    let shadows = split_top_level(text, ',');
    if shadows.len() > MAX_SHADOWS {
        return Err(UtilityError::InvalidValue(format!(
            "a box can have at most {MAX_SHADOWS} shadows"
        )));
    }
    shadows
        .into_iter()
        .map(|shadow| parse_shadow(shadow.trim(), units))
        .collect()
}

/// `inset? && <length>{2,4} && <color>?` in any order.
fn parse_shadow(text: &str, units: &UnitContext) -> Result<SpecifiedShadow, UtilityError> {
    let invalid =
        || UtilityError::InvalidValue(format!("`{text}` is not a shadow such as `0 2px 8px #000`"));
    let mut inset = false;
    let mut color = None;
    let mut lengths: Vec<Length> = Vec::with_capacity(4);
    // Nothing may stand between two lengths.
    let mut has_all_lengths = false;
    for word in split_whitespace_top_level(text) {
        if let Some(length) = parse_length(word, units) {
            if has_all_lengths || lengths.len() == 4 || length.percent != 0.0 {
                return Err(invalid());
            }
            lengths.push(length);
            continue;
        }
        has_all_lengths = !lengths.is_empty();
        if word.eq_ignore_ascii_case("inset") && !inset {
            inset = true;
            continue;
        }
        let parsed = match parse_color(word) {
            Ok(parsed) => parsed,
            Err(ColorError::Unsupported(message)) => {
                return Err(UtilityError::Unsupported(message));
            }
            Err(ColorError::Invalid(_)) => return Err(invalid()),
        };
        if color.replace(parsed).is_some() {
            return Err(invalid());
        }
    }
    let mut lengths = lengths.into_iter();
    let (Some(x), Some(y)) = (lengths.next(), lengths.next()) else {
        return Err(invalid());
    };
    let blur = lengths.next().unwrap_or(Length::ZERO);
    if blur.is_negative() {
        return Err(invalid());
    }
    Ok(SpecifiedShadow {
        inset,
        offset: [x, y],
        blur,
        spread: lengths.next().unwrap_or(Length::ZERO),
        color: color.unwrap_or(Color::Current { alpha: 1.0 }),
    })
}
