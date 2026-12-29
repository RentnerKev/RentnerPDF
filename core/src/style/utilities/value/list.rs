//! The markers of list items.

use super::{Request, UtilityError, invalid};
use crate::style::candidate::ValueSpec;
use crate::style::list::{LIST_STYLE_TYPES, ListStyleType};

/// A key of `--list-style-type-*` or an arbitrary value.
pub(super) fn list_style_type(request: &Request<'_, '_>) -> Result<ListStyleType, UtilityError> {
    let raw = match request.value {
        ValueSpec::None => return invalid("a value is required"),
        ValueSpec::Named(name) => {
            let key = format!("--list-style-type-{name}");
            match request.theme.var(&key) {
                Some(_) => super::variable(request.theme, &key)?,
                None if ListStyleType::parse(name).is_some() => {
                    return invalid(format!(
                        "Tailwind CSS has no class with this name; use `list-[{name}]`"
                    ));
                }
                None => {
                    return invalid(format!("`{name}` is not a marker; use {LIST_STYLE_TYPES}"));
                }
            }
        }
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => {
            request.raw()?.unwrap_or_default()
        }
    };
    ListStyleType::parse(&raw).map_or_else(
        || invalid(format!("`{raw}` is not a marker; use {LIST_STYLE_TYPES}")),
        Ok,
    )
}
