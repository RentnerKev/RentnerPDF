use std::ops::Range;

use super::syllables::{self, Grammar};
use super::unicode_data::{
    COMBINING_CLASS, COMPOSITIONS, DECOMPOSITIONS, JOINING_TYPE, POSITIONAL, SYLLABIC,
};
use super::{Glyph, RunKey};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ScriptKind {
    #[default]
    Default,
    Joining,
    Indic,
    /// The Universal Shaping Engine, which Microsoft specified for the scripts
    /// that have no shaper of their own.
    Universal,
    Khmer,
    Myanmar,
    Thai,
    Hangul,
}

impl ScriptKind {
    /// The shaper of a run. `chosen` is the script of the font's `GSUB` table
    /// that the run uses, if any.
    ///
    /// OpenType leaves open which scripts the Universal Shaping Engine
    /// covers. They are those of HarfRust, which follows HarfBuzz, and like
    /// there, a font that only has features for `DFLT` or `latn` is shaped
    /// without it.
    pub(super) fn of(key: &RunKey<'_>, chosen: Option<[u8; 4]>) -> Self {
        match &key.script {
            // Like HarfRust, which follows Uniscribe, Arabic and Syriac letters
            // keep their isolated forms in vertical text.
            b"Arab" | b"Syrc" if key.vertical => Self::Default,
            b"Arab" | b"Syrc" => Self::Joining,
            b"Deva" | b"Beng" | b"Gujr" | b"Guru" | b"Knda" | b"Mlym" | b"Orya" | b"Taml"
            | b"Telu" => Self::Indic,
            b"Khmr" => Self::Khmer,
            b"Mymr" => Self::Myanmar,
            b"Thai" | b"Laoo" => Self::Thai,
            b"Hang" => Self::Hangul,
            script
                if is_universal_script(script)
                    && !matches!(chosen.as_ref(), Some(b"DFLT" | b"latn")) =>
            {
                Self::Universal
            }
            _ => Self::Default,
        }
    }

    /// Whether marks are placed by the outlines of the glyphs where the
    /// font does not place them, as in HarfRust, whose shapers for
    /// syllables leave them where they are.
    pub(super) fn places_marks(self) -> bool {
        matches!(self, Self::Default | Self::Joining | Self::Hangul)
    }
}

/// Whether HarfRust shapes the script with its Universal Shaping Engine. It
/// follows HarfBuzz, which adds the scripts of each Unicode version that need
/// syllables or joining but have no shaper of their own.
pub(super) fn is_universal_script(script: &[u8; 4]) -> bool {
    matches!(
        script,
        b"Tibt"
            | b"Mong"
            | b"Sinh"
            | b"Buhd"
            | b"Hano"
            | b"Tglg"
            | b"Tagb"
            | b"Limb"
            | b"Tale"
            | b"Bugi"
            | b"Khar"
            | b"Sylo"
            | b"Tfng"
            | b"Bali"
            | b"Nkoo"
            | b"Phag"
            | b"Cham"
            | b"Kali"
            | b"Lepc"
            | b"Rjng"
            | b"Saur"
            | b"Sund"
            | b"Egyp"
            | b"Java"
            | b"Kthi"
            | b"Mtei"
            | b"Lana"
            | b"Tavt"
            | b"Batk"
            | b"Brah"
            | b"Mand"
            | b"Cakm"
            | b"Plrd"
            | b"Shrd"
            | b"Takr"
            | b"Dupl"
            | b"Gran"
            | b"Khoj"
            | b"Sind"
            | b"Mahj"
            | b"Mani"
            | b"Modi"
            | b"Hmng"
            | b"Phlp"
            | b"Sidd"
            | b"Tirh"
            | b"Ahom"
            | b"Mult"
            | b"Adlm"
            | b"Bhks"
            | b"Marc"
            | b"Newa"
            | b"Gonm"
            | b"Soyo"
            | b"Zanb"
            | b"Dogr"
            | b"Gong"
            | b"Rohg"
            | b"Maka"
            | b"Medf"
            | b"Sogo"
            | b"Sogd"
            | b"Elym"
            | b"Nand"
            | b"Hmnp"
            | b"Wcho"
            | b"Chrs"
            | b"Diak"
            | b"Kits"
            | b"Yezi"
            | b"Cpmn"
            | b"Ougr"
            | b"Tnsa"
            | b"Toto"
            | b"Vith"
            | b"Kawi"
            | b"Nagm"
            | b"Gara"
            | b"Gukh"
            | b"Krai"
            | b"Onao"
            | b"Sunu"
            | b"Todr"
            | b"Tutg"
            | b"Berf"
            | b"Sidt"
            | b"Tayo"
            | b"Tols"
            | b"Jurc"
            | b"Pcun"
            | b"Seal"
    )
}

