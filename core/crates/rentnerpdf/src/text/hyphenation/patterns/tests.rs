//! The tries against hypher 0.1.8, which the engine used before (a
//! dev-dependency kept for this comparison; its tries come from the same
//! pattern files): for every language, every hyphenation point of large
//! word lists must be the same, for the engine's minimums and others.
//!
//! The word lists: the letters of every pattern on its own and joined to
//! others (so every pattern matches somewhere), the words of the text
//! fixtures, and pseudo-random words over each language's letters with
//! capitals and characters whose lowercase form is longer.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::path::PathBuf;

use hypher::Lang;

use super::{Language, points};

fn languages() -> impl Iterator<Item = (&'static str, &'static str, Language, Lang)> {
    [
        (
            "de",
            "hyph-de-1996.tex",
            Language::from_code(*b"de").expect("de"),
            Lang::German,
        ),
        (
            "en",
            "hyph-en-us.tex",
            Language::from_code(*b"en").expect("en"),
            Lang::English,
        ),
        (
            "es",
            "hyph-es.tex",
            Language::from_code(*b"es").expect("es"),
            Lang::Spanish,
        ),
        (
            "fr",
            "hyph-fr.tex",
            Language::from_code(*b"fr").expect("fr"),
            Lang::French,
        ),
        (
            "it",
            "hyph-it.tex",
            Language::from_code(*b"it").expect("it"),
            Lang::Italian,
        ),
        #[cfg(feature = "hyphenation-dutch")]
        (
            "nl",
            "hyph-nl.tex",
            Language::from_code(*b"nl").expect("nl"),
            Lang::Dutch,
        ),
    ]
    .into_iter()
}

fn hypher_points(word: &str, lang: Lang, left: usize, right: usize) -> Vec<usize> {
    let syllables = hypher::hyphenate_bounded(word, lang, left, right);
    let count = syllables.len();
    syllables
        .take(count.saturating_sub(1))
        .scan(0, |end, syllable| {
            *end += syllable.len();
            Some(*end)
        })
        .collect()
}

/// The letters of every pattern of a TeX pattern file, without levels and
/// word-boundary dots.
fn pattern_letters(file: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/hyphenation")
        .join(file);
    let tex = std::fs::read_to_string(path).expect("pattern file");
    let mut letters = Vec::new();
    let mut inside = false;
    for line in tex.lines() {
        let line = line.split('%').next().unwrap_or_default();
        let mut rest = line;
        if !inside {
            let Some(start) = rest.find("\\patterns{") else {
                continue;
            };
            rest = &rest[start + "\\patterns{".len()..];
        }
        let (body, closed) = match rest.find('}') {
            Some(end) => (&rest[..end], true),
            None => (rest, false),
        };
        letters.extend(body.split_whitespace().map(|pattern| {
            pattern
                .chars()
                .filter(|c| !c.is_ascii_digit() && *c != '.')
                .collect::<String>()
        }));
        inside = !closed;
    }
    letters.retain(|word| !word.is_empty());
    letters
}

/// The alphabetic words of every JSON fixture (documents, IR, text corpus).
fn fixture_words() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures");
    let mut words = Vec::new();
    for dir in ["documents", "ir", "text"] {
        for entry in std::fs::read_dir(root.join(dir)).expect("fixture directory") {
            let path = entry.expect("entry").path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                let text = std::fs::read_to_string(&path).expect("fixture");
                words.extend(
                    text.split(|c: char| !c.is_alphabetic())
                        .filter(|word| !word.is_empty())
                        .map(str::to_owned),
                );
            }
        }
    }
    words.sort();
    words.dedup();
    words
}

/// A small deterministic generator (xorshift), so the word lists are the
/// same in every run.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % bound as u64).expect("small")
    }
}

fn words(file: &str, fixtures: &[String]) -> Vec<String> {
    let patterns = pattern_letters(file);
    let mut alphabet: Vec<char> = patterns.iter().flat_map(|word| word.chars()).collect();
    alphabet.sort_unstable();
    alphabet.dedup();
    // Capitals, and characters whose lowercase form is longer or several
    // characters, which stay as they are.
    alphabet.extend(['A', 'Ä', 'É', 'ẞ', 'İ', 'Ω', 'ǅ']);
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut words = patterns.clone();
    for _ in 0..patterns.len().max(20_000) {
        let first = &patterns[random.below(patterns.len())];
        let second = &patterns[random.below(patterns.len())];
        words.push(format!("{first}{second}"));
    }
    for _ in 0..20_000 {
        let length = 1 + random.below(24);
        words.push(
            (0..length)
                .map(|_| alphabet[random.below(alphabet.len())])
                .collect(),
        );
    }
    words.extend_from_slice(fixtures);
    // Long words take the paths hypher allocates for (over 45 bytes).
    words.push(patterns.concat().chars().take(300).collect());
    words
}

#[test]
fn every_point_matches_hypher() {
    let fixtures = fixture_words();
    for (code, file, language, lang) in languages() {
        let words = words(file, &fixtures);
        assert!(words.len() > 40_000, "{code}: {} words", words.len());
        let mut points = 0;
        for word in &words {
            for (left, right) in [
                (language.left.max(2), language.right.max(2)),
                (1, 1),
                (3, 4),
            ] {
                let ours = language.points(word, left, right);
                assert_eq!(
                    ours,
                    hypher_points(word, lang, left, right),
                    "{code}: {word}"
                );
                points += ours.len();
            }
        }
        assert!(points > words.len(), "{code}: {points} points");
    }
}

#[test]
fn minimums_are_those_of_hypher() {
    for (code, _, language, lang) in languages() {
        assert_eq!((language.left, language.right), lang.bounds(), "{code}");
    }
}

#[test]
fn dutch_patterns_follow_the_feature() {
    assert_eq!(
        Language::from_code(*b"nl").is_some(),
        cfg!(feature = "hyphenation-dutch")
    );
}

#[test]
fn examples() {
    let german = Language::from_code(*b"de").expect("German");
    let english = Language::from_code(*b"en").expect("English");
    let split = |language: Language, word: &str| {
        let mut parts = Vec::new();
        let mut start = 0;
        for point in language.points(word, language.left, language.right) {
            parts.push(&word[start..point]);
            start = point;
        }
        parts.push(&word[start..]);
        parts.join("-")
    };
    assert_eq!(split(german, "Silbentrennung"), "Sil-ben-tren-nung");
    assert_eq!(split(german, "Überzeugender"), "Über-zeu-gen-der");
    assert_eq!(split(english, "hyphenation"), "hy-phen-ation");
    assert_eq!(split(english, "extensive"), "ex-ten-sive");
    assert!(german.points("", 2, 2).is_empty());
    assert!(german.points("a", 2, 2).is_empty());
}

#[test]
fn a_damaged_trie_finds_fewer_points_but_never_panics() {
    let english = Language::from_code(*b"en").expect("English");
    let mut bytes = english.trie.to_vec();
    let mut random = Random(7);
    for _ in 0..5_000 {
        let index = random.below(bytes.len());
        bytes[index] = u8::try_from(random.below(256)).expect("byte");
        let _ = points(&bytes, "representation", 2, 3);
        let _ = points(&bytes[..random.below(bytes.len())], "Silbentrennung", 2, 2);
    }
    assert!(points(&[], "representation", 2, 3).is_empty());
}
