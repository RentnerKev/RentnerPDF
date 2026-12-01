//! Determinism (08 – Testing): the same input and fonts produce
//! byte-identical PDFs across repeated renders, separate engines, threads,
//! engine thread counts and cache states (cold, warm, disabled, thrashing).
//! Across platforms, CI renders the corpus with
//! `examples/render-documents.rs` on Linux and Windows and compares
//! the SHA-256 hashes of the files.

mod common;

use std::num::NonZeroUsize;

use common::{corpus_documents, documents_engine, documents_engine_with, long_document};
use rentnerpdf::{CacheOptions, Engine, RenderInput, Threads};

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

fn threads(count: usize) -> Threads {
    Threads::Count(NonZeroUsize::new(count).expect("at least one thread"))
}

/// The corpus documents and a long document whose paragraphs are shaped in
/// parallel, as `(name, IR, assets)`.
fn inputs() -> Vec<(String, Vec<u8>, Vec<Vec<u8>>)> {
    let mut inputs: Vec<_> = corpus_documents()
        .into_iter()
        .map(|document| {
            let input = document.input();
            (
                document.name.clone(),
                input.ir().to_vec(),
                input.assets().to_vec(),
            )
        })
        .collect();
    inputs.push((
        "long document".to_owned(),
        long_document(600).into_bytes(),
        Vec::new(),
    ));
    inputs
}

fn render(engine: &Engine, (_, ir, assets): &(String, Vec<u8>, Vec<Vec<u8>>)) -> Vec<u8> {
    engine
        .render(RenderInput::new(ir).with_assets(assets.clone()))
        .expect("renders")
}

#[test]
fn every_thread_count_produces_identical_bytes() {
    let inputs = inputs();
    let sequential = documents_engine_with(threads(1), CacheOptions::default());
    let expected: Vec<Vec<u8>> = inputs
        .iter()
        .map(|input| render(&sequential, input))
        .collect();
    for count in [2, 3, 8] {
        let engine = documents_engine_with(threads(count), CacheOptions::default());
        assert_eq!(engine.threads(), count);
        for (input, expected) in inputs.iter().zip(&expected) {
            assert!(
                render(&engine, input) == *expected,
                "{}: {count} threads render other bytes than one",
                input.0
            );
        }
    }
}

#[test]
fn cold_warm_disabled_and_thrashing_caches_produce_identical_bytes() {
    let disabled = CacheOptions {
        max_image_bytes: 0,
        max_shaped_runs: 0,
    };
    // Three runs and 1 KiB of images: entries are evicted all the time.
    let thrashing = CacheOptions {
        max_image_bytes: 1024,
        max_shaped_runs: 3,
    };
    let uncached = documents_engine_with(threads(2), disabled);
    let thrashed = documents_engine_with(threads(2), thrashing);
    for input in inputs() {
        let expected = render(&uncached, &input);
        // A fresh engine per document: its first render has a cold cache,
        // large enough for every run of the 10,000-row data table.
        let cached = documents_engine_with(
            threads(2),
            CacheOptions {
                max_shaped_runs: 1 << 20,
                ..CacheOptions::default()
            },
        );
        let cold = render(&cached, &input);
        let warm = render(&cached, &input);
        let stats = cached.stats();
        assert!(
            cold == expected,
            "{}: a cold cache changes the bytes",
            input.0
        );
        assert!(
            warm == expected,
            "{}: a warm cache changes the bytes",
            input.0
        );
        assert!(
            render(&thrashed, &input) == expected,
            "{}: evictions change the bytes",
            input.0
        );
        // The warm render found every run of the cold one.
        assert!(
            stats.shaped_run_hits >= stats.shaped_run_misses,
            "{}",
            input.0
        );
    }
    let stats = uncached.stats();
    assert_eq!(
        (
            stats.shaped_runs,
            stats.shaped_run_hits,
            stats.image_cache_bytes
        ),
        (0, 0, 0)
    );
    assert!(thrashed.stats().shaped_runs <= 3);
}

#[test]
fn the_warm_render_of_a_long_document_takes_its_runs_from_the_cache() {
    let engine = documents_engine_with(threads(4), CacheOptions::default());
    let json = long_document(600);
    let first = engine.render(&json).expect("renders");
    let cold = engine.stats();
    assert!(cold.shaped_runs > 0);
    // Labels and amounts repeat within the document already.
    assert!(cold.shaped_run_hits > 0);
    assert!(engine.render(&json).expect("renders") == first);
    let warm = engine.stats();
    assert_eq!(
        warm.shaped_run_misses, cold.shaped_run_misses,
        "the second render shaped no run again"
    );
    assert_eq!(warm.renders_active, 0);
}