/// Whether letters of a script of the Universal Shaping Engine join like
/// Arabic letters. These are the scripts whose joining Unicode describes in
/// `ArabicShaping.txt`, without Arabic and Syriac, which have their own shaper.
fn joins_like_arabic(script: &[u8; 4]) -> bool {
    matches!(
        script,
        b"Adlm"
            | b"Chrs"
            | b"Rohg"
            | b"Mand"
            | b"Mani"
            | b"Mong"
            | b"Nkoo"
            | b"Ougr"
            | b"Phag"
            | b"Phlp"
            | b"Sogd"
    )
}

/// What happens to the width that a font gives its marks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MarkWidth {
    /// Some marks of the script take up space.
    Kept,
    /// The positioning of the font can give marks a width again.
    ZeroBeforePositioning,
    ZeroAfterPositioning,
}

impl MarkWidth {
    /// OpenType leaves this open. The scripts are those of HarfRust, which
    /// follows Uniscribe.
    pub(super) fn of(kind: ScriptKind) -> Self {
        match kind {
            ScriptKind::Indic | ScriptKind::Khmer | ScriptKind::Hangul => Self::Kept,
            ScriptKind::Universal | ScriptKind::Myanmar => Self::ZeroBeforePositioning,
            ScriptKind::Default | ScriptKind::Joining | ScriptKind::Thai => {
                Self::ZeroAfterPositioning
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Form {
    None,
    Isolated,
    Initial,
    Medial,
    Final,
    Reph,
    Half,
    JamoL,
    JamoV,
    JamoT,
}

impl Form {
    pub(super) fn bit(self) -> u16 {
        1 << (self as u8)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Scalar {
    pub(super) ch: char,
    pub(super) cluster: u32,
    pub(super) form: Form,
    pub(super) syllable: u32,
    /// What the Universal Shaping Engine records about the glyph.
    pub(super) flags: u8,
}

impl Scalar {
    pub(super) fn new(ch: char, cluster: u32) -> Self {
        Self {
            ch,
            cluster,
            form: Form::None,
            syllable: 0,
            flags: 0,
        }
    }

    /// The forms whose features apply to the glyph.
    pub(super) fn forms(self) -> u16 {
        let reph = if self.flags & flags::REPH_RANGE == 0 {
            0
        } else {
            Form::Reph.bit()
        };
        self.form.bit() | reph
    }
}

/// The flags of [`Scalar`].
pub(super) mod flags {
    /// The glyph is among those that `rphf` can form a repha of.
    pub(in crate::text::shaper) const REPH_RANGE: u8 = 1;
    /// `rphf` made the glyph a repha.
    pub(in crate::text::shaper) const REPHA: u8 = 2;
    /// `pref` made the glyph one that goes before the base.
    pub(in crate::text::shaper) const PRE_BASE: u8 = 4;
    /// A substitution replaced the glyph since the flag was last cleared.
    pub(in crate::text::shaper) const SUBSTITUTED: u8 = 8;
    /// The syllable of the glyph has a base, or marks.
    pub(in crate::text::shaper) const REORDERED: u8 = 16;
    /// The syllable of the glyph has no base, so the shaper writes a dotted
    /// circle for one.
    pub(in crate::text::shaper) const BROKEN: u8 = 32;
    /// The shaper added the glyph after the glyphs got their classes, so it
    /// has none until a substitution gives it one, like in HarfRust.
    pub(in crate::text::shaper) const UNCLASSIFIED: u8 = 64;
}

/// The character that stands for a missing base.
pub(super) const DOTTED_CIRCLE: char = '\u{25CC}';

pub(super) fn prepare(
    scalars: &mut Vec<Scalar>,
    kind: ScriptKind,
    key: &RunKey<'_>,
    contains: impl Fn(char) -> Option<u16>,
) {
    if kind == ScriptKind::Hangul {
        hangul(scalars, &contains);
        // Like in HarfRust, the other characters keep their forms, and only
        // marks are ordered.
        reorder_marks(scalars);
    } else {
        normalize(scalars, &contains, kind == ScriptKind::Universal);
    }

    match kind {
        ScriptKind::Joining => joining(scalars, key.pre, key.post),
        ScriptKind::Universal => {
            let joins = joins_like_arabic(&key.script);
            if joins {
                joining(scalars, key.pre, key.post);
                if &key.script == b"Mong" {
                    // Like in HarfRust, free variation selectors take the
                    // form of the letter before them.
                    for at in 1..scalars.len() {
                        if matches!(scalars[at].ch, '\u{180B}'..='\u{180D}' | '\u{180F}') {
                            scalars[at].form = scalars[at - 1].form;
                        }
                    }
                }
            }
            universal_syllables(scalars, !joins);
        }
        ScriptKind::Indic | ScriptKind::Khmer | ScriptKind::Myanmar => {
            let broken = insert_dotted_circles(scalars, kind, &contains);
            reorder_syllables(scalars, kind, &broken);
        }
        ScriptKind::Thai => thai(scalars),
        _ => {}
    }
}

/// A syllable without a base.
struct BrokenSyllable {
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
fn insert_dotted_circles(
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
            continues: super::unicode::category(first.ch).is_mark(),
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
pub(super) fn modified_class(c: char) -> u8 {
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

pub(super) fn starts_cluster(kind: ScriptKind, ch: char) -> bool {
    matches!(SYLLABIC.get(ch), 1 | 2)
        && (matches!(
            kind,
            ScriptKind::Indic | ScriptKind::Myanmar | ScriptKind::Khmer | ScriptKind::Universal
        ) || is_universal_script(&super::unicode::script(ch)))
}

/// Whether a mark of a script of the Universal Shaping Engine stays in the
/// cluster before it, although an extended grapheme ends before it. HarfRust
/// puts every mark in the cluster before it, whatever the shaper.
pub(super) fn continues_cluster(ch: char) -> bool {
    super::unicode::category(ch).is_mark() && is_universal_script(&super::unicode::script(ch))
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
fn normalize(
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

    let mut starter: Option<usize> = None;
    let mut blocking_class = 0;
    for item in decomposed {
        let class = modified_class(item.ch);
        if let Some(index) = starter
            && (blocking_class == 0 || blocking_class < class)
            && !(keep_split_marks && super::unicode::category(scalars[index].ch).is_mark())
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
fn reorder_marks(scalars: &mut [Scalar]) {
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

fn joining(scalars: &mut [Scalar], before: &str, after: &str) {
    // Enum values match U, R, L, D, C, T in the generated property.
    const RIGHT: u8 = 1;
    const LEFT: u8 = 2;
    const DUAL: u8 = 3;
    const CAUSING: u8 = 4;
    const TRANSPARENT: u8 = 5;
    let join = |c| JOINING_TYPE.get(c);
    let toward_prev = |ty| matches!(ty, RIGHT | DUAL | CAUSING);
    let toward_next = |ty| matches!(ty, LEFT | DUAL | CAUSING);
    let mut prior = before
        .chars()
        .rev()
        .map(join)
        .find(|&ty| ty != TRANSPARENT)
        .unwrap_or(0);
    let tail = after
        .chars()
        .map(join)
        .find(|&ty| ty != TRANSPARENT)
        .unwrap_or(0);
    let mut next = 0;
    for i in 0..scalars.len() {
        let current = join(scalars[i].ch);
        if current == TRANSPARENT {
            continue;
        }
        if next <= i {
            next = i + 1;
            while next < scalars.len() && join(scalars[next].ch) == TRANSPARENT {
                next += 1;
            }
        }
        let following = scalars.get(next).map_or(tail, |item| join(item.ch));
        if matches!(current, RIGHT | LEFT | DUAL) {
            scalars[i].form = match (
                toward_next(prior) && toward_prev(current),
                toward_next(current) && toward_prev(following),
            ) {
                (false, false) => Form::Isolated,
                (false, true) => Form::Initial,
                (true, false) => Form::Final,
                (true, true) => Form::Medial,
            };
        }
        prior = current;
    }
}

/// Divides the text into syllables and reorders them. The `broken` syllables
/// are those of HarfRust, which no other syllable takes characters of.
fn reorder_syllables(scalars: &mut [Scalar], kind: ScriptKind, broken: &[BrokenSyllable]) {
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

/// What a character is to the Universal Shaping Engine.
///
/// Microsoft's specification gives each character one of about fifty
/// categories, from the Indic properties of Unicode and data of its own.
/// These roles are what the shaper needs of them, from the Indic properties
/// and the general category alone, so they can differ for a few characters.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Takes marks, but joins neither its neighbours nor a consonant after a
    /// halant: punctuation, symbols and letters without an Indic category.
    Other,
    /// A consonant, an independent vowel, or a letter that joins.
    Base,
    /// A consonant written as a repha before the base.
    Repha,
    /// A virama or an invisible stacker, after which a consonant belongs to
    /// the same syllable.
    Halant,
    /// A vowel sign or modifier written before the base, which the shaper
    /// moves there.
    PreBase,
    /// A vowel sign, a vowel modifier, a medial or a final consonant, before
    /// which a repha goes.
    PostBase,
    /// A nukta or another consonant modifier.
    Modifier,
    /// The zero width non-joiner, which ends a syllable.
    NonJoiner,
    /// The zero width joiner, the combining grapheme joiner and variation
    /// selectors of Mongolian, which the syllables ignore.
    Ignored,
}

pub(super) fn role(ch: char) -> Role {
    // Enum values of the generated properties: the left side, and the joining
    // types from right joining to join causing.
    const LEFT: u8 = 1;
    const JOINING: std::ops::RangeInclusive<u8> = 1..=4;
    if let Some(role) = exception(ch) {
        return role;
    }
    let script = super::unicode::script(ch);
    let universal = is_universal_script(&script);
    let category = super::unicode::category(ch);
    let mark = category.is_mark();
    let left = POSITIONAL.get(ch) == LEFT;
    match SYLLABIC.get(ch) {
        8 => Role::Repha,
        3 if mark => Role::Halant,
        5 if mark => Role::Modifier,
        // Medials written before the base stay where they are, unless the
        // font makes them pre-base forms with `pref`.
        4 | 6 if mark && left => Role::PreBase,
        4 | 6 | 7 | 9 if mark => Role::PostBase,
        1 | 2 | 4 | 6 | 7 => Role::Base,
        _ if mark && universal => Role::PostBase,
        _ if JOINING.contains(&JOINING_TYPE.get(ch)) || ch.is_ascii_digit() => Role::Base,
        _ if universal && (ch.is_alphabetic() || ch.is_numeric()) && !stands_alone(&script) => {
            Role::Base
        }
        _ => Role::Other,
    }
}

/// Scripts whose letters and digits without an Indic category the Universal
/// Shaping Engine treats like symbols, which take marks but join no
/// neighbours.
fn stands_alone(script: &[u8; 4]) -> bool {
    matches!(
        script,
        b"Berf"
            | b"Chrs"
            | b"Cpmn"
            | b"Egyp"
            | b"Elym"
            | b"Gong"
            | b"Jurc"
            | b"Mahj"
            | b"Medf"
            | b"Modi"
            | b"Pcun"
            | b"Seal"
            | b"Sidt"
            | b"Sogo"
            | b"Sunu"
            | b"Tayo"
            | b"Tnsa"
            | b"Todr"
            | b"Tols"
    )
}

/// Characters that the Universal Shaping Engine treats differently from what
/// their Indic properties say, from the data Microsoft adds to them.
fn exception(ch: char) -> Option<Role> {
    Some(match ch {
        '\u{200C}' => Role::NonJoiner,
        '\u{200D}' | '\u{034F}' | '\u{180B}'..='\u{180D}' | '\u{180F}' => Role::Ignored,
        // The Tifinagh consonant joiner.
        '\u{2D7F}' => Role::Halant,
        // Killers and vowel signs after which no consonant joins, among them
        // ones that the Indic properties call viramas.
        '\u{0F84}'
        | '\u{1714}'
        | '\u{1715}'
        | '\u{1734}'
        | '\u{1A7A}'
        | '\u{1BAA}'
        | '\u{1BF2}'
        | '\u{1BF3}'
        | '\u{A82C}'
        | '\u{A926}'..='\u{A92A}'
        | '\u{A953}'
        | '\u{ABED}'
        | '\u{11070}'
        | '\u{1172B}'
        | '\u{112EA}'
        | '\u{113CE}'
        | '\u{1193D}'
        | '\u{11A34}'
        | '\u{11D44}'
        | '\u{11F41}'
        | '\u{1612F}'
        | '\u{16D40}'..='\u{16D42}'
        | '\u{16D6B}'..='\u{16D6C}' => Role::PostBase,
        // Subjoined consonants and modifiers of consonants and symbols, which
        // a repha goes behind.
        '\u{0859}'..='\u{085B}'
        | '\u{0F71}'
        | '\u{0F8D}'..='\u{0F97}'
        | '\u{0F99}'..='\u{0FBC}'
        | '\u{1885}'..='\u{1886}'
        | '\u{18A9}'
        | '\u{1929}'..='\u{192B}'
        | '\u{1A57}'
        | '\u{1A5B}'..='\u{1A5E}'
        | '\u{1B6B}'..='\u{1B73}'
        | '\u{1BA1}'..='\u{1BA3}'
        | '\u{1BAC}'..='\u{1BAD}'
        | '\u{1C24}'..='\u{1C25}'
        | '\u{10AE5}'..='\u{10AE6}'
        | '\u{10D27}'
        | '\u{10F82}'..='\u{10F85}'
        | '\u{11134}'
        | '\u{11237}'
        | '\u{113CF}'
        | '\u{113D2}'
        | '\u{11A3B}'..='\u{11A3E}'
        | '\u{11A98}'
        | '\u{11C92}'..='\u{11CA7}'
        | '\u{11CA9}'..='\u{11CAF}'
        | '\u{16F4F}'
        | '\u{1BC9D}'..='\u{1BC9E}'
        | '\u{1E944}'..='\u{1E94A}' => Role::Modifier,
        '\u{0F3F}' => Role::PreBase,
        '\u{16FE4}' => Role::Base,
        '\u{0F7F}' | '\u{1E6E3}' | '\u{1E6E6}' | '\u{1E6EE}' | '\u{1E6EF}' | '\u{1E6F5}' => {
            Role::Other
        }
        _ => return None,
    })
}

/// Divides the text into the syllables of the Universal Shaping Engine and
/// marks the glyphs that `rphf` and the topographical features apply to.
///
/// The syllables are simpler than those of the specification: a base takes
/// the marks after it, and a consonant after a halant.
/// Finds the syllables of the Universal Shaping Engine in the characters of
/// the glyphs again. HarfRust only looks for them after the lookups of the
/// first stages, which may have taken glyphs apart or together.
pub(super) fn find_universal_syllables(scalars: &mut [Scalar], script: &[u8; 4]) {
    let topographical = !joins_like_arabic(script);
    for scalar in scalars.iter_mut() {
        scalar.syllable = 0;
        scalar.flags &= !(flags::REPH_RANGE | flags::REORDERED | flags::BROKEN);
        if topographical {
            scalar.form = Form::None;
        }
    }
    universal_syllables(scalars, topographical);
}

fn universal_syllables(scalars: &mut [Scalar], topographical: bool) {
    let mut serial = 0;
    let mut start = 0;
    // The previous syllable that letters join, and its form.
    let mut previous: Option<(usize, Form)> = None;
    // Whether the previous syllable has a base.
    let mut previous_based = false;
    while start < scalars.len() {
        serial += 1;
        let first = role(scalars[start].ch);
        let mut end = start + 1;
        let based = first == Role::Repha
            && scalars
                .get(end)
                .is_some_and(|item| role(item.ch) == Role::Base);
        if based {
            end += 1;
        }
        // HarfRust skips a zero width non-joiner before a mark when it finds
        // the syllables, so the mark belongs to the syllable before it.
        let joined = previous_based
            && scalars[start - 1].ch == '\u{200C}'
            && super::unicode::category(scalars[start].ch).is_mark();
        // Like in HarfRust, a syllable without a base, which starts with a
        // sign or a repha, is broken.
        let broken = !joined
            && (matches!(
                first,
                Role::Halant | Role::PreBase | Role::PostBase | Role::Modifier
            ) || (first == Role::Repha && !based));
        previous_based = first == Role::Base || based;
        let tail = matches!(
            first,
            Role::Base
                | Role::Repha
                | Role::Other
                | Role::Halant
                | Role::PreBase
                | Role::PostBase
                | Role::Modifier
        );
        let mut after_halant = first == Role::Halant;
        let mut non_joiner = first == Role::NonJoiner;
        while tail && end < scalars.len() {
            match role(scalars[end].ch) {
                Role::Ignored => {}
                Role::NonJoiner => {
                    non_joiner = true;
                    end += 1;
                    break;
                }
                Role::Halant => after_halant = true,
                Role::PreBase | Role::PostBase | Role::Modifier => after_halant = false,
                Role::Base if after_halant => after_halant = false,
                _ => break,
            }
            end += 1;
        }
        // Like in the specification, other characters with marks are
        // reordered, but do not join.
        let cluster = !matches!(first, Role::Other | Role::NonJoiner | Role::Ignored);
        let reordered = cluster || end > start + 1;
        let syllable = &mut scalars[start..end];
        let rphf = if first == Role::Repha {
            1
        } else {
            syllable.len().min(3)
        };
        for (at, item) in syllable.iter_mut().enumerate() {
            item.syllable = serial;
            if at < rphf {
                item.flags |= flags::REPH_RANGE;
            }
            if reordered {
                item.flags |= flags::REORDERED;
            }
            if broken {
                item.flags |= flags::BROKEN;
            }
        }
        if topographical {
            if cluster {
                // A syllable after one that stands alone or ends a word joins
                // it, and both change their forms.
                let joins =
                    previous.is_some_and(|(_, form)| matches!(form, Form::Isolated | Form::Final));
                if let Some((at, form)) = previous.filter(|_| joins) {
                    let form = if form == Form::Final {
                        Form::Medial
                    } else {
                        Form::Initial
                    };
                    for item in &mut scalars[at..start] {
                        item.form = form;
                    }
                }
                let form = if joins { Form::Final } else { Form::Isolated };
                for item in &mut scalars[start..end] {
                    item.form = form;
                }
                previous = Some((start, form));
            } else {
                previous = None;
            }
            if non_joiner {
                previous = None;
            }
        }
        start = end;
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

pub(super) fn reposition_reph(items: &mut [Glyph]) {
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

fn thai(items: &mut Vec<Scalar>) {
    if !items
        .iter()
        .any(|item| matches!(item.ch, '\u{0E33}' | '\u{0EB3}'))
    {
        return;
    }
    let mut reordered: Vec<Scalar> = Vec::with_capacity(items.len());
    for mut item in items.drain(..) {
        let (mark, letter) = match item.ch {
            '\u{0E33}' => ('\u{0E4D}', '\u{0E32}'),
            '\u{0EB3}' => ('\u{0ECD}', '\u{0EB2}'),
            _ => {
                reordered.push(item);
                continue;
            }
        };
        let end = reordered.len();
        let mut put = end;
        while put > 0
            && matches!(reordered[put - 1].ch, '\u{0E48}'..='\u{0E4B}' | '\u{0EC8}'..='\u{0ECB}')
        {
            put -= 1;
        }
        let cluster = put
            .checked_sub(1)
            .map_or(item.cluster, |index| reordered[index].cluster);
        for tone in &mut reordered[put..end] {
            tone.cluster = cluster;
        }
        reordered.insert(
            put,
            Scalar {
                ch: mark,
                cluster,
                ..item
            },
        );
        item.ch = letter;
        item.cluster = cluster;
        reordered.push(item);
    }
    *items = reordered;
}

pub(super) fn reorder_hangul_tones(items: &mut [Glyph], font: &super::Metrics<'_>) {
    reorder_hangul_tones_with(items, |id| {
        font.horizontal(crate::fonts::sfnt::GlyphId::new(u32::from(id)))
    });
}

pub(super) fn reorder_hangul_tones_with(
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

fn hangul(items: &mut Vec<Scalar>, contains: &impl Fn(char) -> Option<u16>) {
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
