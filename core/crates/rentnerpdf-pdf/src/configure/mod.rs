//! The PDF version and the conformance levels of a document.
//!
//! [`ConfigurationBuilder`] combines an optional PDF version with the validators of
//! [`validate`] and checks that they agree; [`Configuration`] is the result and part of
//! [`SerializeSettings`](crate::SerializeSettings).

// The tables answer questions that the font, metadata and tagging stages ask.
#[allow(dead_code)]
pub mod validate;
#[allow(dead_code)]
mod version;

pub use validate::{
    Accessibility, Archival, EmbedError, ValidationError, ValidationReport, Validator, Validators,
    VersionedFeature,
};
pub use version::PdfVersion;

use validate::ValidatorsBuilder;

/// A PDF version and the validators that match it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Configuration {
    validators: Validators,
    version: PdfVersion,
}

impl Configuration {
    /// The active validators.
    pub fn validators(self) -> Validators {
        self.validators
    }

    /// The PDF version of the output.
    pub fn version(self) -> PdfVersion {
        self.version
    }
}

/// Builds a [`Configuration`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ConfigurationBuilder {
    validators: ValidatorsBuilder,
    version: Option<PdfVersion>,
}

impl ConfigurationBuilder {
    /// A builder without validators and with the default version.
    pub fn new() -> Self {
        Self::default()
    }

    /// Selects the PDF version; without it the newest version the validators allow is used.
    pub fn with_version(mut self, version: PdfVersion) -> Self {
        self.version = Some(version);
        self
    }

    /// Sets a validator.
    pub fn set_validator(mut self, validator: Validator) -> Self {
        self.validators = self.validators.set_validator(validator);
        self
    }

    /// Sets the PDF/A level.
    pub fn with_archival_validator(mut self, archival: Archival) -> Self {
        self.validators = self.validators.with_archival_validator(archival);
        self
    }

    /// Sets the PDF/UA level.
    pub fn with_accessibility_validator(mut self, ua: Accessibility) -> Self {
        self.validators = self.validators.with_accessibility_validator(ua);
        self
    }

    /// The configuration, or why the version and validators do not fit together.
    pub fn finish(self) -> Result<Configuration, ConfigurationError> {
        let validators = self
            .validators
            .finish()
            .map_err(ConfigurationError::NoOverlappingValidatorsRange)?;
        let range = validators.min().unwrap_or(PdfVersion::MIN)..=validators.max();
        let version = match self.version {
            Some(version) if range.contains(&version) => version,
            Some(version) => {
                return Err(ConfigurationError::VersionDoesNotMatchValidatorsRange(
                    version, validators,
                ));
            }
            None if !validators.is_empty() => *range.end(),
            None => PdfVersion::default(),
        };
        Ok(Configuration {
            validators,
            version,
        })
    }
}

/// Why validators and a version cannot be combined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigurationError {
    /// The validators allow no common PDF version.
    NoOverlappingValidatorsRange(Validators),
    /// The selected version is outside the range the validators allow.
    VersionDoesNotMatchValidatorsRange(PdfVersion, Validators),
}

#[cfg(test)]
mod tests;
