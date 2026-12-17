//! The messages of standard violations name the cause and the place in the document.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::violation_error;
use crate::error::ErrorCode;
use crate::fonts::sfnt::GlyphId;
use crate::pdf::Location;
use crate::pdf::configure::ValidationError as E;
use crate::pdf::embed::EmbedError;
use crate::pdf::text::Font;

#[test]
fn violations_name_the_cause_and_the_node() {
    let at = Location::new(4);
    let font = || {
        let data = include_bytes!("../../../fixtures/fonts/OpenSans-Variable-Subset.ttf");
        Font::new(data.to_vec().into(), 0).expect("a font")
    };
    let glyph = GlyphId::new(17);
    let node = Some("pages[0].children[1]");
    for (error, text, path) in [
        (
            E::ContainsNotDefGlyph(font(), at, "漢".into()),
            "the text \"漢\" has",
            node,
        ),
        (
            E::NoCodepointMapping(font(), glyph, at),
            "glyph 17 maps to no",
            node,
        ),
        (
            E::InvalidCodepointMapping(font(), glyph, '\u{FEFF}', at),
            "U+FEFF",
            node,
        ),
        (
            E::UnicodePrivateArea(font(), glyph, '\u{E001}', at),
            "U+E001 from the private",
            node,
        ),
        (E::RestrictedLicense(font()), "license", None),
        (E::ContainsPostScript(at), "gradient", node),
        (E::Transparency(at), "transparency", node),
        (E::ImageInterpolation(at), "interpolated images", node),
        (E::EmbeddedPDF(at), "embedded PDF pages", node),
        (
            E::EmbeddedFile(EmbedError::Existence, at),
            "not allow attachments",
            node,
        ),
        (
            E::EmbeddedFile(EmbedError::MissingDate, at),
            "modification date",
            node,
        ),
        (
            E::EmbeddedFile(EmbedError::MissingDescription, at),
            "a description",
            node,
        ),
        (
            E::EmbeddedFile(EmbedError::MissingMimeType, at),
            "MIME type",
            node,
        ),
        (E::TooLongString, "32,767 bytes", None),
        (E::TooLongName, "127 bytes", None),
        (E::TooHighQNestingLevel, "28 levels", None),
        (E::TooLongArray, "8,191 entries", None),
        (E::TooLongDictionary, "4,095 entries", None),
        (E::TooLargeFloat, "larger than the 32,767", None),
        (E::TooManyIndirectObjects, "8,388,607 objects", None),
        (
            E::MissingDocumentDate,
            "creation date",
            Some("meta.creationDate"),
        ),
        (E::NoDocumentTitle, "`title`", None),
        (E::NoDocumentLanguage, "`lang`", None),
        (E::MissingAltText(at), "no alt text", node),
        (E::MissingHeadingTitle, "a heading has no text", None),
        (
            E::MissingAnnotationAltText(at),
            "a link has no description",
            node,
        ),
        (E::MissingTagging, "MissingTagging", None),
    ] {
        let failure = violation_error(Some(&error), |location| {
            (*location == at).then_some("pages[0].children[1]")
        });
        assert_eq!(failure.code(), ErrorCode::StandardViolation);
        assert!(failure.message().contains(text), "{}", failure.message());
        assert_eq!(failure.path(), path, "{error:?}");
        // A place that belongs to no node is left out.
        let failure = violation_error(Some(&error), |_| None);
        assert_eq!(failure.path(), path.filter(|path| path.starts_with("meta")));
    }
    let failure = violation_error(None, |_| None);
    assert_eq!(failure.code(), ErrorCode::Internal);
}
