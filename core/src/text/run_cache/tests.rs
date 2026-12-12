//! The run cache's bookkeeping (colocated, see 08 – Testing): keys,
//! generations and the bound. That cached shaping renders the same bytes is
//! checked through the public API in `tests/determinism.rs`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::str::FromStr;

use crate::text::shaper::Language;

use super::{
    Bucket, Entry, Generation, Lookup, MAX_CACHED_RUN_BYTES, PaddedShard, RawGlyph, RunCache,
    RunKey, context_after, context_before,
};
use crate::text::fonts::Variation;
use crate::text::{FontId, NumericSpacing, NumericVariants};

static DEFAULT_INSTANCE: Variation = Variation::DEFAULT;

fn key<'a>(text: &'a str, language: Option<&'a Language>) -> RunKey<'a> {
    RunKey {
        font: FontId::from_index(0),
        variation: &DEFAULT_INSTANCE,
        rtl: false,
        vertical: false,
        script: *b"Latn",
        language,
        ligatures: true,
        numeric: NumericVariants::default(),
        text,
        pre: "",
        post: "",
    }
}

/// The cached glyphs of `key`, if any.
fn get(cache: &RunCache, key: &RunKey<'_>) -> Option<Vec<RawGlyph>> {
    match cache.lookup(key) {
        Lookup::Hit(glyphs) => Some(glyphs.to_vec()),
        Lookup::Miss(_) => None,
    }
}

/// Shapes `key` as the shaper does: a lookup, then an offer of the glyphs.
fn shape(cache: &RunCache, key: &RunKey<'_>, glyphs: &[RawGlyph]) {
    if let Lookup::Miss(Some(hash)) = cache.lookup(key) {
        cache.insert(hash, key, glyphs);
    }
}

/// Shapes `key` twice: the doorkeeper admits it on the second offer.
fn admit(cache: &RunCache, key: &RunKey<'_>, glyphs: &[RawGlyph]) {
    shape(cache, key, glyphs);
    shape(cache, key, glyphs);
}

fn glyphs(id: u32) -> Vec<RawGlyph> {
    vec![RawGlyph {
        id,
        cluster: 0,
        advance: 500,
        x_offset: 0,
        y_offset: 0,
    }]
}

#[test]
fn colliding_keys_share_a_bucket_only_while_both_are_present() {
    let first = key("first", None);
    let second = key("second", None);
    let mut generation = Generation::default();
    for (key, id) in [(first, 1), (second, 2)] {
        generation.push(
            7,
            Entry {
                key: key.to_stored(),
                glyphs: glyphs(id).into(),
            },
        );
    }
    assert!(matches!(generation.buckets.get(&7), Some(Bucket::Many(_))));
    assert_eq!(generation.take(7, &second).expect("second").glyphs[0].id, 2);
    assert!(matches!(generation.buckets.get(&7), Some(Bucket::One(_))));
    assert!(generation.find(7, &second).is_none());
    assert_eq!(generation.take(7, &first).expect("first").glyphs[0].id, 1);
    assert!(generation.buckets.is_empty());
    assert_eq!(generation.len, 0);
    assert_eq!(align_of::<PaddedShard>(), 64);
}

#[test]
fn a_run_is_found_by_every_input_of_shaping() {
    let cache = RunCache::new(64);
    let german = Language::from_str("de").expect("language");
    let base = key("Summe", None);
    admit(&cache, &base, &glyphs(1));
    assert_eq!(get(&cache, &base), Some(glyphs(1)));

    let variants = [
        RunKey {
            font: FontId::from_index(1),
            ..base
        },
        RunKey { rtl: true, ..base },
        RunKey {
            vertical: true,
            ..base
        },
        RunKey {
            script: *b"Grek",
            ..base
        },
        RunKey {
            language: Some(&german),
            ..base
        },
        RunKey {
            ligatures: false,
            ..base
        },
        RunKey {
            numeric: NumericVariants {
                spacing: NumericSpacing::Tabular,
                ..NumericVariants::default()
            },
            ..base
        },
        RunKey {
            text: "Summen",
            ..base
        },
        RunKey { pre: "a", ..base },
        RunKey { post: "a", ..base },
        // The run and its context are kept in one string; moving a
        // character across the boundary is another key.
        RunKey {
            pre: "S",
            text: "umme",
            ..base
        },
    ];
    for variant in &variants {
        assert!(get(&cache, variant).is_none());
    }
    let stats = cache.stats();
    // Admitting took two misses.
    assert_eq!((stats.entries, stats.hits), (1, 1));
    assert_eq!(
        stats.misses,
        2 + u64::try_from(variants.len()).expect("small")
    );
}

