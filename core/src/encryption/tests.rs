#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use super::*;
use crate::test_support::NOTO_SANS_REGULAR_BOLD;
use crate::{EngineOptions, PageExport, PageSelection, RenderInput};

const SEED: [u8; 32] = [7; 32];
const SECRET: &[u8] = b"SALARY-4711";

fn engine() -> Engine {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let fonts = NOTO_SANS_REGULAR_BOLD
        .map(|path| std::fs::read(root.join(path)).expect("font file"))
        .into();
    Engine::new(EngineOptions {
        default_fonts: fonts,
        ..EngineOptions::default()
    })
    .expect("an engine")
}

/// A document with every kind of text in its objects: metadata, bookmarks,
/// links, form fields, an attachment and custom XMP.
fn document() -> Vec<u8> {
    let json = br#"{"v":1,"meta":{"title":"Payslip SALARY-4711 \u00fc","author":"(A) \\ B","creationDate":"2026-12-01T09:30:00+01:00"},"attachments":[{"asset":0,"name":"SALARY-4711.txt","mimeType":"text/plain","description":"SALARY-4711"}],"pages":[{"children":[{"t":"text","text":"SALARY-4711","bookmark":{"title":"SALARY-4711","level":1}},{"t":"view","href":"https://example.test/SALARY-4711","children":[{"t":"text","text":"Link"}]}]},{"children":[{"t":"text","text":"Page two"}]}]}"#;
    let input = RenderInput::new(json).with_assets(vec![SECRET.repeat(20)]);
    engine().render(input).expect("a PDF")
}

/// The encryption does not use the fonts.
fn protect(pdf: &[u8]) -> Result<Vec<u8>, Error> {
    let encryption = PdfEncryption::new(pdf.to_vec(), "open", "change", SEED);
    let engine = Engine::new(EngineOptions::default())?;
    engine.encrypt_pdf(encryption)
}

fn contains(pdf: &[u8], text: &[u8]) -> bool {
    pdf.windows(text.len()).any(|bytes| bytes == text)
}

#[test]
fn permissions_are_the_bits_of_the_standard() {
    // ISO 32000-2, table 22, as a signed number.
    let entry = |permissions: Permissions| permissions.entry() as i32;
    assert_eq!(entry(Permissions::ALL), -4);
    assert_eq!(entry(Permissions::from_bits(0)), -3392);
    assert_eq!(entry(Permissions::ALL.without(Permissions::COPY)), -20);
    // Assistive technology may always read the text.
    assert_ne!(Permissions::from_bits(0).entry() & 1 << 9, 0);
    assert_eq!(Permissions::from_bits(u32::MAX), Permissions::default());
}

#[test]
fn no_text_of_the_file_stays_readable() {
    let pdf = document();
    assert!(contains(&pdf, SECRET), "the plain file has the text");
    let protected = protect(&pdf).expect("a protected PDF");
    assert!(!contains(&protected, SECRET));
    assert!(!contains(&protected, b"example.test"));
    assert!(!contains(&protected, b"<x:xmpmeta"));
    assert!(contains(
        &protected,
        b"/ADBE << /BaseVersion /1.7 /ExtensionLevel 8 >>"
    ));
    // The old identifier is a hash of the content.
    let id = pdf
        .windows(4)
        .rposition(|bytes| bytes == b"/ID[")
        .expect("an identifier");
    assert!(!contains(&protected, &pdf[id..id + 24]));
    // The old bytes are not changed, only the seed changes the new ones.
    assert_eq!(protected, protect(&pdf).expect("a protected PDF"));
}

#[test]
fn debug_output_has_no_password() {
    let encryption = PdfEncryption::new(Vec::new(), "open", "change", SEED);
    let text = format!("{encryption:?}");
    assert!(
        !text.contains("open") && !text.contains("change") && !text.contains('7'),
        "{text}"
    );
}

