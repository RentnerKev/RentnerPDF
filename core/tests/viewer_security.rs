#![cfg(feature = "viewer")]

use rentnerpdf::viewer::{Document, Error, LinkDestination};

#[test]
fn password_authenticates_the_standard_security_revisions() {
    // Independent pikepdf/qpdf test vectors include both inputs and an
    // encrypted page with a red rectangle and an encrypted URI string.
    // R5 and R6 also exercise xref and compressed object streams.
    for Vector {
        revision,
        user,
        owner,
        bytes,
    } in vectors("security-vectors.tsv")
    {
        assert!(
            matches!(Document::open(bytes.clone()), Err(Error::EncryptedPdf)),
            "revision {revision}"
        );
        let incorrect = [user.as_str(), &owner].concat();
        for password in [&incorrect, ""] {
            assert!(
                matches!(
                    Document::open_with_password(bytes.clone(), password),
                    Err(Error::EncryptedPdf)
                ),
                "revision {revision}"
            );
        }
        for password in [&user, &owner] {
            assert_decrypted(
                revision,
                Document::open_with_password(bytes.clone(), password),
            );
        }
    }
}

#[test]
fn a_file_with_only_an_owner_password_opens_without_one() {
    // The same page from PDFKit (R2 to R5) and @libpdf/core (R6), with an
    // empty user password and permissions that deny changes.
    for Vector {
        revision,
        user,
        owner,
        bytes,
    } in vectors("owner-password-vectors.tsv")
    {
        assert_eq!(user, "");
        let document = assert_decrypted(revision, Document::open(bytes.clone()));
        // It stays an encrypted file, which the viewer does not change.
        for changed in [document.filled_pdf(&[]), document.annotated_pdf(&[])] {
            assert!(
                matches!(changed, Err(Error::UnsupportedContent)),
                "revision {revision}"
            );
        }
        assert_decrypted(
            revision,
            Document::open_with_password(bytes.clone(), &owner),
        );
        assert!(
            matches!(
                Document::open_with_password(bytes, "incorrect"),
                Err(Error::EncryptedPdf)
            ),
            "revision {revision}"
        );
    }
}

struct Vector {
    revision: u8,
    user: String,
    owner: String,
    bytes: Vec<u8>,
}

/// One file for each revision of the standard security handler.
fn vectors(name: &str) -> Vec<Vector> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/viewer")
        .join(name);
    let vectors: Vec<_> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .skip(1)
        .map(|row| {
            let [revision, user, owner, pdf] =
                row.split('\t').collect::<Vec<_>>().try_into().unwrap();
            Vector {
                revision: revision.parse().unwrap(),
                user: user.to_owned(),
                owner: owner.to_owned(),
                bytes: decode(pdf),
            }
        })
        .collect();
    assert!(vectors.iter().map(|vector| vector.revision).eq(2..=6));
    vectors
}

/// The page of the vectors is readable: its paint and its link.
fn assert_decrypted(revision: u8, document: Result<Document, Error>) -> Document {
    let document = document.unwrap_or_else(|error| panic!("revision {revision}: {error:?}"));
    assert!(document.is_encrypted());
    assert_eq!(document.page_count(), 1);
    let frame = document.render_page(0, 1.0, None).unwrap();
    assert_eq!((frame.width(), frame.height()), (120, 80));
    let center = 4 * (40 * 120 + 60);
    assert_eq!(&frame.rgba()[center..center + 4], &[255, 0, 0, 255]);
    let content = document.page_content(0).unwrap();
    assert!(
        matches!(
            content.links.as_slice(),
            [link] if matches!(&link.destination,
                LinkDestination::Uri(uri) if uri.as_ref() == "https://example.test/receipt")
        ),
        "revision {revision}"
    );
    document
}

fn decode(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digit = |byte: u8| char::from(byte).to_digit(16).unwrap() as u8;
            (digit(pair[0]) << 4) | digit(pair[1])
        })
        .collect()
}
