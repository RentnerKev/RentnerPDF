//! Grid templates, spans and lines.

use super::length::{is_bare_number, parse_length};
use super::number::{integer, signed_integer};
use super::{Request, UtilityError, invalid};
use crate::style::candidate::ValueSpec;
use crate::style::decl::{GridLine, GridTemplate, Track, TrackBreadth};
use crate::style::units::{Length, Unit, UnitContext, parse_dimension};
use crate::style::values::{function_arguments, split_top_level, split_whitespace_top_level};

/// Grid tracks after `repeat()` expansion.
pub(crate) const MAX_GRID_TRACKS: usize = 1_000;

fn positive_integer(text: &str) -> Option<u32> {
    text.parse::<u32>().ok().filter(|value| *value > 0)
}

pub(super) fn grid_template(request: &Request<'_, '_>) -> Result<GridTemplate, UtilityError> {
    match request.value {
        ValueSpec::Named("none") => Ok(GridTemplate::None),
        ValueSpec::Named("subgrid") => {
            Err(UtilityError::Unsupported("subgrid is not supported".into()))
        }
        ValueSpec::Named(count) => {
            let Some(count) = positive_integer(count)
                .filter(|count| (*count as usize) <= MAX_GRID_TRACKS)
                .filter(|_| is_bare_number(count))
            else {
                return invalid(format!("`{count}` is not a track count"));
            };
            let track = Track::MinMax(TrackBreadth::Length(Length::ZERO), TrackBreadth::Fr(1.0));
            Ok(GridTemplate::Tracks((0..count).map(|_| track).collect()))
        }
        ValueSpec::None => invalid("a value is required"),
        _ => {
            let raw = request.raw()?.unwrap_or_default();
            let tracks = parse_track_list(&raw, request.theme.units()).ok_or_else(|| {
                UtilityError::InvalidValue(format!("`{raw}` is not a track list"))
            })?;
            Ok(GridTemplate::Tracks(tracks.into()))
        }
    }
}

/// Parses a grid track list such as `30mm 1fr auto` or `repeat(3, minmax(0, 1fr))`;
/// `None` for invalid lists and lists over [`MAX_GRID_TRACKS`].
pub(crate) fn parse_track_list(text: &str, units: &UnitContext) -> Option<Vec<Track>> {
    let mut tracks = Vec::new();
    for part in split_whitespace_top_level(text) {
        if let Some(arguments) = function_arguments(part, "repeat") {
            let (count, inner) = arguments.split_once(',')?;
            let count = positive_integer(count.trim())?;
            let mut repeated = Vec::new();
            for track in split_whitespace_top_level(inner) {
                repeated.push(parse_track(track, units)?);
                if repeated.len() > MAX_GRID_TRACKS {
                    return None;
                }
            }
            if repeated.is_empty()
                || count as usize > MAX_GRID_TRACKS.saturating_sub(tracks.len()) / repeated.len()
            {
                return None;
            }
            for _ in 0..count {
                tracks.extend_from_slice(&repeated);
            }
            continue;
        }
        tracks.push(parse_track(part, units)?);
        if tracks.len() > MAX_GRID_TRACKS {
            return None;
        }
    }
    (!tracks.is_empty()).then_some(tracks)
}

fn parse_track(text: &str, units: &UnitContext) -> Option<Track> {
    if let Some(arguments) = function_arguments(text, "minmax") {
        let parts = split_top_level(arguments, ',');
        let [min, max] = parts.as_slice() else {
            return None;
        };
        return Some(Track::MinMax(
            parse_breadth(min.trim(), units)?,
            parse_breadth(max.trim(), units)?,
        ));
    }
    parse_breadth(text, units).map(Track::Breadth)
}

fn parse_breadth(text: &str, units: &UnitContext) -> Option<TrackBreadth> {
    match text {
        "auto" => return Some(TrackBreadth::Auto),
        "min-content" => return Some(TrackBreadth::MinContent),
        "max-content" => return Some(TrackBreadth::MaxContent),
        _ => {}
    }
    if let Some(dimension) = parse_dimension(text)
        && dimension.unit == Unit::Fr
    {
        return (dimension.value >= 0.0).then_some(TrackBreadth::Fr(dimension.value));
    }
    parse_length(text, units).map(TrackBreadth::Length)
}

pub(super) fn span(request: &Request<'_, '_>) -> Result<(GridLine, GridLine), UtilityError> {
    if *request.value == ValueSpec::Named("full") {
        return Ok((GridLine::Line(1), GridLine::Line(-1)));
    }
    let count = integer(request)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|count| *count > 0)
        .map_or_else(|| invalid("span must be a positive integer"), Ok)?;
    Ok((GridLine::Span(count), GridLine::Span(count)))
}

pub(super) fn grid_line(request: &Request<'_, '_>) -> Result<GridLine, UtilityError> {
    if *request.value == ValueSpec::Named("auto") {
        return Ok(GridLine::Auto);
    }
    let line = signed_integer(request, "grid line")?;
    i16::try_from(line)
        .ok()
        .filter(|line| *line != 0)
        .map_or_else(
            || invalid("grid line out of range"),
            |line| Ok(GridLine::Line(line)),
        )
}
