//! Validated automatic hyphenation settings, prepared once per render.

use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, Script};
use icu_segmenter::GraphemeClusterSegmenter;

use super::patterns::Language;
use crate::error::{Error, ErrorCode};
use crate::ir::Hyphenation;
use crate::text::analysis::is_default_ignorable;

const MAX_LIMIT: u16 = 256;
const MAX_EXCEPTIONS: usize = 512;
const MAX_EXCEPTION_BYTES: usize = 256;
const MAX_OCCURRENCE_BYTES: usize = MAX_EXCEPTION_BYTES * 4;
const SOFT_HYPHEN: char = '\u{ad}';

#[derive(Default)]
pub(crate) struct HyphenationRules {
    min_word: Option<u16>,
    min_before: Option<u16>,
    min_after: Option<u16>,
    /// Ordered by lowercase spelling for lookup and duplicate detection.
    exceptions: Vec<(String, Exception)>,
}

struct Exception {
    graphemes: usize,
    /// Offsets counted in graphemes, independent of the case's UTF-8 length.
    points: Vec<usize>,
}

pub(super) struct CharacterLimits {
    pub(super) word: usize,
    pub(super) before: usize,
    pub(super) after: usize,
}

impl CharacterLimits {
    pub(super) fn new(rules: Option<&HyphenationRules>, language: Language) -> Self {
        let before = rules.and_then(|rules| rules.min_before);
        let after = rules.and_then(|rules| rules.min_after).or(before);
        Self {
            word: rules
                .and_then(|rules| rules.min_word)
                .map_or(5, usize::from),
            before: before.map_or(language.left.max(2), usize::from),
            after: after.map_or(language.right.max(2), usize::from),
        }
    }
}

impl HyphenationRules {
    #[cold]
    #[inline(never)]
    pub(crate) fn new(input: &Hyphenation) -> Result<Self, Error> {
        for (field, limit) in [
            ("minWord", input.min_word),
            ("minBefore", input.min_before),
            ("minAfter", input.min_after),
        ] {
            if limit.is_some_and(|limit| limit > MAX_LIMIT) {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    format!("hyphenation limits must be 0 to {MAX_LIMIT} characters"),
                )
                .at(format!("hyphenation.{field}")));
            }
        }
        if input.exceptions.len() > MAX_EXCEPTIONS {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!("hyphenation allows at most {MAX_EXCEPTIONS} exception words"),
            )
            .at("hyphenation.exceptions"));
        }

        let mut exceptions = Vec::with_capacity(input.exceptions.len());
        for (index, word) in input.exceptions.iter().enumerate() {
            if word.len() > MAX_EXCEPTION_BYTES {
                return Err(exception_error(
                    index,
                    ErrorCode::LimitExceeded,
                    format!(
                        "a hyphenation exception may use at most {MAX_EXCEPTION_BYTES} UTF-8 bytes"
                    ),
                ));
            }
            let (key, exception) = parse_exception(word).ok_or_else(|| {
                exception_error(
                    index,
                    ErrorCode::InvalidDocument,
                    "use a Latin word with soft hyphens only between letters or their attached accents".into(),
                )
            })?;
            let Err(position) = exception_index(&exceptions, &key) else {
                return Err(exception_error(
                    index,
                    ErrorCode::InvalidDocument,
                    "duplicate hyphenation exception".into(),
                ));
            };
            exceptions.insert(position, (key, exception));
        }
        Ok(Self {
            min_word: input.min_word,
            min_before: input.min_before,
            min_after: input.min_after,
            exceptions,
        })
    }

    pub(super) fn has_exceptions(&self) -> bool {
        !self.exceptions.is_empty()
    }

    fn exception(&self, word: &str) -> Option<&Exception> {
        let index = exception_index(&self.exceptions, word).ok()?;
        self.exceptions.get(index).map(|(_, exception)| exception)
    }

    /// The exception's allowed UTF-8 break offsets in this occurrence.
    /// An empty result suppresses every automatic break; None uses patterns.
    #[inline(never)]
    pub(super) fn points(&self, word: &str, limits: &CharacterLimits) -> Option<Vec<usize>> {
        if word.len() > MAX_OCCURRENCE_BYTES {
            return None;
        }
        let exception = self.exception(word).or_else(|| {
            word.chars()
                .any(|c| c.to_lowercase().ne(std::iter::once(c)))
                .then(|| self.exception(&word.to_lowercase()))
                .flatten()
        })?;
        if exception.graphemes < limits.word || exception.points.is_empty() {
            return Some(Vec::new());
        }

        let boundaries = grapheme_boundaries(word);
        if boundaries.len() != exception.graphemes + 1 {
            return None;
        }
        Some(
            exception
                .points
                .iter()
                .copied()
                .filter(|&point| {
                    point >= limits.before && exception.graphemes - point >= limits.after
                })
                .map(|point| boundaries[point])
                .collect(),
        )
    }
}

