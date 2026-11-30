//! Utility registry: static utilities by exact name, functional utilities by root.

mod table;
mod value;

use std::collections::HashMap;

use crate::candidate::{Modifier, ValueSpec, split_bracket_value, split_modifier};
use crate::limits::Limits;
use crate::style::Decl;
use crate::theme::Theme;

pub(crate) use table::{Emit, FUNCTIONAL, Functional, STATIC, UNSUPPORTED, Unsupported};
pub(crate) use value::UtilityError;

/// Lookup tables built once per engine from the const arrays in `table.rs`.
#[derive(Debug)]
pub(crate) struct Registry {
    statics: HashMap<&'static str, &'static [Decl]>,
    functionals: HashMap<&'static str, Functional>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            statics: STATIC
                .iter()
                .map(|entry| (entry.name, entry.decls))
                .collect(),
            functionals: FUNCTIONAL
                .iter()
                .map(|entry| (entry.root, *entry))
                .collect(),
        }
    }
}

impl Registry {
    pub(crate) fn functional(&self, root: &str) -> Option<&Functional> {
        self.functionals.get(root)
    }

    pub(crate) fn is_static(&self, name: &str) -> bool {
        self.statics.contains_key(name)
    }

    /// Resolves a utility name (without variants, `!` and `-`) to declarations.
    pub(crate) fn resolve(
        &self,
        name: &str,
        negative: bool,
        theme: &Theme,
        limits: &Limits,
    ) -> Result<Vec<Decl>, UtilityError> {
        if !negative && let Some(decls) = self.statics.get(name) {
            return Ok(decls.to_vec());
        }
        let (name, modifier) = split_modifier(name);
        if let Some((root, value)) = split_bracket_value(name) {
            return match self.functionals.get(root) {
                Some(functional) => {
                    self.apply(functional, &value, &modifier, negative, theme, limits)
                }
                None => Err(UtilityError::NotFound),
            };
        }
        if let Some(functional) = self.functionals.get(name) {
            return self.apply(
                functional,
                &ValueSpec::None,
                &modifier,
                negative,
                theme,
                limits,
            );
        }
        // Longest root first, like Tailwind: `border-x-2` before `border` + `x-2`.
        let mut first_error = None;
        for (index, _) in name.rmatch_indices('-') {
            let (Some(root), Some(value)) = (name.get(..index), name.get(index + 1..)) else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            let Some(functional) = self.functionals.get(root) else {
                continue;
            };
            match self.apply(
                functional,
                &ValueSpec::Named(value),
                &modifier,
                negative,
                theme,
                limits,
            ) {
                Ok(decls) => return Ok(decls),
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        Err(first_error.unwrap_or(UtilityError::NotFound))
    }

    fn apply(
        &self,
        functional: &Functional,
        value: &ValueSpec<'_>,
        modifier: &Modifier<'_>,
        negative: bool,
        theme: &Theme,
        limits: &Limits,
    ) -> Result<Vec<Decl>, UtilityError> {
        if negative && !functional.negative {
            return Err(UtilityError::InvalidValue(format!(
                "`{}` does not accept negative values",
                functional.root
            )));
        }
        value::resolve(&value::Request {
            emit: functional.emit,
            value,
            modifier,
            negative,
            theme,
            limits,
        })
    }
}

/// The first unsupported-utility entry whose prefix matches.
pub(crate) fn unsupported(name: &str) -> Option<&'static Unsupported> {
    UNSUPPORTED
        .iter()
        .find(|entry| name.starts_with(entry.prefix))
}
