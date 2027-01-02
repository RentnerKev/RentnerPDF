//! ICU4X 2.4 V1 complex-script grouping and dictionary matching.
//! The dictionary assets preserve the four ExtendedV2 payloads. See
//! THIRD_PARTY_NOTICES.md and scripts/generate-segmentation-dictionaries.ts.

#[cfg(any(test, not(feature = "line-break-dictionaries")))]
pub(crate) mod supplied;

/// Returns UTF-8 break offsets relative to a contiguous run of V1 complex
/// line-break properties, including the end of each script's subrun.
pub(super) fn breaks(run: &str) -> Vec<usize> {
    let mut breaks = Vec::new();
    let mut chars = run.char_indices();
    let Some((mut start, first)) = chars.next() else {
        return breaks;
    };
    let mut script = Script::of(first);

    for (offset, ch) in chars {
        let next_script = Script::of(ch);
        if next_script != script {
            script.segment(&run[start..offset], start, &mut breaks);
            start = offset;
            script = next_script;
        }
    }

    script.segment(&run[start..], start, &mut breaks);
    breaks
}

/// The scripts that write words without spaces. Hosts number the files of
/// the dictionaries in this order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Thai,
    Lao,
    Khmer,
    Myanmar,
    Other,
}

impl Script {
    /// All but [`Script::Other`], the last one.
    #[cfg(any(test, not(feature = "line-break-dictionaries")))]
    const WITH_DICTIONARY: usize = Self::Other as usize;

    fn of(ch: char) -> Self {
        // The V1 segmenter has a fixed mapping for complex line-break runs:
        // the code points of each script with line break class SA. ICU4X
        // 2.4.0 writes `0x0E8C..0x0EA3` and so leaves out U+0EA3 LAO LETTER
        // LO LING, which split Lao words around it.
        match u32::from(ch) {
            0x0E01..=0x0E3A | 0x0E40..=0x0E4E => Self::Thai,
            0x0E81
            | 0x0E82
            | 0x0E84
            | 0x0E86..=0x0E8A
            | 0x0E8C..=0x0EA3
            | 0x0EA5
            | 0x0EA7..=0x0EBD
            | 0x0EC0..=0x0EC4
            | 0x0EC6
            | 0x0EC8..=0x0ECE
            | 0x0EDC..=0x0EDF => Self::Lao,
            0x1780..=0x17D3 | 0x17D7 | 0x17DC | 0x17DD => Self::Khmer,
            0x1000..=0x103F
            | 0x1050..=0x108F
            | 0x109A..=0x109F
            | 0xA9E0..=0xA9EF
            | 0xA9FA..=0xA9FE
            | 0xAA60..=0xAA7F => Self::Myanmar,
            _ => Self::Other,
        }
    }

    #[cfg(feature = "line-break-dictionaries")]
    fn dictionary(self) -> Option<Dictionary<'static>> {
        let bytes: &[u8] = match self {
            Self::Thai => include_bytes!("dictionaries/th.trie"),
            Self::Lao => include_bytes!("dictionaries/lo.trie"),
            Self::Khmer => include_bytes!("dictionaries/km.trie"),
            Self::Myanmar => include_bytes!("dictionaries/my.trie"),
            Self::Other => return None,
        };
        Dictionary::parse(bytes)
    }

    #[cfg(not(feature = "line-break-dictionaries"))]
    fn dictionary(self) -> Option<Dictionary<'static>> {
        supplied::SUPPLIED.get(self)
    }

    fn segment(self, text: &str, offset: usize, output: &mut Vec<usize>) {
        match self.dictionary() {
            Some(dictionary) => dictionary.segment(text, offset, output),
            None => output.push(offset + text.len()),
        }
    }
}

struct Dictionary<'a> {
    alphabet: &'a [u8],
    trie: &'a [u8],
}

