//! Password protection of a finished PDF: AES-256 as ISO 32000-2 describes
//! it (security handler revision 6), for files that this engine wrote.
//!
//! The encryption is a step of its own after the render, so renders without
//! it do the same work and write the same bytes as ever, and page exports
//! and merged files are protected in the same way.

mod handler;
mod rewrite;

use std::fmt;

use crate::cancel::CancelToken;
use crate::crypto::Secret;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode};

use handler::Handler;
use rewrite::Trailer;

/// What a reader should allow whoever opens a protected PDF with its user
/// password. Everything is allowed by default.
///
/// Permissions are a request to the reader. The content of the file is open
/// to everyone who can open it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions(u32);

impl Permissions {
    /// Print the document. Without [`Self::PRINT_HIGH_QUALITY`], readers
    /// print it as an image of low resolution.
    pub const PRINT: Self = Self(1 << 2);
    /// Change the document in other ways than the other permissions name.
    pub const MODIFY: Self = Self(1 << 3);
    /// Copy text and images.
    pub const COPY: Self = Self(1 << 4);
    /// Add and change comments, and fill in form fields.
    pub const ANNOTATE: Self = Self(1 << 5);
    /// Fill in form fields, also without [`Self::ANNOTATE`].
    pub const FILL_FORMS: Self = Self(1 << 8);
    /// Insert, delete and rotate pages, also without [`Self::MODIFY`].
    pub const ASSEMBLE: Self = Self(1 << 10);
    /// Print in full quality, together with [`Self::PRINT`].
    pub const PRINT_HIGH_QUALITY: Self = Self(1 << 11);
    /// Everything.
    pub const ALL: Self = Self(
        Self::PRINT.0
            | Self::MODIFY.0
            | Self::COPY.0
            | Self::ANNOTATE.0
            | Self::FILL_FORMS.0
            | Self::ASSEMBLE.0
            | Self::PRINT_HIGH_QUALITY.0,
    );

    /// The permissions of these bits, which are those of the entry `P` in
    /// the file. Other bits have no effect.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// These permissions without `denied`.
    #[must_use]
    pub const fn without(self, denied: Self) -> Self {
        Self(self.0 & !denied.0)
    }

    /// The entry `P`: bits 1 and 2 are 0, all other bits without a meaning
    /// are 1. So is bit 10, which allows assistive technology to read the
    /// text: PDF 2.0 and PDF/UA ask for it.
    fn entry(self) -> u32 {
        !(Self::ALL.0 | 0b11) | self.0
    }
}

impl Default for Permissions {
    fn default() -> Self {
        Self::ALL
    }
}

/// What [`Engine::encrypt_pdf`] protects: a PDF that this engine wrote, its
/// passwords and the permissions.
pub struct PdfEncryption {
    source: Vec<u8>,
    user_password: Secret,
    owner_password: Secret,
    permissions: Permissions,
    seed: Secret,
    cancel: CancelToken,
}

/// Shows neither the passwords nor the seed, which gives the keys away.
impl fmt::Debug for PdfEncryption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PdfEncryption")
            .field("permissions", &self.permissions)
            .finish_non_exhaustive()
    }
}

impl PdfEncryption {
    /// Protects the PDF file `source`. `user_password` opens it, and is empty
    /// for a file that opens without one. `owner_password` opens it with all
    /// permissions.
    ///
    /// The passwords must already be prepared with SASLprep (RFC 4013), as
    /// ISO 32000-2 asks for; this changes nothing about ASCII. Their first
    /// 127 bytes count.
    ///
    /// `seed` is the source of every key in the file. It must come from the
    /// secure random generator of the operating system, and be a new one for
    /// each file.
    #[must_use]
    pub fn new(
        source: Vec<u8>,
        user_password: impl Into<String>,
        owner_password: impl Into<String>,
        seed: [u8; 32],
    ) -> Self {
        Self {
            source,
            user_password: Secret(user_password.into().into_bytes()),
            owner_password: Secret(owner_password.into().into_bytes()),
            permissions: Permissions::ALL,
            seed: Secret(seed.to_vec()),
            cancel: CancelToken::new(),
        }
    }

    /// Sets what readers should allow with the user password.
    #[must_use]
    pub fn with_permissions(mut self, permissions: Permissions) -> Self {
        self.permissions = permissions;
        self
    }

    /// Cancels the encryption when `token` is cancelled: it stops at the next
    /// object with [`ErrorCode::Aborted`].
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }
}

impl Engine {
    /// Protects a PDF that this engine rendered, exported or merged with
    /// AES-256. Its text, images, fonts, attachments, bookmarks and metadata
    /// are encrypted; the number and the size of its objects stay visible.
    ///
    /// ```
    /// use rentnerpdf::{Engine, EngineOptions, PdfEncryption, Permissions};
    ///
    /// let engine = Engine::new(EngineOptions::default())?;
    /// let pdf = engine.render(br#"{"v":1,"pages":[{}]}"#)?;
    /// # let seed = [7; 32];
    /// let encryption = PdfEncryption::new(pdf, "open", "change", seed)
    ///     .with_permissions(Permissions::ALL.without(Permissions::COPY));
    /// let protected = engine.encrypt_pdf(encryption)?;
    /// assert!(protected.starts_with(b"%PDF-1.7"));
    /// # Ok::<(), rentnerpdf::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorCode::StandardViolation`] for a file that claims to be PDF/A,
    /// which forbids encryption, [`ErrorCode::UnsupportedPdf`] for a file
    /// that another program wrote or that is already encrypted, and
    /// [`ErrorCode::Aborted`] for a cancelled encryption.
    pub fn encrypt_pdf(&self, encryption: PdfEncryption) -> Result<Vec<u8>, Error> {
        let PdfEncryption {
            source,
            user_password,
            owner_password,
            permissions,
            seed,
            cancel,
        } = encryption;
        let _active = self.begin();
        cancel.check()?;
        let trailer = Trailer::read(&source)?;
        let handler = Handler::new(
            &user_password.0,
            &owner_password.0,
            permissions.entry(),
            &seed.0,
        );
        rewrite::encrypt(&source, &trailer, handler, &cancel)
    }
}

/// The error for a file that this engine did not write in this form.
fn unsupported(reason: &str) -> Error {
    Error::new(
        ErrorCode::UnsupportedPdf,
        format!("only a PDF that this engine wrote can be protected: {reason}"),
    )
}

#[cfg(test)]
mod tests;
