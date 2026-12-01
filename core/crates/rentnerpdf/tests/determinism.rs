//! Determinism (08 – Testing): the same input and fonts produce
//! byte-identical PDFs across repeated renders, separate engines and threads.
//! Across platforms, CI renders the corpus with
//! `examples/render-documents.rs` on Linux and Windows and compares
//! the SHA-256 hashes of the files.

mod common;

use common::{corpus_documents, documents_engine};

const REPEATS: usize = 3;
const THREADS: usize = 4;

#[test]
fn repeated_renders_with_one_engine_are_byte_identical() {
    let engine = documents_engine();
    for document in corpus_documents() {
        let first = engine.render(document.input()).expect("renders");
        for _ in 1..REPEATS {
            assert!(
                engine.render(document.input()).expect("renders") == first,
                "{}: a repeated render differs",
                document.name
            );
        }
    }
}

#[test]
fn separate_engines_produce_identical_bytes() {
    let first = documents_engine();
    let second = documents_engine();
    for document in corpus_documents() {
        assert!(
            first.render(document.input()).expect("renders")
                == second.render(document.input()).expect("renders"),
            "{}: two engines with the same fonts disagree",
            document.name
        );
    }
}

#[test]
fn concurrent_renders_on_one_engine_produce_identical_bytes() {
    let engine = documents_engine();
    let documents = corpus_documents();
    let expected: Vec<Vec<u8>> = documents
        .iter()
        .map(|document| engine.render(document.input()).expect("renders"))
        .collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..THREADS)
            .map(|thread| {
                let engine = &engine;
                let documents = &documents;
                // Each thread starts at another document, so different
                // documents render at the same time.
                scope.spawn(move || {
                    (0..documents.len())
                        .map(|offset| {
                            let index = (thread + offset) % documents.len();
                            (
                                index,
                                engine.render(documents[index].input()).expect("renders"),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for handle in handles {
            for (index, pdf) in handle.join().expect("render thread") {
                assert!(
                    pdf == expected[index],
                    "{}: a concurrent render differs",
                    documents[index].name
                );
            }
        }
    });
}

#[test]
fn renders_carry_no_time_or_random_identifiers() {
    let engine = documents_engine();
    for document in corpus_documents() {
        let pdf = engine.render(document.input()).expect("renders");
        let text = String::from_utf8_lossy(&pdf);
        // A date only appears when the document sets one: the creation date
        // it gives (navigation: 2026-12-01T09:00:00+01:00), never the clock.
        if String::from_utf8_lossy(&document.ir).contains("\"creationDate\"") {
            assert!(
                text.contains("/CreationDate(D:20261201090000+01'00)"),
                "{}: the PDF has the document's creation date",
                document.name
            );
            continue;
        }
        for key in [
            "/CreationDate",
            "/ModDate",
            "xmp:CreateDate",
            "xmp:ModifyDate",
        ] {
            assert!(
                !text.contains(key),
                "{}: the PDF contains {key}",
                document.name
            );
        }
    }
}
