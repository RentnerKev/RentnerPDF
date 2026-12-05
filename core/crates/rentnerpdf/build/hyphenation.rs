//! Compiles Knuth–Liang hyphenation patterns (TeX `\patterns{…}` files of
//! hyph-utf8) into the tries `src/text/hyphenation/patterns.rs` reads.
//!
//! A pattern such as `.ab1c2` is the letters `.abc` with a level before `c`
//! (1) and after it (2). The trie follows the UTF-8 bytes of the letters;
//! the node at the end of a pattern holds its levels. Equal subtrees are
//! merged, which shares the common word endings, so the trie is a directed
//! acyclic graph. Nodes are grouped by height, child labels and levels to
//! keep similar records together for compression. Each node is aligned to
//! four bytes, so child addresses can be stored in four-byte units.
//!
//! ```text
//! u32 LE        address of the root node (the last one)
//! node*         every node once, with padding for alignment
//!   u8          bit 7: levels follow; bits 5–6: byte width of a child
//!               address minus 1 (widths 1–3); bits 0–4: number of
//!               children, 31 meaning "in the next byte"
//!   [u8]        number of children, if bits 0–4 are 31
//!   [u8, u8*]   if bit 7: number of levels, then per level
//!               10 × distance + level, where the distance counts the
//!               letter bytes since the previous level or the pattern start
//!   u8*         labels of the children, ascending
//!   address*    per child, little endian, in four-byte units
//! ```
//!
//! Only `\patterns` are read. The `\hyphenation` exception lists (14
//! English and 40 Dutch words; none in the other files) are not applied,
//! as by the hypher crate the engine used before: for 50 of these words
//! they would move points the patterns find.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

/// Pattern files and the names of the tries made from them.
const LANGUAGES: &[(&str, &str)] = &[
    ("hyph-de-1996.tex", "de"),
    ("hyph-en-us.tex", "en"),
    ("hyph-es.tex", "es"),
    ("hyph-fr.tex", "fr"),
    ("hyph-it.tex", "it"),
    #[cfg(feature = "hyphenation-dutch")]
    ("hyph-nl.tex", "nl"),
];

const ADDRESS_UNIT: usize = 4;

pub fn generate(patterns: &Path, out: &Path) {
    for &(file, name) in LANGUAGES {
        let path = patterns.join(file);
        println!("cargo::rerun-if-changed={}", path.display());
        let tex =
            fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut trie = Trie::default();
        parse(&tex, |pattern| trie.insert(pattern));
        let bytes = trie.encode();
        let target = out.join(format!("hyphenation-{name}.trie"));
        fs::write(&target, bytes).unwrap_or_else(|error| panic!("{}: {error}", target.display()));
    }
}

/// Calls `pattern` with every pattern of the `\patterns{…}` groups of a
/// TeX file, skipping `%` comments. Everything else, including
/// `\hyphenation{…}`, is ignored.
fn parse(tex: &str, mut pattern: impl FnMut(&str)) {
    let mut rest = tex;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '%' => rest = skip_line(rest),
            '\\' if rest.starts_with("patterns{") => {
                rest = &rest["patterns{".len()..];
                loop {
                    let end = rest
                        .find(|c: char| c == '}' || c == '%' || c.is_whitespace())
                        .unwrap_or(rest.len());
                    if end > 0 {
                        pattern(&rest[..end]);
                    }
                    rest = &rest[end..];
                    match rest.chars().next() {
                        None => break,
                        Some('}') => {
                            rest = &rest[1..];
                            break;
                        }
                        Some('%') => rest = skip_line(rest),
                        Some(c) => rest = &rest[c.len_utf8()..],
                    }
                }
            }
            _ => {}
        }
    }
}

fn skip_line(text: &str) -> &str {
    text.find('\n').map_or("", |end| &text[end..])
}

#[derive(Default)]
struct TrieNode {
    children: BTreeMap<u8, usize>,
    /// Packed levels (10 × distance + level) if a pattern ends here.
    levels: Option<Vec<u8>>,
}

struct Trie {
    nodes: Vec<TrieNode>,
}

impl Default for Trie {
    fn default() -> Self {
        Self {
            nodes: vec![TrieNode::default()],
        }
    }
}

