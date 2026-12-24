//! The cache's bookkeeping (colocated, see 08 – Testing): hits by content,
//! the memory budget and least-recently-used eviction. Rendering with and
//! without the cache is compared through the public API in `tests/images.rs`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

use super::AssetCache;
use crate::assets::{Asset, Kind, raster, svg};
use crate::buffers::Buffers;
use crate::cancel::CancelToken;
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::text::{FontRegistry, RunCache, TextContext};

fn fixture(path: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/images")
        .join(path);
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// Loads `bytes` and counts the reads that were not cache hits.
fn load(cache: &AssetCache, bytes: Vec<u8>, reads: &Cell<usize>) -> Result<Asset, Error> {
    cache.load(Kind::Raster, 0, bytes, &Buffers::default(), |source| {
        reads.set(reads.get() + 1);
        let limits = Limits::default();
        let header = raster::header(&source, limits.max_image_pixels)?;
        raster::read(source, &header, &limits).map(|image| Asset::Raster(Arc::new(image)))
    })
}

fn same(a: &Asset, b: &Asset) -> bool {
    match (a, b) {
        (Asset::Raster(a), Asset::Raster(b)) => Arc::ptr_eq(a, b),
        (Asset::Svg(a), Asset::Svg(b)) => Arc::ptr_eq(a, b),
        (Asset::Pdf(a), Asset::Pdf(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

#[test]
fn equal_bytes_are_read_once() {
    let cache = AssetCache::new(super::DEFAULT_MAX_BYTES);
    let reads = Cell::new(0);
    let first = load(&cache, fixture("rgb.png"), &reads).expect("read");
    // Another buffer with the same bytes, as from a second render.
    let second = load(&cache, fixture("rgb.png"), &reads).expect("hit");
    assert_eq!(reads.get(), 1);
    assert!(same(&first, &second));
    let other = load(&cache, fixture("rgba.png"), &reads).expect("read");
    assert_eq!(reads.get(), 2);
    assert!(!same(&first, &other));
    assert_eq!(
        cache.bytes(),
        first.cost() + other.cost() + 2 * super::ENTRY_OVERHEAD
    );
}

#[test]
fn a_zero_budget_disables_the_cache() {
    let cache = AssetCache::new(0);
    let reads = Cell::new(0);
    load(&cache, fixture("rgb.png"), &reads).expect("read");
    load(&cache, fixture("rgb.png"), &reads).expect("read again");
    assert_eq!(reads.get(), 2);
    assert_eq!(cache.bytes(), 0);
}

#[test]
fn the_least_recently_used_entry_goes_first() {
    let reads = Cell::new(0);
    let cost = |path| {
        load(&AssetCache::new(0), fixture(path), &reads)
            .expect("read")
            .cost()
            + super::ENTRY_OVERHEAD
    };
    let (rgb, rgba, webp) = (cost("rgb.png"), cost("rgba.png"), cost("lossless.webp"));
    // Room for two of the three images.
    let cache = AssetCache::new(rgb + rgba + webp - rgb.min(rgba).min(webp));
    load(&cache, fixture("rgb.png"), &reads).expect("rgb");
    load(&cache, fixture("rgba.png"), &reads).expect("rgba");
    // A hit makes rgb the most recently used entry.
    load(&cache, fixture("rgb.png"), &reads).expect("rgb hit");
    reads.set(0);
    load(&cache, fixture("lossless.webp"), &reads).expect("webp");
    assert!(cache.bytes() <= rgb + rgba + webp - rgb.min(rgba).min(webp));
    load(&cache, fixture("rgb.png"), &reads).expect("rgb kept");
    assert_eq!(reads.get(), 1, "rgb stays cached");
    load(&cache, fixture("rgba.png"), &reads).expect("rgba evicted");
    assert_eq!(reads.get(), 2, "rgba was evicted");
}

#[test]
fn assets_larger_than_the_budget_are_not_kept() {
    let cache = AssetCache::new(16);
    let reads = Cell::new(0);
    load(&cache, fixture("rgba.png"), &reads).expect("read");
    load(&cache, fixture("rgba.png"), &reads).expect("read again");
    assert_eq!(reads.get(), 2);
    assert_eq!(cache.bytes(), 0);
}

#[test]
fn failed_reads_are_not_cached() {
    let cache = AssetCache::new(super::DEFAULT_MAX_BYTES);
    let reads = Cell::new(0);
    for _ in 0..2 {
        let Err(error) = load(&cache, b"not an image".to_vec(), &reads) else {
            panic!("unsupported");
        };
        assert_eq!(error.code(), ErrorCode::UnsupportedImage);
    }
    assert_eq!(reads.get(), 2);
    assert_eq!(cache.bytes(), 0);
}

#[test]
fn svgs_are_kept_per_font_generation() {
    let cache = AssetCache::new(super::DEFAULT_MAX_BYTES);
    let (fonts, runs, limits, cancel) = (
        FontRegistry::default(),
        RunCache::new(0),
        Limits::default(),
        CancelToken::new(),
    );
    let text = TextContext {
        fonts: &fonts,
        runs: &runs,
        limits: &limits,
        cancel: &cancel,
        progress: &crate::progress::NO_PROGRESS,
        hyphenation: None,
    };
    let reads = Cell::new(0);
    // Without fonts the chart's text fails to shape; a shape-only SVG.
    let markup = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="5" height="5"/></svg>"#;
    let svg = |generation: u64| {
        cache
            .load(
                Kind::Svg,
                generation,
                markup.to_vec(),
                &Buffers::default(),
                |source| {
                    reads.set(reads.get() + 1);
                    svg::read(&source, text, limits.max_total_image_pixels)
                        .map(|svg| Asset::Svg(Arc::new(svg)))
                },
            )
            .expect("svg")
    };
    let raster = load(&cache, fixture("rgb.png"), &reads).expect("raster");
    svg(0);
    svg(0);
    assert_eq!(reads.get(), 2);

    // A registration drops the SVGs parsed with the old fonts, not images.
    cache.fonts_changed(1);
    assert_eq!(cache.bytes(), raster.cost() + super::ENTRY_OVERHEAD);
    assert!(same(
        &load(&cache, fixture("rgb.png"), &reads).expect("hit"),
        &raster
    ));
    assert_eq!(reads.get(), 2);

    // A render that still has the old fonts parses its SVG, but never
    // stores it for later renders.
    svg(0);
    svg(0);
    assert_eq!(reads.get(), 4);
    svg(1);
    svg(1);
    assert_eq!(reads.get(), 5);
}

#[test]
fn empty_entries_use_budget_and_hash_collisions_keep_their_own_bytes() {
    use super::{ENTRY_OVERHEAD, Key};
    let cache = AssetCache::new(ENTRY_OVERHEAD + 1);
    let insert = |key, bytes: Vec<u8>| {
        let source = Arc::new(bytes);
        cache.insert(key, Arc::clone(&source), Asset::File(source))
    };
    let empty = Key::new(Kind::File, 0, 1, 0);
    insert(empty, vec![]);
    assert_eq!(cache.bytes(), ENTRY_OVERHEAD);
    let nonempty = Key::new(Kind::File, 0, 1, 1);
    insert(nonempty, vec![1]);
    let Asset::File(other) = insert(nonempty, vec![2]) else {
        panic!("attachment")
    };
    assert_eq!(other.as_slice(), &[2]);
    assert!(cache.find(nonempty, &[1]).is_some());
    assert!(cache.find(nonempty, &[2]).is_none());
    assert!(cache.find(empty, &[]).is_none());
    assert_eq!(cache.bytes(), ENTRY_OVERHEAD + 1);
}

#[test]
fn a_warm_hit_does_not_wait_for_the_eviction_lock() {
    use std::{sync::mpsc, time::Duration};

    let cache = AssetCache::new(super::DEFAULT_MAX_BYTES);
    let bytes = fixture("rgb.png");
    load(&cache, bytes.clone(), &Cell::new(0)).expect("seed the cache");
    let key = cache.key(Kind::Raster, 0, &bytes).expect("cache key");
    std::thread::scope(|scope| {
        let writer = cache.budget.lock().expect("lock the eviction state");
        let (found, result) = mpsc::channel();
        let cache = &cache;
        scope.spawn(move || found.send(cache.find(key, &bytes).is_some()));
        let hit = result.recv_timeout(Duration::from_secs(5));
        drop(writer);
        assert!(hit.expect("the hit completes while the writer holds the lock"));
    });
}
