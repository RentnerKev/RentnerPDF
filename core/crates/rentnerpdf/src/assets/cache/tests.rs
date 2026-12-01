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
use crate::assets::{Asset, Kind, raster};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

fn fixture(path: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures/images")
        .join(path);
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// Loads `bytes` and counts the reads that were not cache hits.
fn load(cache: &AssetCache, bytes: Vec<u8>, reads: &Cell<usize>) -> Result<Asset, Error> {
    cache.load(Kind::Raster, bytes, |source| {
        reads.set(reads.get() + 1);
        raster::read(source, &Limits::default()).map(|image| Asset::Raster(Arc::new(image)))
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
    assert_eq!(cache.bytes(), first.cost() + other.cost());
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
