use crate::hash::FxHashMap;

use super::{u16_at, u32_at};

const CHARSET: u16 = 15;
const CHAR_STRINGS: u16 = 17;
const PRIVATE: u16 = 18;
const LOCAL_SUBRS: u16 = 19;
const FONT_MATRIX: u16 = 0x0C07;
const ROS: u16 = 0x0C1E;
const CID_COUNT: u16 = 0x0C22;
const FD_ARRAY: u16 = 0x0C24;
const FD_SELECT: u16 = 0x0C25;
const STANDARD_STRINGS: usize = 391;
const IDENTITY_MATRIX: &[u8] = &[140, 139, 139, 140, 139, 139];
// DICT real numbers use packed decimal nibbles (0.001 is 0/A/0/0/1/F).
const DEFAULT_MATRIX: &[u8] = &[
    30, 0x0A, 0x00, 0x1F, 139, 139, 30, 0x0A, 0x00, 0x1F, 139, 139,
];

/// Builds a CID-keyed CFF font whose CIDs match the subset's glyph order.
/// Whole subroutine indexes preserve call biases and hinting in the retained
/// charstrings. Font dictionaries are shared by all glyphs that use them.
pub(super) fn subset(source: &[u8], glyphs: &[u16]) -> Option<Vec<u8>> {
    let [1, _, header_size, _, ..] = *source else {
        return None;
    };
    let mut cursor = usize::from(header_size);
    if cursor < 4 || glyphs.is_empty() {
        return None;
    }

    let names = Index::read(source, &mut cursor)?;
    let top = Index::read(source, &mut cursor)?.get(0)?;
    let strings = Index::read(source, &mut cursor)?;
    let globals_start = cursor;
    Index::read(source, &mut cursor)?;
    let globals = source.get(globals_start..cursor)?;
    let mut charstrings_offset = offset(top, CHAR_STRINGS)?;
    let chars = Index::read(source, &mut charstrings_offset)?;
    let selected = glyphs
        .iter()
        .map(|&id| chars.get(usize::from(id)))
        .collect::<Option<Vec<_>>>()?;

    // Name-keyed OpenType CFF fonts have a single private dictionary at the
    // top level. CID-keyed fonts select one of several dictionaries per glyph.
    let mut dictionaries = Vec::new();
    let mut fd_for_glyph = Vec::with_capacity(glyphs.len());
    if let Some(mut array_offset) = offset(top, FD_ARRAY) {
        let indexes = Index::read(source, &mut array_offset)?;
        let selection = Selection::read(source.get(offset(top, FD_SELECT)?..)?, chars.count)?;
        let mut assigned = [None; 256];
        for &glyph in glyphs {
            let from = usize::from(selection.lookup(usize::from(glyph))?);
            let fd = match assigned[from] {
                Some(index) => index,
                None => {
                    let index = u8::try_from(dictionaries.len()).ok()?;
                    assigned[from] = Some(index);
                    let dict = indexes.get(from)?;
                    dictionaries.push((dict, private_range(dict)?));
                    index
                }
            };
            fd_for_glyph.push(fd);
        }
    } else {
        dictionaries.push((&[][..], private_range(top)?));
        fd_for_glyph.resize(glyphs.len(), 0);
    }

    let mut text = (0..strings.count)
        .map(|id| strings.get(id))
        .collect::<Option<Vec<_>>>()?;
    let registry = string_id(&mut text, b"Adobe")?;
    let ordering = string_id(&mut text, b"Identity")?;
    // CID readers recognize the ROS entry at the start of the Top DICT.
    let mut top_dict = Vec::new();
    integer(&mut top_dict, registry);
    integer(&mut top_dict, ordering);
    integer(&mut top_dict, 0);
    operator(&mut top_dict, ROS);
    top_dict.extend_from_slice(&copy_properties(top)?);
    let top_has_matrix = has_matrix(top);
    let keeps_fd_scale = !top_has_matrix && dictionaries.iter().any(|(dict, _)| has_matrix(dict));
    if !top_has_matrix {
        // A Font DICT matrix supplies the scale when the original Top DICT
        // has none. Make both defaults explicit without applying it twice.
        append_matrix(
            &mut top_dict,
            if keeps_fd_scale {
                IDENTITY_MATRIX
            } else {
                DEFAULT_MATRIX
            },
        );
    }
    integer(&mut top_dict, i32::try_from(glyphs.len()).ok()?);
    operator(&mut top_dict, CID_COUNT);
    let charset_slot = reserve_offset(&mut top_dict, CHARSET);
    let charstrings_slot = reserve_offset(&mut top_dict, CHAR_STRINGS);
    let fd_select_slot = reserve_offset(&mut top_dict, FD_SELECT);
    let fd_array_slot = reserve_offset(&mut top_dict, FD_ARRAY);

    let mut out = vec![1, 0, 4, 4];
    append_index(&mut out, &[names.get(0)?])?;
    let top_start = append_index(&mut out, &[top_dict.as_slice()])?;
    append_index(&mut out, &text)?;
    out.extend_from_slice(globals);

    let charset_at = out.len();
    if glyphs.len() == 1 {
        out.push(0);
    } else {
        // Format 2 describes consecutive CIDs in one range beginning at one.
        out.extend_from_slice(&[2, 0, 1]);
        out.extend_from_slice(&u16::try_from(glyphs.len() - 2).ok()?.to_be_bytes());
    }

    let fd_select_at = out.len();
    out.push(0);
    out.extend_from_slice(&fd_for_glyph);

    let charstrings_at = out.len();
    append_index(&mut out, &selected)?;

    let private_limit = out.len().checked_add(source.len())?;
    let mut private_offsets = FxHashMap::default();
    let mut fd_dicts = Vec::with_capacity(dictionaries.len());
    for (original, private) in dictionaries {
        let mut dict = copy_properties(original)?;
        if !has_matrix(original) {
            append_matrix(
                &mut dict,
                if keeps_fd_scale {
                    DEFAULT_MATRIX
                } else {
                    IDENTITY_MATRIX
                },
            );
        }
        let (length, start) = if let Some((offset, length)) = private {
            let private_start = if let Some(&cached) = private_offsets.get(&(offset, length)) {
                cached
            } else {
                let start = out.len();
                copy_private(source, offset, length, private_limit, &mut out)?;
                private_offsets.insert((offset, length), start);
                start
            };
            (
                i32::try_from(length).ok()?,
                i32::try_from(private_start).ok()?,
            )
        } else {
            (0, 0)
        };
        integer(&mut dict, length);
        integer(&mut dict, start);
        operator(&mut dict, PRIVATE);
        fd_dicts.push(dict);
    }
    let fd_array_at = out.len();
    let dicts: Vec<_> = fd_dicts.iter().map(Vec::as_slice).collect();
    append_index(&mut out, &dicts)?;

    for (slot, value) in [
        (charset_slot, charset_at),
        (charstrings_slot, charstrings_at),
        (fd_select_slot, fd_select_at),
        (fd_array_slot, fd_array_at),
    ] {
        out[top_start + slot..top_start + slot + 4]
            .copy_from_slice(&i32::try_from(value).ok()?.to_be_bytes());
    }
    Some(out)
}

