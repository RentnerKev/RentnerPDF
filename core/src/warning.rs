//! Warnings: problems the engine works around, reported by
//! [`Engine::render_detailed`](crate::Engine::render_detailed).

use std::fmt;

use crate::hash::FxHashSet;

/// Stable warning category; bindings expose it as the warning `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WarningCode {
    /// Not a utility class RentnerPDF knows; may carry a "did you mean".
    UnknownClass,
    /// A known utility or typed style property with an invalid value
    /// (`w-[42xx]`, `text-(--undefined)`); in tagged documents also a
    /// node's `lang` that is not a language tag (`de DE`).
    InvalidValue,
    /// A real Tailwind utility or variant RentnerPDF does not implement (yet),
    /// usually with advice (`space-x-4`: use `gap-x-*`).
    UnsupportedClass,
    /// An interactive, screen or responsive variant that never matches on
    /// paper (`hover:`, `dark:`, `sm:`); the class is ignored.
    IgnoredVariant,
    /// A Tailwind utility without a meaning on paper (`cursor-pointer`), or
    /// a field that nothing uses: `sum` of a column in a table without
    /// `totals` and `runningTotals`.
    NoEffect,
    /// Part of an app theme the engine could not read (malformed CSS, an
    /// invalid token value, an undefined `var()`); the rest of the theme
    /// applies. Reported by [`Engine::theme_warnings`](crate::Engine::theme_warnings).
    InvalidTheme,
    /// Tagged documents: a `role` RentnerPDF does not know, or one that has
    /// no meaning on this kind of node; the node keeps its default role.
    UnknownRole,
    /// Tagged documents: an image, SVG or `figure` without `alt` that is
    /// not marked decorative (`role="artifact"` or `alt=""`).
    MissingAltText,
    /// Characters of a text node that no registered font covers; they
    /// draw as the font's `.notdef` glyph (usually an empty box). `strict`
    /// turns it into a [`ErrorCode::FontNotFound`](crate::ErrorCode::FontNotFound)
    /// error.
    MissingGlyph,
    /// Text whose `font-family` names no registered family; it uses the
    /// default family. One warning per family and document. It stays a
    /// warning in `strict` mode, because the text is still complete.
    UnregisteredFont,
    /// An SVG uses something RentnerPDF's SVG converter does not draw
    /// (filters, masks, markers, patterns, `foreignObject`, animation, text
    /// on a path, external references, CSS beyond the subset); the rest of
    /// the SVG is drawn. One warning per feature and SVG, at the node's
    /// path. `strict` turns it into an
    /// [`ErrorCode::UnsupportedImage`](crate::ErrorCode::UnsupportedImage)
    /// error.
    UnsupportedSvgFeature,
}

impl WarningCode {
    /// The code as written in bindings and documentation, for example `UNKNOWN_CLASS`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownClass => "UNKNOWN_CLASS",
            Self::InvalidValue => "INVALID_VALUE",
            Self::UnsupportedClass => "UNSUPPORTED_CLASS",
            Self::IgnoredVariant => "IGNORED_VARIANT",
            Self::NoEffect => "NO_EFFECT",
            Self::InvalidTheme => "INVALID_THEME",
            Self::UnknownRole => "UNKNOWN_ROLE",
            Self::MissingAltText => "MISSING_ALT_TEXT",
            Self::MissingGlyph => "MISSING_GLYPH",
            Self::UnregisteredFont => "UNREGISTERED_FONT",
            Self::UnsupportedSvgFeature => "UNSUPPORTED_SVG_FEATURE",
        }
    }

    /// Whether `strict` mode turns this warning into an error: the class
    /// warnings into [`ErrorCode::UnsupportedClass`](crate::ErrorCode::UnsupportedClass),
    /// `UNKNOWN_ROLE` and `MISSING_ALT_TEXT` into
    /// [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument),
    /// `MISSING_GLYPH` into [`ErrorCode::FontNotFound`](crate::ErrorCode::FontNotFound),
    /// `UNSUPPORTED_SVG_FEATURE` into [`ErrorCode::UnsupportedImage`](crate::ErrorCode::UnsupportedImage).
    /// `IGNORED_VARIANT`, `NO_EFFECT` and `UNREGISTERED_FONT` stay warnings, so
    /// components shared with a web UI also render in strict mode.
    #[must_use]
    pub fn is_strict_error(self) -> bool {
        matches!(
            self,
            Self::UnknownClass
                | Self::InvalidValue
                | Self::UnsupportedClass
                | Self::UnknownRole
                | Self::MissingAltText
                | Self::MissingGlyph
                | Self::UnsupportedSvgFeature
        )
    }
}

impl fmt::Display for WarningCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A warning with a stable code, a message and, where known, the IR path of
/// the node (for example `pages[0].children[2]`, or `….style.paddingTop` for a
/// typed style property) and the offending class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    code: WarningCode,
    message: String,
    path: Option<String>,
    class: Option<String>,
    suggestion: Option<String>,
}

impl Warning {
    pub(crate) fn new(code: WarningCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            path: None,
            class: None,
            suggestion: None,
        }
    }

    pub(crate) fn at(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    pub(crate) fn with_class(mut self, class: impl Into<String>) -> Self {
        self.class = Some(class.into());
        self
    }

    pub(crate) fn with_suggestion(mut self, suggestion: Option<String>) -> Self {
        self.suggestion = suggestion;
        self
    }

    #[must_use]
    pub fn code(&self) -> WarningCode {
        self.code
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[must_use]
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The class token the warning is about, for example `pading-4`.
    #[must_use]
    pub fn class(&self) -> Option<&str> {
        self.class.as_deref()
    }

    /// A replacement, for example the class `p-4` for `pading-4` or the family
    /// `Inter` for `Intr`.
    #[must_use]
    pub fn suggestion(&self) -> Option<&str> {
        self.suggestion.as_deref()
    }

    /// The text of this warning without its code and path, as used in the
    /// message of a `strict` mode error.
    pub(crate) fn detail(&self) -> String {
        let mut text = match &self.class {
            Some(class) => format!("`{class}`: {}", self.message),
            None => self.message.clone(),
        };
        if let Some(suggestion) = &self.suggestion {
            text.push_str(&format!("; did you mean `{suggestion}`?"));
        }
        text
    }
}

/// `CODE: `class`: message; did you mean `x`? (at path)`.
impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail())?;
        if let Some(path) = &self.path {
            write!(f, " (at {path})")?;
        }
        Ok(())
    }
}

/// Keeps the first `UNREGISTERED_FONT` warning of every family. Texts of
/// different styles and SVGs report the families they use on their own.
pub(crate) fn keep_first_per_font(warnings: &mut Vec<Warning>) {
    let mut known = FxHashSet::default();
    warnings.retain(|warning| {
        warning.code != WarningCode::UnregisteredFont
            || known.insert(warning.message.to_ascii_lowercase())
    });
}
