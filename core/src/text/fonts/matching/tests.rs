use std::sync::Arc;

use super::MAX_CHAINS;
use crate::text::FontRegistry;
use crate::text::style::ParagraphStyle;

#[test]
fn chain_cache_evicts_the_least_recently_used_style() {
    let mut fonts = FontRegistry::default();
    // No engine has this id, so the thread's cache starts empty.
    fonts.publish_snapshot(u64::MAX, 0);
    let style = |index: usize| ParagraphStyle {
        font_size: 1.0 + index as f32,
        ..ParagraphStyle::default()
    };
    let chains: Vec<_> = (0..MAX_CHAINS)
        .map(|index| fonts.font_chain(&style(index)))
        .collect();
    // A hit makes the style the most recently used.
    assert!(Arc::ptr_eq(&fonts.font_chain(&style(5)), &chains[5]));
    // Two misses evict the two least recently used styles, 0 and 1.
    fonts.font_chain(&style(MAX_CHAINS));
    fonts.font_chain(&style(MAX_CHAINS + 1));
    for index in [5, 2, MAX_CHAINS - 1] {
        assert!(
            Arc::ptr_eq(&fonts.font_chain(&style(index)), &chains[index]),
            "style {index}"
        );
    }
    assert!(!Arc::ptr_eq(&fonts.font_chain(&style(0)), &chains[0]));
}
