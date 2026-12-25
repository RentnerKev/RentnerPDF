//! The order of the characters in the syllables of Indic and similar scripts.

use std::ops::Range;

use super::{Form, Scalar, ScriptKind, flags};
use crate::text::shaper::syllables::{self, Grammar};
use crate::text::shaper::unicode_data::{POSITIONAL, SYLLABIC};
use crate::text::shaper::{Glyph, unicode};

/// The character that stands for a missing base.
pub(in crate::text::shaper) const DOTTED_CIRCLE: char = '\u{25CC}';

/// A syllable without a base.
pub(super) struct BrokenSyllable {
    /// The characters of the syllable, with the dotted circle.
    range: Range<usize>,
    /// Whether the syllable starts with a mark. HarfRust keeps a mark in the
    /// cluster before it, also where an extended grapheme cluster ends
    /// before it, like before U+102B MYANMAR VOWEL SIGN TALL AA.
    continues: bool,
}

/// Writes a dotted circle for the missing base of each broken syllable, if
/// the font has a glyph for it, and returns where the broken syllables are.
///
/// Like HarfRust, the circle goes before the first sign of the syllable,
/// behind a repha that starts it, and belongs to the cluster of the first
/// character.
pub(super) fn insert_dotted_circles(
    scalars: &mut Vec<Scalar>,
    kind: ScriptKind,
    contains: &impl Fn(char) -> Option<u16>,
) -> Vec<BrokenSyllable> {
    let grammar = match kind {
        ScriptKind::Khmer => Grammar::Khmer,
        ScriptKind::Myanmar => Grammar::Myanmar,
        _ => Grammar::Indic,
    };
    let broken = syllables::broken(grammar, scalars.iter().map(|scalar| scalar.ch));
    let circle = !broken.is_empty() && contains(DOTTED_CIRCLE).is_some();
    let mut output = Vec::with_capacity(if circle {
        scalars.len() + broken.len()
    } else {
        0
    });
    let mut syllables = Vec::with_capacity(broken.len());
    let mut copied = 0;
    for syllable in broken {
        let first = scalars[syllable.range.start];
        let before = if circle { syllables.len() } else { 0 };
        syllables.push(BrokenSyllable {
            range: syllable.range.start + before..syllable.range.end + before + usize::from(circle),
            continues: unicode::category(first.ch).is_mark(),
        });
        if circle {
            output.extend_from_slice(&scalars[copied..syllable.circle]);
            output.push(Scalar {
                flags: flags::UNCLASSIFIED,
                ..Scalar::new(DOTTED_CIRCLE, first.cluster)
            });
            copied = syllable.circle;
        }
    }
    if circle {
        output.extend_from_slice(&scalars[copied..]);
        *scalars = output;
    }
    syllables
}

/// Divides the text into syllables and reorders them. The `broken` syllables
/// are those of HarfRust, which no other syllable takes characters of.
pub(super) fn reorder_syllables(
    scalars: &mut [Scalar],
    kind: ScriptKind,
    broken: &[BrokenSyllable],
) {
    let mut start = 0;
    let mut serial = 1;
    let mut broken = broken.iter().peekable();
    while start < scalars.len() {
        let next_broken = broken
            .peek()
            .map_or(scalars.len(), |syllable| syllable.range.start);
        let end = if next_broken == start
            && let Some(syllable) = broken.next()
        {
            let end = syllable.range.end;
            if syllable.continues
                && let Some(before) = start.checked_sub(1)
            {
                let (from, to) = (scalars[start].cluster, scalars[before].cluster);
                for scalar in &mut scalars[start..end] {
                    if scalar.cluster == from {
                        scalar.cluster = to;
                    }
                }
            }
            end
        } else if SYLLABIC.get(scalars[start].ch) == 0 {
            start += 1;
            continue;
        } else {
            syllable_end(scalars, kind, start, next_broken)
        };
        reorder_syllable(&mut scalars[start..end], kind, serial);
        serial += 1;
        start = end;
    }
}

/// Where the syllable that starts at `start` ends, at `limit` at the latest.
fn syllable_end(scalars: &[Scalar], kind: ScriptKind, start: usize, limit: usize) -> usize {
    let mut end = start + 1;
    let mut after_killer = joins_consonant(kind, scalars[start].ch);
    while end < limit {
        let next = scalars[end].ch;
        let category = SYLLABIC.get(next);
        if next == '\u{200D}' || next == '\u{200C}' {
            end += 1;
            continue;
        }
        if category == 0 || (category <= 2 && !after_killer) {
            break;
        }
        after_killer = joins_consonant(kind, next) || (category == 5 && after_killer);
        end += 1;
    }
    end
}

