//! Hyphenation hook and its hypher implementation.

/// Returns byte offsets inside `word` where a hyphen may be inserted.
pub trait Hyphenator {
    fn hyphenate(&self, word: &str, positions: &mut Vec<usize>);
}

/// Liang patterns from hypher (TeX patterns, compiled into the binary).
pub struct HypherHyphenator {
    lang: hypher::Lang,
    left_min: usize,
    right_min: usize,
}

impl HypherHyphenator {
    /// Supports the languages compiled into this spike (`de`, `en`).
    pub fn for_language(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_']).next().unwrap_or(tag);
        let (lang, left_min, right_min) = match primary {
            "de" => (hypher::Lang::German, 2, 2),
            "en" => (hypher::Lang::English, 2, 3),
            _ => return None,
        };
        Some(Self {
            lang,
            left_min,
            right_min,
        })
    }
}

impl Hyphenator for HypherHyphenator {
    fn hyphenate(&self, word: &str, positions: &mut Vec<usize>) {
        let lowercase = word.to_lowercase();
        // Lowercasing can change byte lengths (rare outside Latin); skip then.
        if lowercase.len() != word.len() {
            return;
        }
        let mut offset = 0;
        let syllables =
            hypher::hyphenate_bounded(&lowercase, self.lang, self.left_min, self.right_min);
        let count = syllables.len();
        for (index, syllable) in syllables.enumerate() {
            offset += syllable.len();
            if index + 1 < count {
                positions.push(offset);
            }
        }
    }
}
