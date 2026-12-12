//! The generated Unicode character data of the bidi algorithm:
//! `Bidi_Class`, and for paired brackets
//! `Bidi_Paired_Bracket_Type` with `Bidi_Mirroring_Glyph`, which is the
//! paired bracket for every bracket (BidiBrackets.txt).

use super::algorithm::Bracket;
pub(super) use crate::text::unicode::bidi_class as class;
use crate::text::unicode::{self, BracketType};

/// The paired bracket a character is, if any. Brackets with a canonical
/// decomposition (U+2329, U+232A) pair like their decompositions
/// (U+3008, U+3009), as BD16 requires; they are the only ones.
pub(crate) fn bracket(c: char) -> Option<Bracket> {
    let (opening, opens) = match unicode::bracket_type(c)? {
        BracketType::Open => (c, true),
        BracketType::Close => (unicode::mirroring_glyph(c)?, false),
    };
    let pair = match opening {
        '\u{2329}' => '\u{3008}',
        other => other,
    };
    Some(Bracket { pair, opens })
}
