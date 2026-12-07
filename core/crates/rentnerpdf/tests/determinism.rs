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
fn cached_font_subsets_preserve_document_specific_glyph_mapping() {
    let reused = documents_engine();
    for text in ["ABCD", "ABCD", "DCBA", "ABCE", "ABCD"] {
        let input = format!(
            r#"{{"v":1,"pages":[{{"size":"A4","children":[{{"t":"text","text":"{text}"}}]}}]}}"#
        );
        let expected = documents_engine().render(&input).expect("cold render");
        assert!(reused.render(&input).expect("reused font") == expected);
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

#[test]
fn reusable_svg_resources_follow_placement_order() -> Result<(), rentnerpdf::Error> {
    let svg = |separation| {
        let paths: String = (0..64)
            .map(|index| {
                let x = index % 8 * separation;
                let y = index / 8 * 12;
                format!(r#"<path d="M{x} {y}l2 0 2 7 -4 -1Z"/>"#)
            })
            .collect();
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">{paths}</svg>"#)
            .into_bytes()
    };
    let assets = [svg(10), svg(12)];
    let page = r#"{"children":[{"t":"svg","asset":1},{"t":"svg","asset":0}]}"#;
    let run = |engine: &Engine, pages: &[&str]| {
        let json = format!(r#"{{"v":1,"pages":[{}]}}"#, pages.join(","));
        engine.render(RenderInput::new(json.as_bytes()).with_assets(assets.to_vec()))
    };
    let forms = |pdf: &[u8]| {
        String::from_utf8_lossy(pdf)
            .matches("/Subtype/Form")
            .count()
    };
    let reference = documents_engine_with(threads(1), CacheOptions::default());
    assert_eq!(forms(&run(&reference, &[page])?), 0);
    let pages = [page; 4];
    let expected = run(&reference, &pages)?;
    assert_eq!(forms(&expected), 2);
    for count in 2..=8 {
        let engine = documents_engine_with(threads(count), CacheOptions::default());
        assert!(run(&engine, &pages)? == expected, "thread count {count}");
        assert!(
            run(&engine, &pages)? == expected,
            "warm thread count {count}"
        );
    }
    Ok(())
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
    for count in 2..=8 {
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
        // Runs are cached from their second occurrence: the second render
        // caches what the first one saw, the third finds every run.
        let warm = render(&cached, &input);
        let before = cached.stats();
        let hot = render(&cached, &input);
        let after = cached.stats();
        for (state, pdf) in [("cold", cold), ("warm", warm), ("hot", hot)] {
            assert!(
                pdf == expected,
                "{}: a {state} cache changes the bytes",
                input.0
            );
        }
        assert!(
            render(&thrashed, &input) == expected,
            "{}: evictions change the bytes",
            input.0
        );
        assert_eq!(
            after.shaped_run_misses, before.shaped_run_misses,
            "{}: the third render found every run",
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
    // The repeated label is cached on its second occurrence and found from
    // the third on, within the first render.
    assert!(cold.shaped_runs > 0);
    assert!(cold.shaped_run_hits > 0);
    // The second render caches the runs the first one saw once.
    assert!(engine.render(&json).expect("renders") == first);
    let warm = engine.stats();
    assert!(warm.shaped_runs > cold.shaped_runs);
    assert!(engine.render(&json).expect("renders") == first);
    let hot = engine.stats();
    assert_eq!(
        hot.shaped_run_misses, warm.shaped_run_misses,
        "the third render shaped no run again"
    );
    assert_eq!(hot.renders_active, 0);
}