#[test]
fn other_files_are_refused() {
    let pdf = document();
    let message = |pdf: &[u8]| {
        let error = protect(pdf).expect_err("a refused file");
        assert_eq!(error.code(), ErrorCode::UnsupportedPdf, "{error}");
        error.to_string()
    };
    assert!(message(b"").contains("not a PDF"));
    assert!(message(b"%PDF-\n1 0 obj").contains("not a PDF"));
    assert!(message(b"%PDF-1.7\n").contains("another structure"));
    let protected = protect(&pdf).expect("a protected PDF");
    assert!(message(&protected).contains("already encrypted"));
    // Cut off at any place, the file is refused. Changes may go unnoticed.
    for at in (9..pdf.len() - 20).step_by(pdf.len() / 199) {
        message(&pdf[..at]);
    }
    for at in (9..pdf.len()).step_by(pdf.len() / 29) {
        let mut changed = pdf.clone();
        changed[at] ^= 0x15;
        if let Err(error) = protect(&changed) {
            assert_ne!(error.code(), ErrorCode::Internal, "{error}");
        }
    }
}

#[test]
fn streams_with_a_filter_of_their_own_are_refused() {
    let pdf = document();
    let filter = b"/FlateDecode";
    let at = pdf
        .windows(filter.len())
        .position(|bytes| bytes == filter)
        .expect("a filter");
    let mut changed = pdf;
    changed[at..at + filter.len()].copy_from_slice(b"/Crypt      ");
    let error = protect(&changed).expect_err("a refused file");
    assert!(error.to_string().contains("its own encryption"), "{error}");
}

#[test]
fn pdf_a_is_refused() {
    let json = br#"{"v":1,"standards":["pdf-a-3b"],"meta":{"title":"Archive","creationDate":"2026-12-01T09:30:00+01:00"},"pages":[{"children":[{"t":"text","text":"Text"}]}]}"#;
    let pdf = engine().render(json).expect("a PDF/A file");
    let error = protect(&pdf).expect_err("a refused file");
    assert_eq!(error.code(), ErrorCode::StandardViolation, "{error}");
    // Its exported pages claim nothing.
    let pages = vec![PageSelection::page(0)];
    let exported = engine()
        .export_pages(PageExport::new(pdf, pages))
        .expect("a page");
    protect(&exported).expect("a protected PDF");
}

#[test]
fn a_title_about_pdf_a_claims_nothing() {
    let json = br#"{"v":1,"meta":{"title":"<pdfaid:part>3</pdfaid:part>","author":"pdfaid:part","creationDate":"2026-12-01T09:30:00+01:00"},"pages":[{}]}"#;
    let pdf = engine().render(json).expect("a PDF");
    assert!(
        contains(&pdf, b"&lt;pdfaid:part"),
        "the metadata has the title"
    );
    protect(&pdf).expect("a protected PDF");
}

#[test]
fn a_cancelled_encryption_stops() {
    let token = CancelToken::new();
    token.cancel();
    let encryption = PdfEncryption::new(document(), "open", "change", SEED).with_cancel(token);
    let error = engine()
        .encrypt_pdf(encryption)
        .expect_err("a cancelled encryption");
    assert_eq!(error.code(), ErrorCode::Aborted);
}

#[cfg(feature = "viewer")]
mod round_trip {
    use super::*;
    use crate::PdfMerge;
    use crate::pdf::syntax::Pdf;
    use crate::pdf::syntax::object::{MaybeRef, ObjRef, Object};
    use crate::viewer::{Error as ViewerError, decrypt};

    /// All objects as text, with the strings and the stream data decoded.
    fn objects(pdf: Vec<u8>) -> Vec<(ObjRef, String)> {
        let pdf = Pdf::new(pdf).expect("a readable PDF");
        let index = pdf.xref();
        let mut objects: Vec<_> = index
            .ids_in_file_order()
            .into_iter()
            .map(|id| {
                let object = index.get_raw(id).expect("an object");
                let mut text = String::new();
                let changed: &[u8] = if id == index.root() {
                    b"Extensions"
                } else {
                    b""
                };
                describe(&object, changed, &mut text);
                (id, text)
            })
            .collect();
        objects.sort_by_key(|(id, _)| *id);
        objects
    }

