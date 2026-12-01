//! Raw theme variables before typing, layered in the documented override
//! order (D-22): built-in `@theme` → paper tokens → app `@theme` → app
//! `:root` → app scopes → JS overrides.

use std::collections::HashMap;

use super::css::{ThemeCss, ThemeOp};

/// Where a variable's value came from, for warning paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    BuiltIn,
    /// Index into [`ThemeOptions::stylesheets`](super::ThemeOptions::stylesheets).
    Stylesheet(usize),
    /// [`ThemeOptions::variables`](super::ThemeOptions::variables).
    Variables,
}

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) value: String,
    pub(crate) origin: Origin,
}

#[derive(Debug, Clone)]
struct ThemeEntry {
    entry: Entry,
    /// Set by `@theme default`: a later non-default declaration replaces it,
    /// a later default declaration does not replace a non-default one.
    default: bool,
}

/// Namespaces that a reset of the key namespace leaves alone, as in
/// Tailwind's theme (`--font-*: initial` keeps `--font-weight-*`).
const IGNORED_ON_RESET: &[(&str, &[&str])] = &[
    ("--font", &["--font-weight", "--font-size"]),
    ("--inset", &["--inset-shadow", "--inset-ring"]),
    (
        "--text",
        &[
            "--text-color",
            "--text-decoration-color",
            "--text-decoration-thickness",
            "--text-indent",
            "--text-shadow",
            "--text-underline-offset",
        ],
    ),
    (
        "--grid-column",
        &["--grid-column-start", "--grid-column-end"],
    ),
    ("--grid-row", &["--grid-row-start", "--grid-row-end"]),
];

/// The layers of raw variables.
#[derive(Debug, Clone, Default)]
pub(crate) struct ThemeSource {
    /// `@theme` variables, which define utilities (`--color-brand` → `bg-brand`).
    theme: HashMap<String, ThemeEntry>,
    /// Built-in `:root` tokens: the paper values for `--rentner-*`.
    paper: HashMap<String, Entry>,
    root: HashMap<String, Entry>,
    scope: HashMap<String, Entry>,
    overrides: HashMap<String, Entry>,
}

impl ThemeSource {
    /// Applies a stylesheet: `@theme` declarations in order, then its tokens.
    /// Built-in `:root` tokens go to the paper layer below app CSS.
    pub(crate) fn apply_css(&mut self, css: ThemeCss, origin: Origin) {
        for op in css.theme {
            match op {
                ThemeOp::Set {
                    name,
                    value,
                    default,
                } => self.set_theme(name, value, default, origin),
                ThemeOp::Remove { name, default } => {
                    if !(default
                        && self
                            .theme
                            .get(&name)
                            .is_some_and(|existing| !existing.default))
                    {
                        self.theme.remove(&name);
                    }
                }
                ThemeOp::Reset { namespace } => self.reset(namespace.as_deref()),
            }
        }
        let root = if origin == Origin::BuiltIn {
            &mut self.paper
        } else {
            &mut self.root
        };
        for (name, value) in css.root {
            root.insert(name, Entry { value, origin });
        }
        for (name, value) in css.scope {
            self.scope.insert(name, Entry { value, origin });
        }
    }

    /// Applies one JS override: like a declaration in a final `@theme`
    /// block whose values also beat every token layer.
    pub(crate) fn apply_variable(&mut self, name: &str, value: &str) {
        let initial = value.trim().eq_ignore_ascii_case("initial");
        if name == "--*" || name.ends_with("-*") {
            if initial {
                self.reset(name.strip_suffix("-*"));
            }
            return;
        }
        if initial {
            self.theme.remove(name);
            self.overrides.remove(name);
            for layer in [&mut self.paper, &mut self.root, &mut self.scope] {
                layer.remove(name);
            }
            return;
        }
        self.set_theme(
            name.to_owned(),
            value.trim().to_owned(),
            false,
            Origin::Variables,
        );
        self.overrides.insert(
            name.to_owned(),
            Entry {
                value: value.trim().to_owned(),
                origin: Origin::Variables,
            },
        );
    }

    fn set_theme(&mut self, name: String, value: String, default: bool, origin: Origin) {
        if default
            && self
                .theme
                .get(&name)
                .is_some_and(|existing| !existing.default)
        {
            return;
        }
        self.theme.insert(
            name,
            ThemeEntry {
                entry: Entry { value, origin },
                default,
            },
        );
    }

    /// `--namespace-*: initial` (`Some("--namespace")`) or `--*: initial` (`None`).
    fn reset(&mut self, namespace: Option<&str>) {
        let Some(namespace) = namespace else {
            self.theme.clear();
            return;
        };
        let ignored = IGNORED_ON_RESET
            .iter()
            .find(|(key, _)| *key == namespace)
            .map_or(&[][..], |(_, ignored)| *ignored);
        self.theme.retain(|name, _| {
            !name.starts_with(namespace) || ignored.iter().any(|kept| name.starts_with(kept))
        });
    }

    /// The effective raw value: JS overrides, then scope, `:root`, `@theme`
    /// and paper tokens.
    pub(crate) fn lookup(&self, name: &str) -> Option<&Entry> {
        self.overrides
            .get(name)
            .or_else(|| self.scope.get(name))
            .or_else(|| self.root.get(name))
            .or_else(|| self.theme.get(name).map(|theme| &theme.entry))
            .or_else(|| self.paper.get(name))
    }

    /// Every defined variable name, without duplicates.
    pub(crate) fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .theme
            .keys()
            .chain(self.paper.keys())
            .chain(self.root.keys())
            .chain(self.scope.keys())
            .chain(self.overrides.keys())
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The `@theme` variable names, sorted; only they define utilities.
    pub(crate) fn theme_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.theme.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}
