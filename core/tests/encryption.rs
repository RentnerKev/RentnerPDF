//! Every document of the corpus, encrypted: the viewer opens it with its
//! passwords only and draws the same pages.
#![cfg(feature = "viewer")]

mod common;

use common::{CorpusDocument, corpus_documents, documents_engine};
use rentnerpdf::viewer::{Document, Error};
use rentnerpdf::{Engine, ErrorCode, PdfEncryption, Permissions};

const USER: &str = "öffnen";
const OWNER: &str = "ändern";

/// The seed is a new one for each file, as in an application.
fn protect(engine: &Engine, pdf: Vec<u8>, file: usize) -> Result<Vec<u8>, rentnerpdf::Error> {
    let seed = [u8::try_from(file).expect("a small corpus"); 32];
    let encryption = PdfEncryption::new(pdf, USER, OWNER, seed)
        .with_permissions(Permissions::ALL.without(Permissions::COPY));
    engine.encrypt_pdf(encryption)
}

fn check(engine: &Engine, file: usize, document: &CorpusDocument) -> bool {
    let name = &document.name;
    let pdf = engine.render(document.input()).expect("renders");
    let protected = match protect(engine, pdf.clone(), file) {
        Ok(protected) => protected,
        Err(error) => {
            // Only PDF/A forbids it.
            assert_eq!(
                error.code(),
                ErrorCode::StandardViolation,
                "{name}: {error}"
            );
            return false;
        }
    };
    assert!(
        matches!(Document::open(protected.clone()), Err(Error::EncryptedPdf)),
        "{name}: opens without a password"
    );
    let plain = Document::open(pdf).expect("a PDF");
    for password in [USER, OWNER] {
        let opened = Document::open_with_password(protected.clone(), password)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(opened.page_count(), plain.page_count(), "{name}");
        let last = plain.page_count() - 1;
        let pixels = |document: &Document| {
            let page = document.render_page(last, 0.5, None);
            page.expect("a page").rgba().to_vec()
        };
        assert!(pixels(&opened) == pixels(&plain), "{name}: another page");
    }
    true
}

#[test]
fn the_corpus_looks_the_same_with_its_password() {
    let engine = documents_engine();
    let documents = corpus_documents();
    let protected = documents
        .iter()
        .enumerate()
        .filter(|(file, document)| check(&engine, *file, document))
        .count();
    assert!(
        protected * 2 > documents.len(),
        "{protected} of {} documents",
        documents.len()
    );
}
