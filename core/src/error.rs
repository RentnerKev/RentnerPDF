//! Errors with stable codes shared by the Rust API and both bindings.

use std::fmt;

use crate::warning::WarningCode;

/// Stable error category; bindings expose it as the error `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// The input is not a valid IR document.
    InvalidDocument,
    /// No font is available for text.
    FontNotFound,
    /// A font file could not be parsed or embedded.
    UnsupportedFont,
    /// An image asset is not a PNG, JPEG, GIF or WebP file the engine can
    /// read, or its pixels cannot be decoded.
    UnsupportedImage,
    /// In `strict` mode: an unknown class, an invalid value or an
    /// unsupported utility (see [`WarningCode::is_strict_error`](crate::WarningCode::is_strict_error)).
    UnsupportedClass,
    /// A resource limit was exceeded (see [`crate::Limits`]).
    LimitExceeded,
    /// React markup from a render that did not complete: a Suspense
    /// boundary failed or was still pending (see [`crate::markup`]).
    IncompleteRender,
    /// The render was cancelled through its [`CancelToken`](crate::CancelToken).
    Aborted,
    /// The document uses something the standard it selects forbids, for
    /// example an attachment in PDF/A-2 or a character without a glyph.
    StandardViolation,
    /// A letterhead in a document with a standard, in an engine built
    /// without the `letterhead-redraw` feature (the WebAssembly module):
    /// only the native engine draws such letterheads again.
    UnsupportedLetterhead,
    /// A page export selects no page, a page the document does not have or a
    /// page twice, or turns one by another angle than a multiple of 90 degrees.
    InvalidPageSelection,
    /// A PDF whose pages should be exported is damaged, encrypted or no PDF.
    UnsupportedPdf,
    /// A bug in the engine or one of its dependencies.
    Internal,
    /// A binding's engine was used after `close()`. The Rust engine has no
    /// closed state of its own (it is dropped); the code keeps one list of
    /// codes for both bindings and the TypeScript API.
    EngineClosed,
}

impl ErrorCode {
    /// The code as written in bindings and documentation, for example `INVALID_DOCUMENT`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidDocument => "INVALID_DOCUMENT",
            Self::FontNotFound => "FONT_NOT_FOUND",
            Self::UnsupportedFont => "UNSUPPORTED_FONT",
            Self::UnsupportedImage => "UNSUPPORTED_IMAGE",
            Self::UnsupportedClass => "UNSUPPORTED_CLASS",
            Self::LimitExceeded => "LIMIT_EXCEEDED",
            Self::IncompleteRender => "INCOMPLETE_RENDER",
            Self::Aborted => "ABORTED",
            Self::StandardViolation => "STANDARD_VIOLATION",
            Self::UnsupportedLetterhead => "UNSUPPORTED_LETTERHEAD",
            Self::InvalidPageSelection => "INVALID_PAGE_SELECTION",
            Self::UnsupportedPdf => "UNSUPPORTED_PDF",
            Self::Internal => "INTERNAL",
            Self::EngineClosed => "ENGINE_CLOSED",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An engine error: a stable code, a message and, where known, the IR path of
/// the offending node such as `pages[0].children[2]`. In `strict` mode an
/// error made from a warning also names that warning's code.
#[derive(Clone, PartialEq, Eq)]
pub struct Error(Box<ErrorInner>);

#[derive(Clone, PartialEq, Eq)]
struct ErrorInner {
    code: ErrorCode,
    message: String,
    path: Option<String>,
    warning: Option<WarningCode>,
    /// Whether an encrypted PDF is the reason.
    encrypted: bool,
}

impl Error {
    /// An error of `code` without a path, for hosts such as the bindings
    /// that report failures of their own with the engine's codes.
    #[must_use]
    #[cold]
    #[inline(never)]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self(Box::new(ErrorInner {
            code,
            message: message.into(),
            path: None,
            warning: None,
            encrypted: false,
        }))
    }

    /// The error for an encrypted PDF, which only its details tell from a
    /// damaged one.
    #[cold]
    #[inline(never)]
    pub(crate) fn encrypted_pdf(message: &str) -> Self {
        let mut error = Self::new(ErrorCode::UnsupportedPdf, message);
        error.0.encrypted = true;
        error
    }

    /// The `strict` mode error for a warning of `warning`'s code (see
    /// [`WarningCode::is_strict_error`]).
    #[cold]
    #[inline(never)]
    pub(crate) fn strict(warning: WarningCode, message: impl Into<String>) -> Self {
        debug_assert!(
            warning.is_strict_error(),
            "{warning} stays a warning in strict mode"
        );
        let code = match warning {
            WarningCode::UnknownRole | WarningCode::MissingAltText => ErrorCode::InvalidDocument,
            WarningCode::MissingGlyph => ErrorCode::FontNotFound,
            WarningCode::UnsupportedSvgFeature => ErrorCode::UnsupportedImage,
            // The class warnings: `UNKNOWN_CLASS`, `INVALID_VALUE`, `UNSUPPORTED_CLASS`.
            _ => ErrorCode::UnsupportedClass,
        };
        let mut error = Self::new(code, message);
        error.0.warning = Some(warning);
        error
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn at(mut self, path: impl Into<String>) -> Self {
        self.0.path = Some(path.into());
        self
    }

    #[must_use]
    pub fn code(&self) -> ErrorCode {
        self.0.code
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.0.message
    }

    #[must_use]
    pub fn path(&self) -> Option<&str> {
        self.0.path.as_deref()
    }

    /// In `strict` mode, the code of the warning this error was made from,
    /// for example [`WarningCode::UnknownClass`] for an
    /// [`ErrorCode::UnsupportedClass`] error.
    #[must_use]
    pub fn warning(&self) -> Option<WarningCode> {
        self.0.warning
    }

    /// Facts about this error beyond its code, message and path, as
    /// `(name, value)` pairs that bindings transport without knowing them:
    /// today the `warning` of a `strict` mode error, and the `reason`
    /// `encrypted` of [`ErrorCode::UnsupportedPdf`]. A code that needs more
    /// (such as the rule an e-invoice breaks) adds its pairs here.
    pub fn details(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let warning = self.warning().map(|warning| ("warning", warning.as_str()));
        let reason = self.0.encrypted.then_some(("reason", "encrypted"));
        warning.into_iter().chain(reason)
    }
}

/// An `INVALID_DOCUMENT` error at the IR path `path`.
#[cold]
pub(crate) fn invalid(message: impl Into<String>, path: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidDocument, message).at(path)
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Error")
            .field("code", &self.0.code)
            .field("message", &self.0.message)
            .field("path", &self.0.path)
            .field("warning", &self.0.warning)
            .finish()
    }
}

/// `CODE: message (at path)`, or `CODE[WARNING]: message (at path)` for a
/// `strict` mode error made from a warning; bindings parse the leading codes.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())?;
        if let Some(warning) = self.warning() {
            write!(f, "[{warning}]")?;
        }
        write!(f, ": {}", self.message())?;
        if let Some(path) = self.path() {
            write!(f, " (at {path})")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
