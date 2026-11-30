//! Error type shared by both decoders.

use std::fmt;

/// Stable error codes, mirroring the planned `RentnerPdfError` codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// The document violates the IR or markup contract.
    InvalidDocument,
    /// React rendered an error or pending Suspense boundary into the markup.
    IncompleteRender,
}

impl ErrorCode {
    /// The code as it appears in JavaScript errors.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidDocument => "INVALID_DOCUMENT",
            Self::IncompleteRender => "INCOMPLETE_RENDER",
        }
    }
}

/// A decoding or validation error with an optional location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Stable code.
    pub code: ErrorCode,
    /// Human-readable description.
    pub message: String,
    /// Byte offset in the markup, when the error comes from the tokenizer.
    pub offset: Option<usize>,
    /// IR node path such as `pages[0].c[2]`, when known.
    pub path: Option<String>,
}

impl Error {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::InvalidDocument,
            message: message.into(),
            offset: None,
            path: None,
        }
    }

    pub(crate) fn at_offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }

    pub(crate) fn at_path(mut self, path: &str) -> Self {
        self.path = Some(path.to_owned());
        self
    }

    pub(crate) fn incomplete(message: impl Into<String>, offset: usize) -> Self {
        Self {
            code: ErrorCode::IncompleteRender,
            message: message.into(),
            offset: Some(offset),
            path: None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code.as_str(), self.message)?;
        if let Some(path) = &self.path {
            write!(f, " at {path}")?;
        }
        if let Some(offset) = self.offset {
            write!(f, " (byte {offset})")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
