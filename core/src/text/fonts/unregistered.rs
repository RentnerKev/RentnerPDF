//! Font families that a document asks for and no registered font has. Text
//! falls back to the default family, which nobody would notice without a
//! warning.

use super::{Family, FontRegistry};
use crate::style::closest;
use crate::warning::{Warning, WarningCode};

/// The names web pages use for the sans-serif font of the system. The default
/// family stands for it, so a list that starts with one of them, such as
/// Tailwind's `--font-sans`, asks for nothing that is missing.
const SANS_SERIF: [&str; 5] = [
    "sans-serif",
    "ui-sans-serif",
    "system-ui",
    "-apple-system",
    "BlinkMacSystemFont",
];

/// Names that mean the same to a reader of the warning.
const ALIASES: [(&str, &str); 2] = [("ui-serif", "serif"), ("ui-monospace", "monospace")];

impl FontRegistry {
    /// The family that the `font-family` list asks for first, if no family of
    /// the list is registered.
    pub(crate) fn unregistered_family<'a>(&self, families: &'a [String]) -> Option<&'a str> {
        let first = families.first()?.trim();
        let missing = !SANS_SERIF
            .iter()
            .any(|name| name.eq_ignore_ascii_case(first))
            && !families
                .iter()
                .any(|name| self.family(name.trim()).is_some());
        missing.then(|| {
            ALIASES
                .iter()
                .find(|(alias, _)| alias.eq_ignore_ascii_case(first))
                .map_or(first, |(_, name)| name)
        })
    }

    /// The warning for a family from [`Self::unregistered_family`].
    pub(crate) fn unregistered_warning(&self, family: &str) -> Warning {
        let name = |family: &Family| {
            let face = self.face(*family.faces.first()?)?;
            Some(face.info.family())
        };
        let registered: Vec<&str> = self.visible_families().filter_map(name).collect();
        let used = self.default_family().and_then(name).unwrap_or_default();
        let suggestion = closest(family, registered.iter().copied()).map(str::to_owned);
        Warning::new(
            WarningCode::UnregisteredFont,
            format!(
                "no font of the family `{family}` is registered, so the text uses `{used}`; registered families: `{}`",
                registered.join("`, `")
            ),
        )
        .with_suggestion(suggestion)
    }
}