fn has_matrix(dict: &[u8]) -> bool {
    Entries::new(dict).any(|entry| entry.is_some_and(|entry| entry.operator == FONT_MATRIX))
}

fn append_matrix(dict: &mut Vec<u8>, values: &[u8]) {
    dict.extend_from_slice(values);
    operator(dict, FONT_MATRIX);
}

fn private_range(dict: &[u8]) -> Option<Option<(usize, usize)>> {
    for entry in Entries::new(dict) {
        let entry = entry?;
        if entry.operator == PRIVATE {
            let (length, rest) = operand(entry.arguments)?;
            let (offset, _) = operand(rest)?;
            let length = usize::try_from(length?).ok()?;
            let offset = usize::try_from(offset?).ok()?;
            return Some((length != 0).then_some((offset, length)));
        }
    }
    Some(None)
}

fn copy_private(
    source: &[u8],
    offset: usize,
    length: usize,
    limit: usize,
    out: &mut Vec<u8>,
) -> Option<()> {
    let end = offset.checked_add(length)?;
    let dict = source.get(offset..end)?;
    let subrs = offset_in_dictionary(dict, LOCAL_SUBRS)?;
    let start = out.len();
    if let Some(relative) = subrs {
        if relative < dict.len() {
            return None;
        }
        let start_index = offset.checked_add(relative)?;
        let mut end_index = start_index;
        Index::read(source, &mut end_index)?;
        let size = start
            .checked_add(relative)?
            .checked_add(end_index - start_index)?;
        if size > limit {
            return None;
        }
        out.extend_from_slice(dict);
        out.resize(start + relative, 0);
        out.extend_from_slice(source.get(start_index..end_index)?);
    } else {
        if start.checked_add(dict.len())? > limit {
            return None;
        }
        out.extend_from_slice(dict);
    }
    Some(())
}