    /// `changed` is the entry of a dictionary that the encryption changes.
    fn describe(object: &MaybeRef<Object>, changed: &[u8], out: &mut String) {
        let MaybeRef::NotRef(object) = object else {
            out.push_str(&format!("{object:?}"));
            return;
        };
        match object {
            Object::Dict(dict) => {
                out.push_str("<<");
                for (key, value) in dict.entries() {
                    if key != changed {
                        out.push_str(&format!("/{} ", key.escape_ascii()));
                        describe(&value, b"", out);
                    }
                }
                out.push_str(">>");
            }
            Object::Array(array) => {
                out.push('[');
                for value in array.raw_iter() {
                    describe(&value, b"", out);
                    out.push(' ');
                }
                out.push(']');
            }
            Object::Stream(stream) => {
                let dict = Object::Dict(stream.dict().clone());
                describe(&MaybeRef::NotRef(dict), b"Length", out);
                out.push_str(&stream.raw_data().escape_ascii().to_string());
            }
            other => out.push_str(&format!("{other:?}")),
        }
    }

    #[track_caller]
    fn assert_round_trip(pdf: &[u8]) {
        let protected = protect(pdf).expect("a protected PDF");
        for wrong in ["", "Open", "openchange"] {
            assert!(matches!(
                decrypt(protected.clone(), wrong),
                Err(ViewerError::EncryptedPdf)
            ));
        }
        let expected = objects(pdf.to_vec());
        for password in ["open", "change"] {
            let plain = decrypt(protected.clone(), password).expect("the right password");
            let found = objects(plain);
            // The decrypted file ends with a cross-reference stream.
            assert_eq!(found.len(), expected.len() + 1);
            for (found, expected) in found.iter().zip(&expected) {
                assert!(found == expected, "{found:?}\n{expected:?}");
            }
        }
    }

    #[test]
    fn a_protected_document_has_the_same_objects() {
        assert_round_trip(&document());
    }

    #[test]
    fn exported_and_merged_pages_have_the_same_objects() {
        let pdf = document();
        let pages = vec![PageSelection::page(1), PageSelection::page(0).rotated(90)];
        let exported = engine()
            .export_pages(PageExport::new(pdf.clone(), pages))
            .expect("exported pages");
        assert_round_trip(&exported);
        let merge = PdfMerge::new().document(pdf).document(exported);
        assert_round_trip(&engine().merge_pdfs(merge).expect("a merged PDF"));
    }

    #[test]
    fn extensions_and_old_versions_are_kept_readable() {
        let source = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R /Extensions << /ACME << /BaseVersion /1.7 /ExtensionLevel 2 >> /ADBE << /BaseVersion /1.7 /ExtensionLevel 3 >> >> >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>\nendobj\nxref\n0 4\n0000000000 65535 f \n0000000009 00000 n \n0000000177 00000 n \n0000000234 00000 n \ntrailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n301\n%%EOF";
        let pages = vec![PageSelection::page(0)];
        let exported = engine()
            .export_pages(PageExport::new(source.to_vec(), pages))
            .expect("an exported page");
        assert!(exported.starts_with(b"%PDF-1.4"));
        let protected = protect(&exported).expect("a protected PDF");
        assert!(protected.starts_with(b"%PDF-1.7"));
        assert!(contains(&protected, b"/ACME"));
        let count = protected
            .windows(5)
            .filter(|bytes| bytes == b"/ADBE")
            .count();
        assert_eq!(count, 1);
        assert!(!contains(&protected, b"/ExtensionLevel 3"));
        assert_round_trip(&exported);
    }

