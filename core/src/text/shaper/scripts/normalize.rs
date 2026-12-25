//! Composes and decomposes characters and orders their marks.

use super::{Scalar, ScriptKind, hide, is_universal_script};
use crate::text::shaper::unicode;
use crate::text::shaper::unicode_data::{COMBINING_CLASS, COMPOSITIONS, DECOMPOSITIONS, SYLLABIC};

fn lookup_decomposition(ch: char) -> Option<(char, Option<char>)> {
    let (_, a, b) = DECOMPOSITIONS[DECOMPOSITIONS
        .binary_search_by_key(&(ch as u32), |&row| row.0)
        .ok()?];
    Some((
        char::from_u32(a)?,
        (b != 0).then(|| char::from_u32(b)).flatten(),
    ))
}

fn compose(first: char, second: char) -> Option<char> {
    let key = (first as u32, second as u32);
    let at = COMPOSITIONS
        .binary_search_by_key(&key, |row| (row.0, row.1))
        .ok()?;
    char::from_u32(COMPOSITIONS[at].2)
}

fn combining(c: char) -> u8 {
    COMBINING_CLASS.get(c)
}

/// The combining class that HarfRust orders and places marks by.
pub(in crate::text::shaper) fn modified_class(c: char) -> u8 {
    match c {
        // Tai Tham sakot after tone marks, Tibetan padma after vowels, and
        // Tibetan tsa-phru before the vowel sign u.
        '\u{1A60}' | '\u{0FC6}' => return 254,
        '\u{0F39}' => return 127,
        _ => {}
    }
    match combining(c) {
        // OpenType Hebrew shaping orders dots, dagesh and rafe nearest to
        // the base, then vowels and meteg.
        v @ 10..=25 => [
            22, 15, 16, 17, 23, 18, 19, 20, 21, 14, 24, 12, 25, 13, 10, 11,
        ][usize::from(v - 10)],
        // Arabic puts shadda under vowels.
        33 => 27,
        v @ 27..=32 => v + 1,
        // Telugu length marks and Thai sara u stay behind a virama, and
        // Tibetan sign i follows sign u.
        84 => 4,
        91 => 5,
        103 => 3,
        130 => 132,
        132 => 131,
        other => other,
    }
}

/// Whether a letter starts a cluster of its own inside an extended grapheme,
/// as in HarfRust, which joins only marks to the cluster before them:
/// consonants, independent vowels, and letters written before a consonant,
/// such as a repha, which an extended grapheme joins to the letter after it.
pub(in crate::text::shaper) fn starts_cluster(kind: ScriptKind, ch: char) -> bool {
    matches!(SYLLABIC.get(ch), 1 | 2 | 8)
        && (matches!(
            kind,
            ScriptKind::Indic | ScriptKind::Myanmar | ScriptKind::Khmer | ScriptKind::Universal
        ) || is_universal_script(&unicode::script(ch)))
}

/// Whether the character stays in the cluster before it, although an
/// extended grapheme ends before it, after a control character or before a
/// vowel sign that Unicode does not count as a spacing mark. HarfRust puts
/// every mark in the cluster before it, whatever the shaper, and so the zero
/// width joiner, emoji modifiers, tags and the Katakana sound marks.
pub(in crate::text::shaper) fn continues_cluster(ch: char) -> bool {
    unicode::category(ch).is_mark()
        || matches!(
            ch,
            '\u{200D}' | '\u{FF9E}' | '\u{FF9F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}'
        )
}

fn available(ch: char, contains: &impl Fn(char) -> Option<u16>, depth: u8) -> bool {
    contains(ch).is_some()
        || (depth < 8
            && lookup_decomposition(ch).is_some_and(|(first, second)| {
                available(first, contains, depth + 1)
                    && second.is_none_or(|value| available(value, contains, depth + 1))
            }))
}

/// Decomposes the text where the font has the parts, and composes it again
/// where the font has the result. The Universal Shaping Engine does not put
/// split vowel signs together again, which compose to a mark.
pub(super) fn normalize(
    scalars: &mut Vec<Scalar>,
    contains: &impl Fn(char) -> Option<u16>,
    keep_split_marks: bool,
) {
    fn append(
        item: Scalar,
        output: &mut Vec<Scalar>,
        contains: &impl Fn(char) -> Option<u16>,
        depth: u8,
    ) {
        if depth < 8
            && let Some((a, b)) = lookup_decomposition(item.ch)
        {
            let can_decompose = available(a, contains, depth + 1)
                && b.is_none_or(|b| available(b, contains, depth + 1));
            if can_decompose {
                append(Scalar { ch: a, ..item }, output, contains, depth + 1);
                if let Some(b) = b {
                    append(Scalar { ch: b, ..item }, output, contains, depth + 1);
                }
                return;
            }
        }
        output.push(item);
    }
    if scalars.iter().all(|item| {
        let code = item.ch as u32;
        if code < 0x00C0 {
            true
        } else if code <= 0x00FF {
            // Every decomposable Latin-1 Supplement character canonically
            // round-trips when the font contains it and no combining mark
            // follows.
            contains(item.ch).is_some()
        } else {
            // Common punctuation and currency symbols (e.g. dashes, quotes,
            // ellipsis, Euro) have ccc = 0, no decomposition, and never appear
            // as a canonical composition second.
            (0x2002..=0x20BF).contains(&code)
        }
    }) {
        return;
    }
    let mut decomposed = Vec::with_capacity(scalars.len());
    for item in scalars.drain(..) {
        append(item, &mut decomposed, contains, 0);
    }
    reorder_marks(&mut decomposed);
    // Before marks join their letters.
    hide(&mut decomposed);

    let mut starter: Option<usize> = None;
    let mut blocking_class = 0;
    for item in decomposed {
        let class = modified_class(item.ch);
        if let Some(index) = starter
            && (blocking_class == 0 || blocking_class < class)
            && !(keep_split_marks && unicode::category(scalars[index].ch).is_mark())
            && let Some(composed) = compose(scalars[index].ch, item.ch)
            && contains(composed).is_some()
        {
            scalars[index].ch = composed;
            scalars[index].cluster = scalars[index].cluster.min(item.cluster);
            continue;
        }
        if class == 0 {
            starter = Some(scalars.len());
        }
        scalars.push(item);
        blocking_class = class;
    }
}

/// Orders the marks after each character by their classes. Canonical
/// ordering never crosses a starter.
pub(super) fn reorder_marks(scalars: &mut [Scalar]) {
    let mut start = 0;
    for end in 0..=scalars.len() {
        if scalars
            .get(end)
            .is_none_or(|scalar| combining(scalar.ch) == 0)
        {
            scalars[start..end].sort_by_key(|scalar| modified_class(scalar.ch));
            start = end + 1;
        }
    }
}
