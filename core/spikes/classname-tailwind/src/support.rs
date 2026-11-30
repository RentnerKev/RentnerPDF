//! Support matrix generated from the parser's own tables, so documentation cannot drift.

use crate::utilities::{Emit, FUNCTIONAL, STATIC, UNSUPPORTED};
use crate::variant::{Conditions, VariantKind, classify};

/// Coverage status of one class for reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Support {
    Supported,
    Unsupported,
    NoEffect,
    IgnoredVariant,
    Unknown,
}

/// Names of all static utilities.
pub fn static_utilities() -> impl Iterator<Item = &'static str> {
    STATIC.iter().map(|entry| entry.name)
}

/// Functional roots with a description of accepted values.
pub fn functional_utilities() -> impl Iterator<Item = (&'static str, bool, &'static str)> {
    FUNCTIONAL
        .iter()
        .map(|entry| (entry.root, entry.negative, describe(entry.emit)))
}

/// Unsupported prefixes with advice; `true` marks "no effect on paper".
pub fn unsupported_prefixes() -> impl Iterator<Item = (&'static str, bool, &'static str)> {
    UNSUPPORTED
        .iter()
        .map(|entry| (entry.prefix, entry.no_effect, entry.advice))
}

/// Variant names that are active on paper.
#[must_use]
pub fn active_variants() -> Vec<&'static str> {
    ["first", "last", "only", "odd", "even", "ltr", "rtl", "print"]
        .into_iter()
        .filter(|name| matches!(classify(name), VariantKind::Active(conditions) if conditions != Conditions::NONE))
        .collect()
}

fn describe(emit: Emit) -> &'static str {
    match emit {
        Emit::Padding(_) | Emit::Gap | Emit::GapX | Emit::GapY => {
            "spacing scale (multiples of 0.25), `px`, `--spacing-*` keys, arbitrary lengths"
        }
        Emit::Margin(_) => "spacing scale, `px`, `auto`, arbitrary lengths, negative",
        Emit::Inset(_) => "spacing scale, fractions, `full`, `px`, `auto`, arbitrary, negative",
        Emit::Width
        | Emit::Height
        | Emit::Size
        | Emit::MinWidth
        | Emit::MinHeight
        | Emit::Basis => {
            "spacing scale, fractions, `full`, `auto`, `min`, `max`, `fit`, `--container-*`, arbitrary"
        }
        Emit::MaxWidth | Emit::MaxHeight => "like `w-*` plus `none`",
        Emit::Background => "theme colors, `transparent`, `current`, arbitrary colors, `/opacity`",
        Emit::Text => {
            "`--text-*` sizes (with `/line-height`) or colors (with `/opacity`), arbitrary"
        }
        Emit::Border(_) => {
            "bare (1px), integer px widths, arbitrary widths, colors with `/opacity`"
        }
        Emit::DecorationColor => "colors with `/opacity`",
        Emit::Font => "`--font-weight-*`, `--font-*` families, arbitrary weight or family",
        Emit::Leading => "`--leading-*`, `none`, spacing scale, arbitrary",
        Emit::Tracking => "`--tracking-*`, arbitrary lengths, negative",
        Emit::Rounded(_) => "bare, `--radius-*`, `none`, `full`, arbitrary",
        Emit::GridCols | Emit::GridRows => {
            "count, `none`, arbitrary track lists (`[30mm_1fr_auto]`)"
        }
        Emit::ColSpan | Emit::RowSpan => "positive integer, `full`",
        Emit::ColStart | Emit::ColEnd | Emit::RowStart | Emit::RowEnd => {
            "integer, `auto`, negative"
        }
        Emit::Flex => "non-negative number (`flex-1`)",
        Emit::Grow | Emit::Shrink => "bare (1) or non-negative number",
        Emit::Order => "integer, negative",
        Emit::Opacity => "0–100, arbitrary fraction or percent",
        Emit::Widows | Emit::Orphans => "positive integer (RentnerPDF print utility)",
    }
}

impl Support {
    /// Classifies a single-class parse result by its first warning.
    #[must_use]
    pub fn of(resolved: &crate::ResolvedClasses) -> Self {
        use crate::WarningCode;
        match resolved.warnings().first().map(|warning| warning.code) {
            None => Self::Supported,
            Some(WarningCode::UnsupportedClass | WarningCode::UnsupportedVariant) => {
                Self::Unsupported
            }
            Some(WarningCode::NoEffect) => Self::NoEffect,
            Some(WarningCode::IgnoredVariant) => Self::IgnoredVariant,
            Some(
                WarningCode::UnknownClass | WarningCode::InvalidValue | WarningCode::LimitExceeded,
            ) => Self::Unknown,
        }
    }
}
