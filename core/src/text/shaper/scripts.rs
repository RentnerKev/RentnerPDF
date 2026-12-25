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
    /// The glyph is of a default ignorable character that substitutions do
    /// not skip, but positioning does.
    pub(in crate::text::shaper) const HIDDEN: u8 = 16;
    /// The shaper added the glyph after the glyphs got their classes, so it
    /// has none until a substitution gives it one, like in HarfRust.
    pub(in crate::text::shaper) const UNCLASSIFIED: u8 = 32;
}
mod hangul;
mod normalize;
mod syllables;
mod thai;

use hangul::hangul;
pub(super) use hangul::{reorder_hangul_tones, reorder_hangul_tones_with};
pub(super) use normalize::{continues_cluster, modified_class, starts_cluster};
use normalize::{normalize, reorder_marks};
pub(super) use syllables::{DOTTED_CIRCLE, reposition_reph};
use syllables::{insert_dotted_circles, reorder_syllables};
use thai::thai;

use super::RunKey;
use super::unicode_data::JOINING_TYPE;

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
pub(super) fn joins_like_arabic(script: &[u8; 4]) -> bool {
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
    /// What the shapers record about the glyph, see [`flags`].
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

    /// Whether the glyph is of a default ignorable character and no
    /// substitution has replaced it since the flag was last cleared. Like in
    /// HarfRust, lookups can skip it, and it shows as an empty space.
    pub(super) fn ignorable(self) -> bool {
        self.flags & flags::SUBSTITUTED == 0 && is_ignorable(self.ch)
    }

    /// Whether the glyph is of a hidden character, see [`flags::HIDDEN`].
    pub(super) fn hidden(self) -> bool {
        self.flags & flags::HIDDEN != 0
    }
}

/// Whether HarfRust takes the character as default ignorable. Unlike
/// Unicode, it keeps the Hangul fillers and the shorthand format controls,
/// which fonts give glyphs that take space.
pub(super) fn is_ignorable(ch: char) -> bool {
    super::unicode::is_default_ignorable(ch)
        && !matches!(
            ch,
            '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FFA0}' | '\u{1BCA0}'..='\u{1BCA3}'
        )
}

/// Marks the hidden characters among `scalars`, whose marks are in their
/// order: the Mongolian free variation selectors, the tags, and a combining
/// grapheme joiner that keeps marks from being put in order. Like in
/// HarfRust, which follows HarfBuzz, these are default ignorable characters
/// that substitutions do not skip, as fonts substitute them.
fn hide(scalars: &mut [Scalar]) {
    let class = |scalar: &Scalar| {
        if super::unicode::category(scalar.ch).is_mark() {
            modified_class(scalar.ch)
        } else {
            0
        }
    };
    for at in 0..scalars.len() {
        let hidden = match scalars[at].ch {
            '\u{180B}'..='\u{180D}' | '\u{180F}' | '\u{E0020}'..='\u{E007F}' => true,
            '\u{034F}' => match (at.checked_sub(1), scalars.get(at + 1)) {
                (Some(before), Some(next)) => {
                    let (last, next) = (class(&scalars[before]), class(next));
                    next != 0 && last > next
                }
                // HarfRust looks only between two characters.
                _ => true,
            },
            _ => false,
        };
        if hidden {
            scalars[at].flags |= flags::HIDDEN;
        }
    }
}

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
        hide(scalars);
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
            super::universal::find_syllables(scalars, &key.script);
        }
        ScriptKind::Indic | ScriptKind::Khmer | ScriptKind::Myanmar => {
            let broken = insert_dotted_circles(scalars, kind, &contains);
            reorder_syllables(scalars, kind, &broken);
        }
        ScriptKind::Thai => thai(scalars),
        _ => {}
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
        // Like HarfRust, join causing characters such as the zero width
        // joiner take forms as if they joined on both sides.
        if matches!(current, RIGHT | LEFT | DUAL | CAUSING) {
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
