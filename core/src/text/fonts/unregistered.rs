//! Font families that a document asks for and no registered font has. Text
//! falls back to the default family, which nobody would notice without a
//! warning.

use std::fmt::Write as _;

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
        // Faces with a weight in their name have two families.
        let name = |family: &Family| {
            let names = family.faces.iter().filter_map(|&id| {
                let face = self.face(id)?;
                [Some(face.info.family()), face.own_family.as_deref()]
                    .into_iter()
                    .flatten()
                    .find(|name| name.eq_ignore_ascii_case(&family.key))
            });
            names.into_iter().next()
        };
        let mut registered = String::new();
        for family in self.visible_families() {
            let separator = if registered.is_empty() { "" } else { ", " };
            let _ = write!(
                registered,
                "{separator}`{}` ({})",
                name(family).unwrap_or_default(),
                self.weights(family)
            );
        }
        let used = self.default_family().and_then(name).unwrap_or_default();
        let own_names = self
            .faces
            .iter()
            .filter_map(|face| face.own_family.as_deref());
        let names = self.visible_families().filter_map(name).chain(own_names);
        let suggestion = closest(family, names).map(str::to_owned);
        Warning::new(
            WarningCode::UnregisteredFont,
            format!(
                "no font of the family `{family}` is registered, so the text uses `{used}`; registered families: {registered}"
            ),
        )
        .with_suggestion(suggestion)
    }

    /// The weights of a family in ascending order: `400, 700`, and `300–800`
    /// for a variable font.
    fn weights(&self, family: &Family) -> String {
        let mut weights: Vec<(u16, u16)> = self
            .family_faces(family)
            .iter()
            .filter_map(|&id| {
                let (min, max) = self.face(id)?.capabilities.weight;
                Some((min.round() as u16, max.round() as u16))
            })
            .collect();
        weights.sort_unstable();
        weights.dedup();
        let weights: Vec<String> = weights
            .into_iter()
            .map(|(min, max)| {
                if min == max {
                    min.to_string()
                } else {
                    format!("{min}–{max}")
                }
            })
            .collect();
        weights.join(", ")
    }
}
