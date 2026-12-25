use super::*;

fn style(font: usize) -> StyleKey {
    StyleKey {
        font: font as u128,
        linear: [0; 4],
        even_odd: false,
    }
}

#[test]
fn a_page_takes_a_limited_number_of_glyphs() {
    let mut masks = GlyphMasks::default();
    for index in 0..MAX_PAGE_GLYPHS {
        assert_eq!(masks.style(style(index)), Some(index as u32));
        assert!(masks.admit());
    }
    assert!(!masks.admit());
    assert_eq!(masks.style(style(MAX_PAGE_GLYPHS)), None);
    assert_eq!(masks.style(style(7)), Some(7));
    assert_eq!(masks.styles.len(), MAX_PAGE_GLYPHS);

    // The next page starts over instead of keeping them.
    let mut next = masks.next_page();
    assert!(next.styles.is_empty());
    assert_eq!(next.style(style(7)), Some(0));
    assert!(next.admit());
}

#[test]
fn styles_count_toward_the_memory_of_the_next_page() {
    let mut masks = GlyphMasks::default();
    let kept = MAX_MASK_BYTES / size_of::<(StyleKey, u32)>();
    for index in 0..kept {
        masks.style(style(index));
    }
    let mut masks = masks.next_page();
    assert_eq!(masks.styles.len(), kept);
    masks.style(style(kept));
    assert!(masks.next_page().styles.is_empty());
}