impl<'a> Dictionary<'a> {
    /// One byte for the number of alphabet ranges, four bytes per range,
    /// followed by the unmodified ICU4X ZeroTrieSimpleAscii byte sequence.
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        let (&range_count, rest) = bytes.split_first()?;
        let (alphabet, trie) = rest.split_at_checked(usize::from(range_count) * 4)?;
        Some(Self { alphabet, trie })
    }

    fn segment(&self, text: &str, offset: usize, output: &mut Vec<usize>) {
        let mut chars = text.char_indices();
        let mut boundaries = super::grapheme_boundaries(text).skip(1).peekable();

        while chars.offset() < text.len() {
            let start = chars.offset();
            let mut probe = chars.clone();
            let mut probe_boundaries = boundaries.clone();
            let mut trie = self.trie;

            while let Some((_, ch)) = probe.next() {
                let end = probe.offset();
                let cluster_end = probe_boundaries.peek().copied().unwrap_or(text.len());
                let at_boundary = cluster_end == end;
                if at_boundary {
                    probe_boundaries.next();
                }

                let (matched, tail) = self
                    .key(ch)
                    .and_then(|key| follow_edge(trie, key))
                    .map_or((false, &[][..]), take_value);

                if matched && at_boundary {
                    chars = probe.clone();
                    boundaries = probe_boundaries.clone();
                }
                if tail.is_empty() {
                    if chars.offset() == start {
                        // An unmatched prefix extends through the entire
                        // cluster containing the first mismatching character.
                        while probe.offset() < cluster_end {
                            probe.next();
                        }
                        probe_boundaries.next_if_eq(&cluster_end);
                    }
                    break;
                }
                trie = tail;
            }

            // Preserve a previously found word on failure or on incomplete
            // prefixes at EOF. Without a match, advance to the probe's end.
            if chars.offset() == start {
                chars = probe;
                boundaries = probe_boundaries;
            }
            output.push(offset + chars.offset());
        }
    }

    fn key(&self, ch: char) -> Option<u8> {
        let codepoint = u16::try_from(u32::from(ch)).ok()?;
        let mut rank = 0;
        for &[start_lo, start_hi, end_lo, end_hi] in self.alphabet.as_chunks::<4>().0 {
            let start = u16::from_le_bytes([start_lo, start_hi]);
            let end = u16::from_le_bytes([end_lo, end_hi]);
            if (start..end).contains(&codepoint) {
                return u8::try_from(rank + (codepoint - start)).ok();
            }
            rank += end - start;
        }
        None
    }
}

/// Follow a literal or a binary-search branch in ICU4X's ASCII ZeroTrie.
/// The offset table stores each byte of its big-endian offsets in a separate
/// column. The first and last endpoints are implicit.
fn follow_edge(trie: &[u8], key: u8) -> Option<&[u8]> {
    let (&head, body) = trie.split_first()?;
    if head < 0x80 {
        return (head == key).then_some(body);
    }
    if head < 0xC0 {
        return None;
    }

    let (branch, body) = varint(head, 0x20, body)?;
    let count = match branch & 0xFF {
        0 => 256,
        count => count,
    };
    let width = (branch >> 8) + 1;
    if width > 4 {
        return None;
    }
    let (labels, body) = body.split_at_checked(count)?;
    let index = labels.binary_search(&key).ok()?;
    let (offsets, children) = body.split_at_checked((count - 1) * width)?;
    let child_start = if index == 0 {
        0
    } else {
        branch_offset(offsets, count - 1, index - 1)?
    };
    let child_end = if index + 1 == count {
        children.len()
    } else {
        branch_offset(offsets, count - 1, index)?
    };

    children.get(child_start..child_end)
}

fn branch_offset(offsets: &[u8], stride: usize, index: usize) -> Option<usize> {
    let mut offset = 0u32;
    let mut position = index;
    // The branch header limits offsets to four bytes and the caller
    // supplies one column of each offset byte per stride.
    while position < offsets.len() {
        offset = (offset << 8) | u32::from(offsets[position]);
        position += stride;
    }
    usize::try_from(offset).ok()
}

fn take_value(trie: &[u8]) -> (bool, &[u8]) {
    if let Some((&head @ 0x80..=0x9F, body)) = trie.split_first() {
        return varint(head, 0x10, body).map_or((false, &[]), |(_, tail)| (true, tail));
    }
    (false, trie)
}

/// In the ZeroTrie varint encoding each continuation adds the lead byte's
/// value capacity to the decoded integer.
fn varint(head: u8, capacity: u8, mut tail: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = usize::from(head & (capacity - 1));
    let mut more = head & capacity != 0;
    while more {
        let (&byte, rest) = tail.split_first()?;
        value = value
            .checked_mul(128)?
            .checked_add(usize::from((byte & 0x7F) + capacity))?;
        more = byte & 0x80 != 0;
        tail = rest;
    }
    Some((value, tail))
}