#[test]
fn stored_key_matches_only_the_original_context_boundaries() {
    let original = RunKey {
        pre: "ä",
        post: "é",
        ..key("run", None)
    };
    let stored = original.to_stored();
    assert!(original.matches(&stored));
    // Both alternatives concatenate to the same bytes. Compare within
    // a hash bucket to exercise the equality check independently of hashing.
    let variants = [
        RunKey {
            pre: "",
            text: "ärun",
            ..original
        },
        RunKey {
            text: "runé",
            post: "",
            ..original
        },
    ];
    for variant in variants {
        assert_eq!(variant.to_stored().text, stored.text);
        assert!(!variant.matches(&stored));
    }
}

#[test]
fn the_cache_holds_at_most_its_bound() {
    for max in [1, 2, 3, 31, 32, 100, 1_000] {
        let cache = RunCache::new(max);
        let texts: Vec<String> = (0..max * 3).map(|index| format!("run {index}")).collect();
        for text in &texts {
            admit(&cache, &key(text, None), &glyphs(1));
            assert!(cache.stats().entries <= max, "bound {max}");
        }
        // The last run admitted is always found.
        let last = texts.last().expect("texts");
        assert!(get(&cache, &key(last, None)).is_some(), "bound {max}");
    }
}

#[test]
fn a_used_run_survives_a_generation() {
    let cache = RunCache::new(4);
    admit(&cache, &key("kept", None), &glyphs(1));
    for index in 0..8 {
        // Using the run moves it into the young generation again.
        assert!(get(&cache, &key("kept", None)).is_some(), "round {index}");
        admit(&cache, &key(&format!("other {index}"), None), &glyphs(2));
    }
    assert!(get(&cache, &key("other 0", None)).is_none());
}

#[test]
fn a_zero_bound_and_long_runs_are_not_cached() {
    let disabled = RunCache::new(0);
    admit(&disabled, &key("Summe", None), &glyphs(1));
    assert!(get(&disabled, &key("Summe", None)).is_none());
    assert_eq!(disabled.stats().entries, 0);

    let cache = RunCache::new(64);
    let long = "x".repeat(MAX_CACHED_RUN_BYTES + 1);
    admit(&cache, &key(&long, None), &glyphs(1));
    assert!(get(&cache, &key(&long, None)).is_none());
    let exact = "x".repeat(MAX_CACHED_RUN_BYTES);
    admit(&cache, &key(&exact, None), &glyphs(1));
    assert!(get(&cache, &key(&exact, None)).is_some());
}

#[test]
fn a_run_is_cached_from_its_second_occurrence() {
    let cache = RunCache::new(64);
    shape(&cache, &key("once", None), &glyphs(1));
    assert!(get(&cache, &key("once", None)).is_none());
    assert_eq!(cache.stats().entries, 0);
    shape(&cache, &key("once", None), &glyphs(1));
    assert_eq!(get(&cache, &key("once", None)), Some(glyphs(1)));
}

#[test]
fn context_is_cut_to_five_characters() {
    assert_eq!(context_before("Straße und Weg "), " Weg ");
    assert_eq!(context_before("ßüö"), "ßüö");
    assert_eq!(context_before(""), "");
    assert_eq!(context_after(" مرحبا بالعالم"), " مرحب");
    assert_eq!(context_after("ab"), "ab");
    assert_eq!(context_after(""), "");
}
