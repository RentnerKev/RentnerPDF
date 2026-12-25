//! Hangul: syllables from their letters and the place of tone marks.

use super::{Form, Scalar};
use crate::text::shaper::{Glyph, Metrics};

pub(in crate::text::shaper) fn reorder_hangul_tones(items: &mut [Glyph], font: &Metrics<'_>) {
    reorder_hangul_tones_with(items, |id| {
        font.horizontal(crate::fonts::sfnt::GlyphId::new(u32::from(id)))
    });
}

pub(in crate::text::shaper) fn reorder_hangul_tones_with(
    items: &mut [Glyph],
    mut horizontal: impl FnMut(u16) -> i32,
) {
    let mut cluster = 0;
    for i in 0..items.len() {
        if i > 0 && items[i].scalar.cluster != items[cluster].scalar.cluster {
            cluster = i;
        }
        if i > cluster
            && matches!(items[i].scalar.ch, '\u{302E}' | '\u{302F}')
            && horizontal(items[i].id) != 0
        {
            items[cluster..=i].rotate_right(1);
            cluster += 1;
        }
    }
}

pub(super) fn hangul(items: &mut Vec<Scalar>, contains: &impl Fn(char) -> Option<u16>) {
    const S: u32 = 0xAC00;
    const L: u32 = 0x1100;
    const V: u32 = 0x1161;
    const T: u32 = 0x11A7;
    const T_COUNT: u32 = 28;
    const N: u32 = 21 * T_COUNT;
    const COUNT: u32 = 19 * N;
    let mut normalized = Vec::with_capacity(items.len());
    let mut iter = items.drain(..).peekable();
    while let Some(mut item) = iter.next() {
        let code = item.ch as u32;
        if (L..L + 19).contains(&code)
            && let Some(&vowel) = iter.peek()
            && (V..V + 21).contains(&(vowel.ch as u32))
        {
            let syllable = S + (code - L) * N + (vowel.ch as u32 - V) * T_COUNT;
            if let Some(syllable) = char::from_u32(syllable)
                && contains(syllable).is_some()
            {
                iter.next();
                item.ch = syllable;
            }
        }
        let code = item.ch as u32;
        if (S..S + COUNT).contains(&code) {
            if (code - S).is_multiple_of(T_COUNT)
                && let Some(tail) = iter.peek()
                && (T + 1..T + T_COUNT).contains(&(tail.ch as u32))
                && let Some(ch) = char::from_u32(code + tail.ch as u32 - T)
                && contains(ch).is_some()
            {
                item.ch = ch;
                iter.next();
            }
            if contains(item.ch).is_none() {
                let value = item.ch as u32 - S;
                for (offset, form) in [
                    (L + value / N, Form::JamoL),
                    (V + value % N / T_COUNT, Form::JamoV),
                    (T + value % T_COUNT, Form::JamoT),
                ] {
                    if offset != T
                        && let Some(ch) = char::from_u32(offset)
                    {
                        normalized.push(Scalar { ch, form, ..item });
                    }
                }
                continue;
            }
        }
        item.form = match item.ch as u32 {
            0x1100..=0x115F | 0xA960..=0xA97C => Form::JamoL,
            0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => Form::JamoV,
            0x11A8..=0x11FF | 0xD7CB..=0xD7FB => Form::JamoT,
            _ => Form::None,
        };
        normalized.push(item);
    }
    drop(iter);
    *items = normalized;
}
