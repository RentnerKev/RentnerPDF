//! The run cache's bookkeeping (colocated, see 08 – Testing): keys,
//! generations and the bound. That cached shaping renders the same bytes is
//! checked through the public API in `tests/determinism.rs`.

use std::str::FromStr;

use harfrust::Language;

use super::{MAX_CACHED_RUN_BYTES, RawGlyph, RunCache, RunKey, context_after, context_before};
use crate::text::FontId;

fn key<'a>(text: &'a str, language: Option<&'a Language>) -> RunKey<'a> {
    RunKey {
        font: FontId::from_index(0),
        rtl: false,
        script: *b"Latn",
        language,
        ligatures: true,
        text,
        pre: "",
        post: "",
    }
}

fn glyphs(id: u32) -> Vec<RawGlyph> {
    vec![RawGlyph {
        id,
        cluster: 0,
        x_advance: 500,
        x_offset: 0,
        y_offset: 0,
    }]
}

#[test]
fn a_run_is_found_by_every_input_of_shaping() {
    let cache = RunCache::new(64);
    let german = Language::from_str("de").expect("language");
    let base = key("Summe", None);
    cache.insert(&base, &glyphs(1));
    assert_eq!(cache.get(&base).as_deref(), Some(glyphs(1).as_slice()));

    let variants = [
        RunKey {
            font: FontId::from_index(1),
            ..base
        },
        RunKey { rtl: true, ..base },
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
        assert!(cache.get(variant).is_none());
    }
    let stats = cache.stats();
    assert_eq!((stats.entries, stats.hits), (1, 1));
    assert_eq!(stats.misses, u64::try_from(variants.len()).expect("small"));
}

#[test]
fn the_cache_holds_at_most_its_bound() {
    for max in [1, 2, 3, 31, 32, 100, 1_000] {
        let cache = RunCache::new(max);
        let texts: Vec<String> = (0..max * 3).map(|index| format!("run {index}")).collect();
        for text in &texts {
            cache.insert(&key(text, None), &glyphs(1));
            assert!(cache.stats().entries <= max, "bound {max}");
        }
        // The last run inserted is always found.
        let last = texts.last().expect("texts");
        assert!(cache.get(&key(last, None)).is_some(), "bound {max}");
    }
}

#[test]
fn a_used_run_survives_a_generation() {
    let cache = RunCache::new(4);
    cache.insert(&key("kept", None), &glyphs(1));
    for index in 0..8 {
        // Using the run moves it into the young generation again.
        assert!(cache.get(&key("kept", None)).is_some(), "round {index}");
        cache.insert(&key(&format!("other {index}"), None), &glyphs(2));
    }
    assert!(cache.get(&key("other 0", None)).is_none());
}

#[test]
fn a_zero_bound_and_long_runs_are_not_cached() {
    let disabled = RunCache::new(0);
    disabled.insert(&key("Summe", None), &glyphs(1));
    assert!(disabled.get(&key("Summe", None)).is_none());
    assert_eq!(disabled.stats().entries, 0);

    let cache = RunCache::new(64);
    let long = "x".repeat(MAX_CACHED_RUN_BYTES + 1);
    cache.insert(&key(&long, None), &glyphs(1));
    assert!(cache.get(&key(&long, None)).is_none());
    let exact = "x".repeat(MAX_CACHED_RUN_BYTES);
    cache.insert(&key(&exact, None), &glyphs(1));
    assert!(cache.get(&key(&exact, None)).is_some());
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