/// A node after merging: its levels and its children by label, as merged
/// node ids.
type Shape = (Option<Vec<u8>>, Vec<(u8, usize)>);

impl Trie {
    fn insert(&mut self, pattern: &str) {
        let mut node = 0;
        let mut distance = 0u8;
        let mut levels = Vec::new();
        for byte in pattern.bytes() {
            if byte.is_ascii_digit() {
                assert!(distance <= 24, "pattern {pattern}: letters between levels");
                levels.push(distance * 10 + (byte - b'0'));
                distance = 0;
            } else {
                let next = self.nodes.len();
                node = *self.nodes[node].children.entry(byte).or_insert(next);
                if node == next {
                    self.nodes.push(TrieNode::default());
                }
                distance += 1;
            }
        }
        assert!(levels.len() < 256, "pattern {pattern}: too many levels");
        // A later pattern with the same letters replaces an earlier one.
        self.nodes[node].levels = Some(levels);
    }

    /// Merges equal subtrees and writes the format above.
    fn encode(&self) -> Vec<u8> {
        let mut shapes: Vec<Shape> = Vec::new();
        let mut ids: HashMap<Shape, usize> = HashMap::new();
        let root = self.merge(0, &mut shapes, &mut ids);

        // Merging assigns IDs children first. Sorting by height keeps that
        // property and puts records with the same shape next to each other.
        let mut heights = Vec::with_capacity(shapes.len());
        for (_, children) in &shapes {
            let height = children
                .iter()
                .map(|&(_, id)| heights[id] + 1)
                .max()
                .unwrap_or(0);
            heights.push(height);
        }
        let label = |&(label, _): &(u8, usize)| label;
        let mut order: Vec<_> = (0..shapes.len()).collect();
        order.sort_by(|&a, &b| {
            let (left, right) = (&shapes[a], &shapes[b]);
            heights[a]
                .cmp(&heights[b])
                .then_with(|| left.1.len().cmp(&right.1.len()))
                .then_with(|| left.1.iter().map(label).cmp(right.1.iter().map(label)))
                .then_with(|| left.0.cmp(&right.0))
        });

        let mut bytes = vec![0; 4];
        let mut addresses = vec![0; shapes.len()];
        for id in order {
            bytes.resize(bytes.len().next_multiple_of(ADDRESS_UNIT), 0);
            addresses[id] = bytes.len() / ADDRESS_UNIT;
            write(&shapes[id], &addresses, &mut bytes);
        }
        let root_address = addresses[root] * ADDRESS_UNIT;
        bytes[..4].copy_from_slice(
            &u32::try_from(root_address)
                .expect("small trie")
                .to_le_bytes(),
        );
        bytes
    }

    fn merge(
        &self,
        node: usize,
        shapes: &mut Vec<Shape>,
        ids: &mut HashMap<Shape, usize>,
    ) -> usize {
        let children = self.nodes[node]
            .children
            .iter()
            .map(|(&label, &child)| (label, self.merge(child, shapes, ids)))
            .collect();
        let shape = (self.nodes[node].levels.clone(), children);
        *ids.entry(shape.clone()).or_insert_with(|| {
            shapes.push(shape);
            shapes.len() - 1
        })
    }
}

/// Writes a node whose children already have packed addresses.
fn write((levels, children): &Shape, addresses: &[usize], bytes: &mut Vec<u8>) {
    let child_addresses = children.iter().map(|&(_, child)| addresses[child]);
    let width = match child_addresses.clone().max().unwrap_or(0) {
        max if max >= 1 << 16 => 3,
        max if max >= 1 << 8 => 2,
        _ => 1,
    };
    let count = children.len();
    let has_levels = levels.as_ref().is_some_and(|levels| !levels.is_empty());
    bytes.push(u8::from(has_levels) << 7 | (width - 1) << 5 | count.min(31) as u8);
    if count >= 31 {
        bytes.push(u8::try_from(count).expect("at most 255 children"));
    }
    if let Some(levels) = levels.as_ref().filter(|_| has_levels) {
        bytes.push(levels.len() as u8);
        bytes.extend(levels);
    }
    bytes.extend(children.iter().map(|&(label, _)| label));
    for address in child_addresses {
        assert!(address < 1 << 24, "trie too large");
        bytes.extend(&address.to_le_bytes()[..usize::from(width)]);
    }
}
