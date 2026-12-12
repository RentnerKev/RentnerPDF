//! Problems in an app theme and their warnings (`INVALID_THEME`).

use super::css::{CssIssue, MAX_CSS_BYTES, MAX_DECLARATIONS, MAX_NESTING};
use super::options::ThemeOptions;
use super::source::Origin;
use super::{MAX_SCOPE_BYTES, MAX_SCOPES, MAX_STYLESHEETS, MAX_VARIABLES};
use crate::warning::{Warning, WarningCode};

/// A problem found while building a theme; the embedded files have none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ThemeIssue {
    Css {
        origin: Origin,
        issue: CssIssue,
    },
    /// A variable references an undefined variable without fallback.
    UndefinedVariable {
        name: String,
        missing: String,
        origin: Origin,
    },
    /// A reference chain is cyclic or too deep.
    CyclicVariable {
        name: String,
        origin: Origin,
    },
    VariableBudget {
        name: String,
        origin: Origin,
    },
    /// A token in a known namespace has a value of the wrong type.
    InvalidToken {
        name: String,
        value: String,
        origin: Origin,
    },
    /// An unusable scope selector (empty, too long, a list or a block).
    InvalidScope {
        origin: Origin,
        scope: String,
    },
    /// A JS override whose name is not a custom property.
    InvalidVariable {
        name: String,
    },
    TooManyStylesheets,
    TooManyVariables,
    InvalidRootFontSize,
}

impl ThemeIssue {
    /// The warning for this issue, with the stylesheet's source (or its
    /// index) as path.
    pub(crate) fn warning(&self, options: &ThemeOptions) -> Warning {
        let warning = Warning::new(WarningCode::InvalidTheme, self.message());
        match self.origin() {
            Some(Origin::Stylesheet(index)) => warning.at(options
                .stylesheets
                .get(index)
                .and_then(|stylesheet| stylesheet.source.clone())
                .unwrap_or_else(|| format!("theme.stylesheets[{index}]"))),
            Some(Origin::Variables) => warning.at("theme.variables"),
            Some(Origin::BuiltIn) => warning.at("theme"),
            None if *self == Self::InvalidRootFontSize => warning.at("rootFontSize"),
            None => warning.at("theme"),
        }
    }

    fn origin(&self) -> Option<Origin> {
        match self {
            Self::Css { origin, .. }
            | Self::UndefinedVariable { origin, .. }
            | Self::CyclicVariable { origin, .. }
            | Self::VariableBudget { origin, .. }
            | Self::InvalidToken { origin, .. }
            | Self::InvalidScope { origin, .. } => Some(*origin),
            Self::InvalidVariable { .. } => Some(Origin::Variables),
            Self::TooManyStylesheets | Self::TooManyVariables | Self::InvalidRootFontSize => None,
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Css { issue, .. } => css_message(issue),
            Self::UndefinedVariable { name, missing, .. } => {
                format!("`{name}` uses `{missing}`, which is not defined and has no fallback")
            }
            Self::VariableBudget { name, .. } => {
                format!("`{name}` exceeds the CSS value size or substitution limit")
            }
            Self::CyclicVariable { name, .. } => {
                format!("`{name}` has a cyclic or too deep chain of `var()` references")
            }
            Self::InvalidToken { name, value, .. } => format!(
                "`{name}: {value}` is not a valid {} token; utilities ignore it",
                namespace_kind(name)
            ),
            Self::InvalidScope { scope, .. } => format!(
                "the scope selector `{scope}` is ignored: use up to {MAX_SCOPES} single selectors of at most {MAX_SCOPE_BYTES} bytes, such as `.rentner-pdf`"
            ),
            Self::InvalidVariable { name } => {
                format!(
                    "`{name}` is ignored: theme variables are custom properties such as `--color-brand`"
                )
            }
            Self::TooManyStylesheets => {
                format!(
                    "the theme has more than {MAX_STYLESHEETS} stylesheets; the rest are ignored"
                )
            }
            Self::TooManyVariables => {
                format!("the theme has more than {MAX_VARIABLES} variables; the rest are ignored")
            }
            Self::InvalidRootFontSize => {
                "the root font size must be a number from 1 to 1000 (px); 16 px is used".to_owned()
            }
        }
    }
}

fn css_message(issue: &CssIssue) -> String {
    match issue {
        CssIssue::UnterminatedComment => {
            "an unterminated comment hides the rest of the stylesheet".to_owned()
        }
        CssIssue::UnterminatedBlock => "a block is not closed with `}`".to_owned(),
        CssIssue::TooLarge { bytes } => format!(
            "the stylesheet has {bytes} bytes; only the first {} MiB are read",
            MAX_CSS_BYTES / (1024 * 1024)
        ),
        CssIssue::ValueTooLarge { name } => format!("`{name}` exceeds the CSS value size limit"),
        CssIssue::TooManyDeclarations => format!(
            "the stylesheet declares more than {MAX_DECLARATIONS} custom properties; the rest are ignored"
        ),
        CssIssue::NestingTooDeep => format!(
            "`@layer` and `@media` blocks nested deeper than {MAX_NESTING} levels are ignored"
        ),
        CssIssue::NestedTheme => {
            "`@theme` is only read at the top level of a stylesheet, as in Tailwind".to_owned()
        }
        CssIssue::IgnoredDeclaration { name } => format!(
            "`{name}` is ignored: only custom properties such as `--color-brand` (and namespace resets in `@theme`) are read"
        ),
        CssIssue::InvalidReset { name } => {
            format!("`{name}` resets a namespace and only accepts `initial`")
        }
    }
}

/// What a theme namespace holds, for messages.
fn namespace_kind(name: &str) -> &'static str {
    let key = name.trim_start_matches('-');
    [
        ("color", "color"),
        ("spacing", "length"),
        ("radius", "length"),
        ("container", "length"),
        ("tracking", "length"),
        ("text", "font size"),
        ("font-weight", "font weight"),
        ("leading", "line height"),
    ]
    .iter()
    .find(|(prefix, _)| key.starts_with(prefix))
    .map_or("theme", |(_, kind)| kind)
}