fn offset(dict: &[u8], key: u16) -> Option<usize> {
    offset_in_dictionary(dict, key)?.filter(|&value| value != 0)
}

fn offset_in_dictionary(dict: &[u8], key: u16) -> Option<Option<usize>> {
    let mut result = None;
    for entry in Entries::new(dict) {
        let entry = entry?;
        if entry.operator == key {
            result = Some(usize::try_from(operand(entry.arguments)?.0?).ok()?);
        }
    }
    Some(result)
}

fn copy_properties(dict: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    for entry in Entries::new(dict) {
        let entry = entry?;
        // Names, metrics, and transforms are independent of file offsets.
        if matches!(entry.operator, 0..=5 | 13 | 14 | 0x0C00..=0x0C08 | 0x0C1F..=0x0C21 | 0x0C23 | 0x0C26)
        {
            output.extend_from_slice(entry.bytes);
        }
    }
    Some(output)
}

fn string_id(strings: &mut Vec<&[u8]>, target: &'static [u8]) -> Option<i32> {
    let index = strings
        .iter()
        .position(|&text| text == target)
        .unwrap_or_else(|| {
            let index = strings.len();
            strings.push(target);
            index
        });
    Some(i32::from(u16::try_from(STANDARD_STRINGS + index).ok()?))
}

fn reserve_offset(dict: &mut Vec<u8>, key: u16) -> usize {
    dict.push(29);
    let slot = dict.len();
    dict.extend_from_slice(&[0; 4]);
    operator(dict, key);
    slot
}

fn operator(dict: &mut Vec<u8>, key: u16) {
    if key > u16::from(u8::MAX) {
        dict.push((key >> 8) as u8);
    }
    dict.push(key as u8);
}

fn integer(dict: &mut Vec<u8>, value: i32) {
    if (-107..=107).contains(&value) {
        dict.push((value + 139) as u8);
    } else if let Ok(value) = i16::try_from(value) {
        dict.push(28);
        dict.extend_from_slice(&value.to_be_bytes());
    } else {
        dict.push(29);
        dict.extend_from_slice(&value.to_be_bytes());
    }
}

/// A CFF1 INDEX has one-based offsets and an extra terminal offset.
struct Index<'a> {
    count: usize,
    width: usize,
    offsets: &'a [u8],
    data: &'a [u8],
}

impl<'a> Index<'a> {
    fn read(source: &'a [u8], cursor: &mut usize) -> Option<Self> {
        let count = usize::from(u16_at(source, *cursor)?);
        *cursor += 2;
        if count == 0 {
            return Some(Self {
                count,
                width: 0,
                offsets: &[],
                data: &[],
            });
        }
        let width = usize::from(*source.get(*cursor)?);
        if !(1..=4).contains(&width) {
            return None;
        }
        *cursor += 1;
        let offsets_end = *cursor + (count + 1) * width;
        let offsets = source.get(*cursor..offsets_end)?;
        let mut previous = 1;
        if index_offset(offsets.get(..width)?) != 1 {
            return None;
        }
        for offset in offsets.chunks_exact(width).skip(1) {
            let offset = index_offset(offset);
            if offset < previous {
                return None;
            }
            previous = offset;
        }
        let end = offsets_end.checked_add(previous - 1)?;
        let data = source.get(offsets_end..end)?;
        *cursor = end;
        Some(Self {
            count,
            width,
            offsets,
            data,
        })
    }

    fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index >= self.count {
            return None;
        }
        let at = index * self.width;
        let up_to = at + self.width;
        let first = index_offset(&self.offsets[at..up_to]) - 1;
        let last = index_offset(&self.offsets[up_to..up_to + self.width]) - 1;
        self.data.get(first..last)
    }
}

fn index_offset(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |value, &byte| (value << 8) | usize::from(byte))
}