#[inline(never)]
fn exception_index(exceptions: &[(String, Exception)], word: &str) -> Result<usize, usize> {
    exceptions.binary_search_by(|(key, _)| key.as_str().cmp(word))
}

#[cold]
#[inline(never)]
fn exception_error(index: usize, code: ErrorCode, message: String) -> Error {
    Error::new(code, message).at(format!("hyphenation.exceptions[{index}]"))
}

#[inline(never)]
fn grapheme_boundaries(word: &str) -> Vec<usize> {
    GraphemeClusterSegmenter::new().segment_str(word).collect()
}

/// Nonspacing marks that can be part of the Latin letter to their left.
pub(super) fn is_word_mark(c: char) -> bool {
    !c.is_ascii()
        && CodePointMapData::<GeneralCategory>::new().get(c) == GeneralCategory::NonspacingMark
        && matches!(
            CodePointMapData::<Script>::new().get(c),
            Script::Latin | Script::Inherited
        )
        && !is_default_ignorable(c)
}

#[inline(never)]
fn parse_exception(word: &str) -> Option<(String, Exception)> {
    let mut plain = String::new();
    let mut markers = Vec::new();
    for piece in word.split(SOFT_HYPHEN) {
        if piece.is_empty() {
            return None;
        }
        if !plain.is_empty() {
            markers.push(plain.len());
        }
        plain.push_str(piece);
    }

    let boundaries = grapheme_boundaries(&plain);
    let scripts = CodePointMapData::<Script>::new();
    for pair in boundaries.windows(2) {
        let mut chars = plain[pair[0]..pair[1]].chars();
        let base = chars.next()?;
        if scripts.get(base) != Script::Latin || !base.is_alphabetic() || !chars.all(is_word_mark) {
            return None;
        }
    }
    let mut points = Vec::with_capacity(markers.len());
    for marker in markers {
        points.push(boundaries.binary_search(&marker).ok()?);
    }
    let graphemes = boundaries.len() - 1;
    Some((plain.to_lowercase(), Exception { graphemes, points }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "English patterns and the options are valid"
    )]
    fn explicit_before_supplies_the_missing_after_limit() {
        let language = Language::from_code(*b"en").unwrap();
        let defaults = CharacterLimits::new(None, language);
        assert_eq!((defaults.word, defaults.before, defaults.after), (5, 2, 3));

        let rules = HyphenationRules::new(&Hyphenation {
            min_word: Some(0),
            min_before: Some(1),
            exceptions: vec!["ab\u{ad}cd".to_owned()],
            ..Hyphenation::default()
        })
        .unwrap();
        let limits = CharacterLimits::new(Some(&rules), language);
        assert_eq!((limits.word, limits.before, limits.after), (0, 1, 1));
        assert_eq!(rules.points("abcd", &limits), Some(vec![2]));
    }

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "the case and accent exceptions are valid"
    )]
    fn case_insensitive_positions_follow_graphemes_in_the_original_spelling() {
        let rules = HyphenationRules::new(&Hyphenation {
            exceptions: vec![
                "groß\u{ad}artig".to_owned(),
                "cafe\u{301}\u{ad}ine".to_owned(),
            ],
            ..Hyphenation::default()
        })
        .unwrap();
        let limits = CharacterLimits {
            word: 6,
            before: 4,
            after: 3,
        };
        for (word, first) in [("GROẞARTIG", "GROẞ"), ("CAFE\u{301}INE", "CAFE\u{301}")] {
            assert_eq!(rules.points(word, &limits), Some(vec![first.len()]));
        }
        let limits = CharacterLimits {
            before: 5,
            ..limits
        };
        assert_eq!(rules.points("CAFE\u{301}INE", &limits), Some(Vec::new()));
    }
}