/// Gives the characters of the syllable `run` their forms and order.
fn reorder_syllable(run: &mut [Scalar], kind: ScriptKind, serial: u32) {
    let merge_syllable = matches!(kind, ScriptKind::Khmer | ScriptKind::Myanmar);
    let cluster = run[0].cluster;
    for value in run.iter_mut() {
        value.syllable = serial;
        if merge_syllable {
            value.cluster = cluster;
        }
    }
    let kinzi = kind == ScriptKind::Myanmar
        && run.len() > 3
        && matches!(run[0].ch, '\u{1004}' | '\u{101B}' | '\u{105A}')
        && run[1].ch == '\u{103A}'
        && run[2].ch == '\u{1039}';
    if kinzi {
        for item in &mut run[..3] {
            item.form = Form::Reph;
        }
        // Apply rphf to the kinzi signs following the base consonant.
        run[..4].rotate_left(3);
    }

    // A trailing consonant is the Indic base. Pre-base vowels stay
    // associated with the entire syllable; half forms are on earlier
    // consonants that have an explicit virama.
    let mut base_position = run
        .iter()
        .rposition(|value| SYLLABIC.get(value.ch) == 1)
        .unwrap_or(0);
    if matches!(kind, ScriptKind::Khmer | ScriptKind::Myanmar) {
        base_position = 0;
    }
    if base_position >= 2
        && is_reph(run[0].ch)
        && SYLLABIC.get(run[1].ch) == 3
        && !run.get(2).is_some_and(|value| value.ch == '\u{200D}')
    {
        run[0].form = Form::Reph;
        run[1].form = Form::Reph;
    }
    for i in 0..base_position {
        if run[i].form == Form::None
            && SYLLABIC.get(run[i].ch) == 1
            && run
                .get(i + 1)
                .is_some_and(|value| SYLLABIC.get(value.ch) == 3)
            && !run.get(i + 2).is_some_and(|value| value.ch == '\u{200C}')
        {
            run[i].form = Form::Half;
            run[i + 1].form = Form::Half;
        }
    }
    let prebase = |item: &Scalar| SYLLABIC.get(item.ch) == 4 && POSITIONAL.get(item.ch) == 1;
    let mut prefix = 0;
    if let Some(last) = run.iter().rposition(prebase) {
        let affected = &mut run[..=last];
        prefix = affected.iter().filter(|item| prebase(item)).count();
        if prefix < affected.len() {
            let cluster = affected[0].cluster;
            for item in affected.iter_mut() {
                item.cluster = cluster;
            }
            affected.sort_by_key(|item| !prebase(item));
        }
    }
    if kind == ScriptKind::Myanmar {
        if let Some(ra) = (prefix..run.len()).find(|&at| run[at].ch == '\u{103C}') {
            run[prefix..=ra].rotate_right(1);
        }
    } else if kind == ScriptKind::Khmer
        && let Some(coeng) = (prefix..run.len().saturating_sub(1))
            .find(|&at| run[at].ch == '\u{17D2}' && run[at + 1].ch == '\u{179A}')
    {
        run[prefix..=coeng + 1].rotate_right(2);
    }
}

fn joins_consonant(kind: ScriptKind, ch: char) -> bool {
    SYLLABIC.get(ch) == 3 && !(kind == ScriptKind::Myanmar && ch == '\u{103A}')
}

fn is_reph(ch: char) -> bool {
    matches!(
        ch,
        '\u{0930}'
            | '\u{09B0}'
            | '\u{09F0}'
            | '\u{0AB0}'
            | '\u{0B30}'
            | '\u{0C30}'
            | '\u{0CB0}'
            | '\u{0D30}'
            | '\u{0DBB}'
            | '\u{101B}'
    )
}

pub(in crate::text::shaper) fn reposition_reph(items: &mut [Glyph]) {
    let mut i = 0;
    while i < items.len() {
        let at = i;
        let syllable = items[i].scalar.syllable;
        if syllable == 0 {
            i += 1;
            continue;
        }
        while i < items.len() && items[i].scalar.syllable == syllable {
            i += 1;
        }
        if let Some(start) =
            (at..i).find(|&index| items[index].scalar.form == Form::Reph && items[index].ligated)
        {
            let end = (start + 1..i)
                .find(|&index| SYLLABIC.get(items[index].scalar.ch) == 4)
                .unwrap_or(i);
            let cluster = items[start].scalar.cluster;
            for item in &mut items[start..end] {
                item.scalar.cluster = item.scalar.cluster.min(cluster);
            }
            items[start..end].rotate_left(1);
        }
    }
}
