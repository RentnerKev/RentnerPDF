//! The columns that the content of a box flows in.

use super::length::{is_bare_number, parse_length};
use super::{Request, UtilityError, invalid};
use crate::style::candidate::ValueSpec;
use crate::style::decl::Columns;
use crate::style::units::UnitContext;
use crate::style::values::split_whitespace_top_level;

const MAX_COLUMNS: u16 = 1_000;

/// A number of columns, a width from the container scale, `auto` or an
/// arbitrary value.
pub(super) fn columns(request: &Request<'_, '_>) -> Result<Columns, UtilityError> {
    match request.value {
        ValueSpec::None => invalid("a value is required"),
        ValueSpec::Named("auto") => Ok(Columns::default()),
        ValueSpec::Named(name) => {
            if let Some(width) = request.theme.container(name) {
                return Ok(Columns {
                    count: None,
                    width: Some(width),
                });
            }
            match column_count(name).filter(|_| is_bare_number(name)) {
                Some(count) => Ok(Columns {
                    count: Some(count),
                    width: None,
                }),
                None => invalid(format!("`{name}` is not a number or width of columns")),
            }
        }
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => {
            let raw = request.raw()?.unwrap_or_default();
            parse_columns(&raw, request.theme.units()).map_or_else(
                || invalid(format!("`{raw}` is not a number or width of columns")),
                Ok,
            )
        }
    }
}

fn column_count(text: &str) -> Option<u16> {
    text.parse()
        .ok()
        .filter(|count| (1..=MAX_COLUMNS).contains(count))
}

/// CSS `columns`: a width and a number in any order, each at most once.
fn parse_columns(text: &str, units: &UnitContext) -> Option<Columns> {
    let mut columns = Columns::default();
    let mut parts = 0;
    for part in split_whitespace_top_level(text) {
        parts += 1;
        if part.eq_ignore_ascii_case("auto") {
            continue;
        }
        if let Some(count) = column_count(part) {
            if columns.count.replace(count).is_some() {
                return None;
            }
            continue;
        }
        // Only a length: CSS has no percentages and no negative widths here.
        let width = parse_length(part, units)
            .filter(|width| width.percent == 0.0 && width.pt >= 0.0 && width.em >= 0.0)?;
        if columns.width.replace(width).is_some() {
            return None;
        }
    }
    (parts == 1 || parts == 2).then_some(columns)
}
