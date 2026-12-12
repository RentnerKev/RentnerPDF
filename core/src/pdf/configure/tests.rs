#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;

#[test]
fn incompatible_version_and_validator() {
    let result = ConfigurationBuilder::new()
        .with_version(PdfVersion::Pdf17)
        .with_archival_validator(Archival::A1_B)
        .finish();
    assert!(matches!(
        result,
        Err(ConfigurationError::VersionDoesNotMatchValidatorsRange(
            PdfVersion::Pdf17,
            _
        ))
    ));
}

#[test]
fn validators_without_common_version() {
    let result = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A4)
        .with_accessibility_validator(Accessibility::UA1)
        .finish();
    assert!(matches!(
        result,
        Err(ConfigurationError::NoOverlappingValidatorsRange(_))
    ));
}

#[test]
fn newest_allowed_version_is_chosen() {
    let config = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A3_B)
        .with_accessibility_validator(Accessibility::UA1)
        .finish()
        .unwrap();
    assert_eq!(config.version(), PdfVersion::Pdf17);
    assert_eq!(config.validators().archival(), Some(Archival::A3_B));
    let config = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A1_B)
        .finish()
        .unwrap();
    assert_eq!(config.version(), PdfVersion::Pdf14);
    assert_eq!(
        ConfigurationBuilder::new().finish().unwrap(),
        Configuration::default()
    );
}

#[test]
fn transparency_is_prohibited_by_pdf_a_1_only() {
    let error = ValidationError::Transparency(None);
    let a1 = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A1_B)
        .finish()
        .unwrap();
    let a2 = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A2_B)
        .finish()
        .unwrap();
    assert!(a1.validators().prohibits(&error).is_some());
    assert!(a2.validators().prohibits(&error).is_none());
}

#[test]
fn conformance_letters_decide_text_checks() {
    let mapping = ValidationError::NoCodepointMapping(
        crate::pdf::text::tests::open_sans(),
        crate::fonts::sfnt::GlyphId::new(3),
        None,
    );
    let prohibited = |archival| {
        Validators::default().prohibits(&mapping).is_none()
            && ConfigurationBuilder::new()
                .with_archival_validator(archival)
                .finish()
                .unwrap()
                .validators()
                .prohibits(&mapping)
                .is_some()
    };
    assert!(!prohibited(Archival::A2_B));
    assert!(prohibited(Archival::A2_U));
    assert!(prohibited(Archival::A2_A));
    assert!(prohibited(Archival::A4));
    assert!(!prohibited(Archival::A1_B));
}
