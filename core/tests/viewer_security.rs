#![cfg(feature = "viewer")]

use rentnerpdf::viewer::{Document, Error, LinkDestination};

#[test]
fn password_authenticates_the_standard_security_revisions() {
    // Independent pikepdf/qpdf test vectors include both inputs and an
    // encrypted page with a red rectangle and an encrypted URI string.
    // R5 and R6 also exercise xref and compressed object streams.
    let corpus_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/viewer/security-vectors.tsv");
    let corpus = std::fs::read_to_string(corpus_path).unwrap();
    let mut vectors = corpus.lines().skip(1);
    for expected in 2..=6 {
        let row = vectors.next().unwrap();
        let [revision, user, owner, fixture] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        assert_eq!(revision.parse::<u8>().unwrap(), expected);
        let bytes = decode(fixture);
        assert!(
            matches!(Document::open(bytes.clone()), Err(Error::EncryptedPdf)),
            "revision {revision}"
        );
        let incorrect = [user, owner].concat();
        assert!(
            matches!(
                Document::open_with_password(bytes.clone(), &incorrect),
                Err(Error::EncryptedPdf)
            ),
            "revision {revision}"
        );
        for password in [user, owner] {
            let document = Document::open_with_password(bytes.clone(), password)
                .unwrap_or_else(|error| panic!("revision {revision}: {error:?}"));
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
        }
    }
    assert!(vectors.next().is_none());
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
