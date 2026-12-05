//! Bidirectional text (UAX #9): the embedding levels of every character
//! and the bidi paragraphs of a text ([`algorithm`] on ICU's character
//! [`data`]), the base direction of a text from its first strong
//! character (rules P2/P3, `dir="auto"`) and the visual order of a line's
//! runs (rule L2). Lines break in logical order and are reordered here
//! afterwards.

mod algorithm;
mod data;

use std::ops::Range;

use icu_properties::CodePointMapData;
use icu_properties::props::BidiClass;

use super::style::TextDirection;
use algorithm::Class;

/// The embedding level of every character of `chars` (one per character)
/// and its bidi paragraphs, which end after each paragraph separator:
/// their character ranges and levels. `direction` sets every paragraph's
/// level; `Auto` takes it from the paragraph's first strong character.
pub(crate) fn resolve_levels(
    chars: &[char],
    direction: TextDirection,
    levels: &mut Vec<u8>,
) -> Vec<(Range<usize>, u8)> {
    if direction != TextDirection::Rtl
        && let Some(paragraphs) = left_to_right_paragraphs(chars)
    {
        levels.clear();
        levels.resize(chars.len(), 0);
        return paragraphs;
    }
    let default = match direction {
        TextDirection::Auto => None,
        TextDirection::Ltr => Some(0),
        TextDirection::Rtl => Some(1),
    };
    let classes: Vec<Class> = chars.iter().map(|&c| data::class(c)).collect();
    let mut paragraphs = Vec::new();
    algorithm::resolve(
        &classes,
        &|index| chars.get(index).and_then(|&c| data::bracket(c)),
        default,
        levels,
        &mut paragraphs,
    );
    paragraphs
        .into_iter()
        .map(|paragraph| (paragraph.chars, paragraph.level))
        .collect()
}

pub(super) fn is_ascii_paragraph_separator(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r' | 0x1c..=0x1e)
}

/// Paragraphs whose levels all resolve to zero under P1–I2.
fn left_to_right_paragraphs(chars: &[char]) -> Option<Vec<(Range<usize>, u8)>> {
    let mut paragraphs = Vec::new();
    let mut start = 0;
    for (index, &c) in chars.iter().enumerate() {
        let class = match c {
            c if c.is_ascii() => {
                if !is_ascii_paragraph_separator(c as u8) {
                    continue;
                }
                Class::B
            }
            // LRM has class L. Other Bidi_Control characters are rejected
            // by their directional classes.
            '\u{200E}' => return None,
            c => data::class(c),
        };
        if !class.permits_level_zero() {
            return None;
        }
        if class == Class::B {
            let end = index + 1;
            paragraphs.push((start..end, 0));
            start = end;
        }
    }
    if start < chars.len() {
        paragraphs.push((start..chars.len(), 0));
    }
    Some(paragraphs)
}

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
    reorder_visual(&mut order, |&index| levels[index]);
    order
}

/// In-place UAX #9 L2 for items carrying their own embedding level.
pub(super) fn reorder_visual<T>(items: &mut [T], level_of: impl Fn(&T) -> u8) {
    let (Some(highest), Some(lowest)) = (
        items.iter().map(&level_of).max(),
        items.iter().map(&level_of).min(),
    ) else {
        return;
    };
    let lowest_odd = lowest | 1;
    let mut level = highest;
    while level >= lowest_odd {
        let mut start = 0;
        while start < items.len() {
            if level_of(&items[start]) < level {
                start += 1;
                continue;
            }
            let mut end = start + 1;
            while end < items.len() && level_of(&items[end]) >= level {
                end += 1;
            }
            items[start..end].reverse();
            start = end;
        }
        level -= 1;
    }
}

#[cfg(test)]
mod tests;
