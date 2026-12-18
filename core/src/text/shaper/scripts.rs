use super::unicode_data::{
    COMBINING_CLASS, COMPOSITIONS, DECOMPOSITIONS, JOINING_TYPE, POSITIONAL, SYLLABIC,
};
use super::{Glyph, RunKey};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScriptKind {
    Default,
    Joining,
    Indic,
    Universal,
    Khmer,
    Myanmar,
    Thai,
    Hangul,
}

impl ScriptKind {
    pub(super) fn of(key: &RunKey<'_>) -> Self {
        match &key.script {
            // Like HarfRust, which follows Uniscribe, Arabic and Syriac letters
            // keep their isolated forms in vertical text.
            b"Arab" | b"Syrc" if key.vertical => Self::Default,
            b"Arab" | b"Syrc" | b"Mong" | b"Nkoo" | b"Mand" | b"Phlp" | b"Adlm" | b"Rohg" => {
                Self::Joining
            }
            b"Deva" | b"Beng" | b"Gujr" | b"Guru" | b"Knda" | b"Mlym" | b"Orya" | b"Taml"
            | b"Telu" | b"Sinh" => Self::Indic,
            b"Khmr" => Self::Khmer,
            b"Mymr" => Self::Myanmar,
            b"Thai" | b"Laoo" => Self::Thai,
            b"Hang" => Self::Hangul,
            b"Tibt" | b"Bali" | b"Java" | b"Tale" | b"Talu" | b"Lana" | b"Sund" | b"Brah"
            | b"Gran" | b"Newa" | b"Shar" | b"Tirh" | b"Kthi" | b"Sidd" | b"Modi" | b"Dogr"
            | b"Takr" | b"Lepc" | b"Limb" | b"Thaa" | b"Bugi" | b"Buhd" | b"Mahj" | b"Mtei"
            | b"Tavt" | b"Cakm" | b"Gong" | b"Zanb" | b"Nand" | b"Bhks" => Self::Universal,
            _ => Self::Default,
        }
    }

    /// Whether marks are placed by the outlines of the glyphs where the
    /// font does not place them, as in HarfRust, whose shapers for
    /// syllables and other joining scripts leave them where they are.
    pub(super) fn places_marks(self, key: &RunKey<'_>) -> bool {
        match self {
            Self::Default | Self::Hangul => true,
            Self::Joining => matches!(&key.script, b"Arab" | b"Syrc"),
            _ => false,
        }
    }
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
    pub(super) fn of(key: &RunKey<'_>) -> Self {
        match ScriptKind::of(key) {
            _ if &key.script == b"Sinh" => Self::ZeroBeforePositioning,
            _ if matches!(&key.script, b"Arab" | b"Syrc" | b"Thaa") => Self::ZeroAfterPositioning,
            ScriptKind::Indic | ScriptKind::Khmer | ScriptKind::Hangul => Self::Kept,
            ScriptKind::Joining | ScriptKind::Universal | ScriptKind::Myanmar => {
                Self::ZeroBeforePositioning
            }
            ScriptKind::Default | ScriptKind::Thai => Self::ZeroAfterPositioning,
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
}

pub(super) fn prepare(
    scalars: &mut Vec<Scalar>,
    key: &RunKey<'_>,
    contains: impl Fn(char) -> Option<u16>,
) {
    let kind = ScriptKind::of(key);
    if kind == ScriptKind::Hangul {
        hangul(scalars, &contains);
        // Like in HarfRust, the other characters keep their forms, and only
        // marks are ordered.
        reorder_marks(scalars);
    } else {
        normalize(scalars, &contains);
    }

    match kind {
        ScriptKind::Joining => joining(scalars, key.pre, key.post),
        ScriptKind::Indic | ScriptKind::Universal | ScriptKind::Khmer | ScriptKind::Myanmar => {
            reorder_syllables(scalars, kind);
        }
        ScriptKind::Thai => thai(scalars),
        _ => {}
    }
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
    matches!(
        kind,
        ScriptKind::Indic | ScriptKind::Myanmar | ScriptKind::Khmer | ScriptKind::Universal
    ) && matches!(SYLLABIC.get(ch), 1 | 2)
}

fn available(ch: char, contains: &impl Fn(char) -> Option<u16>, depth: u8) -> bool {
    contains(ch).is_some()
        || (depth < 8
            && lookup_decomposition(ch).is_some_and(|(first, second)| {
                available(first, contains, depth + 1)
                    && second.is_none_or(|value| available(value, contains, depth + 1))
            }))
}

fn normalize(scalars: &mut Vec<Scalar>, contains: &impl Fn(char) -> Option<u16>) {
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

fn reorder_syllables(scalars: &mut [Scalar], kind: ScriptKind) {
    let mut start = 0;
    let mut serial = 1;
    while start < scalars.len() {
        let base = SYLLABIC.get(scalars[start].ch);
        if base == 0 {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        let mut after_killer = joins_consonant(kind, scalars[start].ch);
        while end < scalars.len() {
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
        let run = &mut scalars[start..end];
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
        serial += 1;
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
