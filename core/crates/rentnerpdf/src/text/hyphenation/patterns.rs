//! Knuth–Liang hyphenation over the pattern tries that `build.rs` compiles
//! from the TeX pattern files in `assets/hyphenation` (the format is
//! described in `build/hyphenation.rs`).
//!
//! Every pattern that matches inside `.word.` (lowercased) raises the
//! levels between its letters; the word may break wherever the highest
//! level is odd. The tries are read in place, without a load step, and
//! every read is bounds-checked, so a damaged trie finds fewer points but
//! never panics.

/// The patterns of one language and its typographic minimums.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Language {
    trie: &'static [u8],
    /// The fewest characters before and after a point, from the pattern
    /// file's `hyphenmins` for typesetting.
    pub(crate) left: usize,
    pub(crate) right: usize,
}

macro_rules! trie {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/hyphenation-", $name, ".trie"))
    };
}

const GERMAN: Language = Language {
    trie: trie!("de"),
    left: 2,
    right: 2,
};
/// The American English patterns, used for every English tag.
const ENGLISH: Language = Language {
    trie: trie!("en"),
    left: 2,
    right: 3,
};
const SPANISH: Language = Language {
    trie: trie!("es"),
    left: 2,
    right: 2,
};
const FRENCH: Language = Language {
    trie: trie!("fr"),
    left: 2,
    right: 2,
};
const ITALIAN: Language = Language {
    trie: trie!("it"),
    left: 2,
    right: 2,
};
#[cfg(feature = "hyphenation-dutch")]
const DUTCH: Language = Language {
    trie: trie!("nl"),
    left: 2,
    right: 2,
};

impl Language {
    /// The language with patterns for an ISO 639-1 code (lowercase).
    pub(crate) fn from_code(code: [u8; 2]) -> Option<Self> {
        match &code {
            b"de" => Some(GERMAN),
            b"en" => Some(ENGLISH),
            b"es" => Some(SPANISH),
            b"fr" => Some(FRENCH),
            b"it" => Some(ITALIAN),
            #[cfg(feature = "hyphenation-dutch")]
            b"nl" => Some(DUTCH),
            _ => None,
        }
    }

    /// The byte offsets in `word` where it may break, ascending, with at
    /// least `left` characters before and `right` after each point.
    pub(crate) fn points(self, word: &str, left: usize, right: usize) -> Vec<usize> {
        points(self.trie, word, left, right)
    }
}

fn points(trie: &[u8], word: &str, left: usize, right: usize) -> Vec<usize> {
    let Some(root) = Node::root(trie) else {
        return Vec::new();
    };
    let dotted = dotted_lowercase(word);
    // Points are offsets in `dotted`: between `dotted[i - 1]` and
    // `dotted[i]`, so `i - 1` in the word.
    let before: usize = word.chars().take(left.max(1)).map(char::len_utf8).sum();
    let after: usize = word
        .chars()
        .rev()
        .take(right.max(1))
        .map(char::len_utf8)
        .sum();
    let allowed = 1 + before..=(1 + word.len()).saturating_sub(after);
    // `levels[i]` is the level of the point after `i + 1` bytes.
    let mut levels = vec![0u8; word.len().saturating_sub(1)];
    for (start, &first) in dotted.iter().enumerate() {
        // Patterns start at characters, not inside them.
        if !is_char_start(first) {
            continue;
        }
        let mut node = root;
        for &byte in &dotted[start..] {
            let Some(next) = node.child(byte) else {
                break;
            };
            node = next;
            for (offset, level) in node.levels() {
                let point = start + offset;
                if allowed.contains(&point)
                    && let Some(slot) = point.checked_sub(2).and_then(|i| levels.get_mut(i))
                {
                    *slot = (*slot).max(level);
                }
            }
        }
    }
    levels
        .iter()
        .enumerate()
        .filter(|(_, level)| *level % 2 == 1)
        .map(|(index, _)| index + 1)
        .collect()
}

/// `.word.` with every character that lowercases to one character of the
/// same UTF-8 length lowercased, so byte offsets stay those of `word`.
fn dotted_lowercase(word: &str) -> Vec<u8> {
    let mut dotted = Vec::with_capacity(word.len() + 2);
    dotted.push(b'.');
    for c in word.chars() {
        let mut lower = c.to_lowercase();
        let c = match (lower.next(), lower.next()) {
            (Some(lower), None) if lower.len_utf8() == c.len_utf8() => lower,
            _ => c,
        };
        dotted.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    dotted.push(b'.');
    dotted
}

/// Whether a UTF-8 byte starts a character (is not a continuation byte).
fn is_char_start(byte: u8) -> bool {
    byte & 0xC0 != 0x80
}

/// A trie node, decoded where it lies.
#[derive(Clone, Copy)]
struct Node<'a> {
    trie: &'a [u8],
    address: usize,
    levels: &'a [u8],
    labels: &'a [u8],
    offsets: &'a [u8],
    width: usize,
}

impl<'a> Node<'a> {
    fn root(trie: &'a [u8]) -> Option<Self> {
        let address = u32::from_le_bytes(trie.get(..4)?.try_into().ok()?);
        Self::at(trie, usize::try_from(address).ok()?)
    }

    fn at(trie: &'a [u8], address: usize) -> Option<Self> {
        let (&header, mut rest) = trie.get(address..)?.split_first()?;
        let width = usize::from((header >> 5) & 3) + 1;
        let mut count = usize::from(header & 31);
        if count == 31 {
            let (&full, tail) = rest.split_first()?;
            count = usize::from(full);
            rest = tail;
        }
        let mut levels: &[u8] = &[];
        if header & 0x80 != 0 {
            let (&length, tail) = rest.split_first()?;
            (levels, rest) = tail.split_at_checked(usize::from(length))?;
        }
        let (labels, rest) = rest.split_at_checked(count)?;
        let offsets = rest.get(..count.checked_mul(width)?)?;
        Some(Self {
            trie,
            address,
            levels,
            labels,
            offsets,
            width,
        })
    }

    fn child(self, label: u8) -> Option<Self> {
        let index = self.labels.binary_search(&label).ok()?;
        let start = index * self.width;
        let mut bytes = [0; 8];
        bytes[..self.width].copy_from_slice(self.offsets.get(start..start + self.width)?);
        let offset = usize::try_from(u64::from_le_bytes(bytes)).ok()?;
        Self::at(self.trie, self.address.checked_sub(offset)?)
    }

    /// The levels of the pattern that ends here: (offset from the
    /// pattern's start in bytes, level).
    fn levels(self) -> impl Iterator<Item = (usize, u8)> + 'a {
        self.levels.iter().scan(0, |offset, &packed| {
            *offset += usize::from(packed / 10);
            Some((*offset, packed % 10))
        })
    }
}

#[cfg(test)]
mod tests;
