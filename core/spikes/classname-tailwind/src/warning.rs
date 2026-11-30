//! Warnings for class lists. `strict` mode promotes them to `UNSUPPORTED_CLASS` errors.

use std::fmt;

/// Machine-readable warning category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarningCode {
    /// Not a Tailwind utility RentnerPDF knows; may carry a "did you mean".
    UnknownClass,
    /// A real Tailwind utility RentnerPDF does not implement (yet).
    UnsupportedClass,
    /// A Tailwind utility without a meaning on paper (`cursor-pointer`, `transition`).
    NoEffect,
    /// Interactive or screen variant that never matches (`hover:`, `dark:`, `sm:`).
    IgnoredVariant,
    /// Variant RentnerPDF does not implement (`nth-3:`, `[&>p]:`).
    UnsupportedVariant,
    /// Known utility with a bad value (`w-[42xx]`, `text-(--undefined)`).
    InvalidValue,
    /// Input exceeded a limit and was truncated.
    LimitExceeded,
}

impl WarningCode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownClass => "UNKNOWN_CLASS",
            Self::UnsupportedClass => "UNSUPPORTED_CLASS",
            Self::NoEffect => "NO_EFFECT",
            Self::IgnoredVariant => "IGNORED_VARIANT",
            Self::UnsupportedVariant => "UNSUPPORTED_VARIANT",
            Self::InvalidValue => "INVALID_VALUE",
            Self::LimitExceeded => "LIMIT_EXCEEDED",
        }
    }
}

/// One warning for one class token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassWarning {
    pub class: Box<str>,
    pub code: WarningCode,
    pub message: String,
    pub suggestion: Option<String>,
}

impl fmt::Display for ClassWarning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} `{}`: {}",
            self.code.as_str(),
            self.class,
            self.message
        )?;
        if let Some(suggestion) = &self.suggestion {
            write!(formatter, " Did you mean `{suggestion}`?")?;
        }
        Ok(())
    }
}
