//! Bidi helpers around `unicode-bidi`'s levels (UAX #9): the base direction
//! of a text from its first strong character (rules P2/P3, `dir="auto"`)
//! and the visual order of a line's runs (rule L2). Levels themselves are
//! resolved per bidi paragraph in `analysis`; lines break in logical order
//! and are reordered here afterwards.

use icu_properties::CodePointMapData;
use icu_properties::props::BidiClass;

use super::style::TextDirection;

/// The direction of the first strong character of `text` (UAX #9 P2/P3):
/// `Rtl` for Hebrew, Arabic and other right-to-left letters, `Ltr` for
/// left-to-right letters, `None` without a strong character. Isolates
/// (`U+2066`–`U+2069`) and their content are skipped, as P2 requires.
pub(crate) fn first_strong_direction(text: &str) -> Option<TextDirection> {
    let classes = CodePointMapData::<BidiClass>::new();
    let mut isolates = 0usize;
    for c in text.chars() {
        match classes.get(c) {
            BidiClass::LeftToRightIsolate
            | BidiClass::RightToLeftIsolate
            | BidiClass::FirstStrongIsolate => isolates += 1,
            BidiClass::PopDirectionalIsolate => isolates = isolates.saturating_sub(1),
            BidiClass::LeftToRight if isolates == 0 => return Some(TextDirection::Ltr),
            BidiClass::RightToLeft | BidiClass::ArabicLetter if isolates == 0 => {
                return Some(TextDirection::Rtl);
            }
            _ => {}
        }
    }
    None
}

/// UAX #9 rule L2: from the highest level down to the lowest odd level,
/// reverse every maximal sequence at that level or higher. Returns the
/// indices of `levels` (one per run fragment of a line, in logical order)
/// in visual order.
pub(crate) fn visual_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let (Some(&highest), Some(&lowest)) = (levels.iter().max(), levels.iter().min()) else {
        return order;
    };
    let lowest_odd = lowest | 1;
    let mut level = highest;
    while level >= lowest_odd {
        let mut start = 0;
        while start < order.len() {
            if levels[order[start]] < level {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < order.len() && levels[order[end]] >= level {
                end += 1;
            }
            order[start..end].reverse();
            start = end;
        }
        level -= 1;
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_strong_character_decides() {
        assert_eq!(
            first_strong_direction("123 שלום abc"),
            Some(TextDirection::Rtl)
        );
        assert_eq!(
            first_strong_direction("(Hallo) مرحبا"),
            Some(TextDirection::Ltr)
        );
        assert_eq!(first_strong_direction("123 – 456"), None);
        // An isolate's content does not count.
        assert_eq!(
            first_strong_direction("\u{2067}abc\u{2069} שלום"),
            Some(TextDirection::Rtl)
        );
    }

    #[test]
    fn reordering_reverses_runs_by_level() {
        assert_eq!(visual_order(&[0, 0, 0]), [0, 1, 2]);
        assert_eq!(visual_order(&[1, 1, 1]), [2, 1, 0]);
        // Digits (level 2) inside right-to-left text keep their own order.
        assert_eq!(visual_order(&[1, 2, 1]), [2, 1, 0]);
        assert_eq!(visual_order(&[1, 2, 2, 1]), [3, 1, 2, 0]);
        // A right-to-left phrase inside left-to-right text.
        assert_eq!(visual_order(&[0, 1, 1, 0]), [0, 2, 1, 3]);
    }
}