    /// A PDF with `objects`, the first of which is the catalog.
    fn file(objects: &[&str]) -> Vec<u8> {
        let mut pdf = String::from("%PDF-1.7\n");
        let mut table = String::from("0000000000 65535 f \n");
        for (index, object) in objects.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
        }
        let (size, xref) = (objects.len() + 1, pdf.len());
        pdf.push_str(&format!(
            "xref\n0 {size}\n{table}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        ));
        pdf.into_bytes()
    }

    #[test]
    fn a_glyph_may_have_the_name_of_the_length() {
        let source = file(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>",
            "<< /Length 23 >>\nstream\nBT /F 9 Tf (a) Tj ET   \nendstream",
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [1 0 0 1 0 0] /FirstChar 97 /LastChar 97 /Widths [1] /Encoding << /Type /Encoding /Differences [97 /Length] >> /CharProcs 6 0 R /Resources << >> >>",
            "<< /Length 7 0 R >>",
            "<< /Length 21 >>\nstream\n1 0 d0 0 0 1 1 re f  \nendstream",
        ]);
        let pages = vec![PageSelection::page(0)];
        let exported = engine()
            .export_pages(PageExport::new(source, pages))
            .expect("an exported page");
        let text = String::from_utf8_lossy(&exported);
        assert!(
            text.split("/Length ").any(|rest| {
                let mut words = rest.split_ascii_whitespace();
                words.next().is_some_and(|id| id.parse::<u32>().is_ok())
                    && words.next() == Some("0")
                    && words.next().is_some_and(|word| word.starts_with('R'))
            }),
            "{text}"
        );
        assert_round_trip(&exported);
    }

    #[test]
    fn extensions_in_an_object_of_their_own_are_kept() {
        let source = file(&[
            "<< /Type /Catalog /Pages 2 0 R /Extensions 4 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>",
            "<< /ACME 5 0 R /ADBE << /BaseVersion /1.7 /ExtensionLevel 3 >> >>",
            "<< /BaseVersion /1.7 /ExtensionLevel 2 >>",
        ]);
        let pages = vec![PageSelection::page(0)];
        let exported = engine()
            .export_pages(PageExport::new(source.clone(), pages))
            .expect("an exported page");
        let merged = engine()
            .merge_pdfs(PdfMerge::new().document(source))
            .expect("a merged PDF");
        for pdf in [exported, merged] {
            let protected = protect(&pdf).expect("a protected PDF");
            assert!(contains(&protected, b"/ACME"));
            assert!(contains(&protected, b"/ExtensionLevel 8"));
            assert!(!contains(&protected, b"/ExtensionLevel 3"));
            assert_round_trip(&pdf);
        }
    }

    #[test]
    fn an_empty_user_password_opens_without_one() {
        let encryption = PdfEncryption::new(document(), "", "change", SEED)
            .with_permissions(Permissions::from_bits(0));
        let protected = engine().encrypt_pdf(encryption).expect("a protected PDF");
        decrypt(protected.clone(), "").expect("no password");
        decrypt(protected.clone(), "change").expect("the owner password");
        assert!(decrypt(protected, "other").is_err());
    }

    #[test]
    fn only_the_first_127_bytes_of_a_password_count() {
        let long = "ä".repeat(100);
        let encryption = PdfEncryption::new(document(), long.clone(), long.clone(), SEED);
        let protected = engine().encrypt_pdf(encryption).expect("a protected PDF");
        decrypt(protected.clone(), &long).expect("the password");
        decrypt(protected.clone(), &"ä".repeat(64)).expect("the same 127 bytes");
        assert!(decrypt(protected, &"ä".repeat(63)).is_err());
    }

    #[test]
    fn a_changed_permission_is_noticed() {
        let protected = protect(&document()).expect("a protected PDF");
        let at = protected
            .windows(6)
            .rposition(|bytes| bytes == b"/P -4\n")
            .expect("the permissions");
        let mut changed = protected;
        changed[at + 4] = b'8';
        assert!(matches!(
            decrypt(changed, "open"),
            Err(ViewerError::InvalidPdf)
        ));
    }
}