fn append_index(out: &mut Vec<u8>, items: &[&[u8]]) -> Option<usize> {
    out.extend_from_slice(&u16::try_from(items.len()).ok()?.to_be_bytes());
    if items.is_empty() {
        return Some(out.len());
    }
    let end = items.iter().try_fold(1_u32, |offset, item| {
        offset.checked_add(u32::try_from(item.len()).ok()?)
    })?;
    let width = if end <= 0xFF {
        1
    } else if end <= 0xFFFF {
        2
    } else if end <= 0xFFFFFF {
        3
    } else {
        4
    };
    out.push(width as u8);
    let mut offset = 1_u32;
    for item in items {
        out.extend_from_slice(&offset.to_be_bytes()[4 - width..]);
        offset += item.len() as u32;
    }
    out.extend_from_slice(&end.to_be_bytes()[4 - width..]);
    let data = out.len();
    for item in items {
        out.extend_from_slice(item);
    }
    Some(data)
}

struct Entry<'a> {
    operator: u16,
    arguments: &'a [u8],
    bytes: &'a [u8],
}

struct Entries<'a>(&'a [u8]);

impl<'a> Entries<'a> {
    fn new(dict: &'a [u8]) -> Self {
        Self(dict)
    }

    fn read(dict: &'a [u8]) -> Option<(Entry<'a>, &'a [u8])> {
        let mut args = dict;
        while matches!(args.first(), Some(28..=30 | 32..=254)) {
            args = operand(args)?.1;
        }
        let (&first, rest) = args.split_first()?;
        let (operator, rest) = if first == 12 {
            let (&second, rest) = rest.split_first()?;
            (u16::from_be_bytes([12, second]), rest)
        } else {
            if first > 27 {
                return None;
            }
            (u16::from(first), rest)
        };
        let arguments = &dict[..dict.len() - args.len()];
        let bytes = &dict[..dict.len() - rest.len()];
        Some((
            Entry {
                operator,
                arguments,
                bytes,
            },
            rest,
        ))
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = Option<Entry<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        match Self::read(self.0) {
            Some((entry, rest)) => {
                self.0 = rest;
                Some(Some(entry))
            }
            None => {
                self.0 = &[];
                Some(None)
            }
        }
    }
}

/// A DICT operand with its encoded extent. A decimal is only copied verbatim.
fn operand(input: &[u8]) -> Option<(Option<i32>, &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (value, length) = match tag {
        28 => (Some(i32::from(u16_at(rest, 0)? as i16)), 2),
        29 => (Some(u32_at(rest, 0)? as i32), 4),
        30 => (
            None,
            1 + rest
                .iter()
                .position(|byte| byte & 15 == 15 || byte >> 4 == 15)?,
        ),
        32..=246 => (Some(i32::from(tag) - 139), 0),
        247..=250 => (
            Some(108 + 256 * i32::from(tag - 247) + i32::from(*rest.first()?)),
            1,
        ),
        251..=254 => (
            Some(-108 - 256 * i32::from(tag - 251) - i32::from(*rest.first()?)),
            1,
        ),
        _ => return None,
    };
    Some((value, rest.get(length..)?))
}

enum Selection<'a> {
    Direct(&'a [u8]),
    Ranges(Vec<(u16, u8)>),
}

impl<'a> Selection<'a> {
    fn read(bytes: &'a [u8], glyphs: usize) -> Option<Self> {
        match bytes.first()? {
            0 => Some(Self::Direct(bytes.get(1..1 + glyphs)?)),
            3 => {
                let count = usize::from(u16_at(bytes, 1)?);
                let end = 3 + count * 3;
                let ranges = bytes
                    .get(3..end)?
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|range| (u16::from_be_bytes([range[0], range[1]]), range[2]))
                    .collect::<Vec<_>>();
                let sentinel = usize::from(u16_at(bytes, end)?);
                if sentinel != glyphs
                    || ranges.first()?.0 != 0
                    || !ranges.windows(2).all(|pair| pair[0].0 < pair[1].0)
                    || usize::from(ranges.last()?.0) >= sentinel
                {
                    return None;
                }
                Some(Self::Ranges(ranges))
            }
            _ => None,
        }
    }

    fn lookup(&self, glyph: usize) -> Option<u8> {
        match self {
            Self::Direct(indices) => indices.get(glyph).copied(),
            Self::Ranges(ranges) => {
                let next = ranges.partition_point(|&(start, _)| usize::from(start) <= glyph);
                ranges.get(next.checked_sub(1)?).map(|&(_, index)| index)
            }
        }
    }
}
