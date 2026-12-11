//! The `name` table: the font's names and other strings.

use std::fmt::{self, Display, Formatter, Write as _};

use super::ReadError;
use super::read::{Records, field, read};

/// The name ID of the PostScript name.
pub const POSTSCRIPT_NAME: u16 = 6;

/// The `name` table.
#[derive(Clone, Copy)]
pub struct Name<'a> {
    data: &'a [u8],
    records: Records<'a>,
}

impl<'a> Name<'a> {
    /// The size of the version 0 header.
    const SIZE: usize = 6;
    /// The size of a name record.
    const RECORD: usize = 12;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        let count: u16 = field(data, 2);
        Ok(Self {
            data,
            records: Records::new(data, Self::SIZE, usize::from(count), Self::RECORD),
        })
    }

    /// The name records, in table order.
    pub fn records(self) -> impl Iterator<Item = NameRecord> + 'a {
        self.records.iter().map(|record| NameRecord {
            platform_id: field(record, 0),
            encoding_id: field(record, 2),
            language_id: field(record, 4),
            name_id: field(record, 6),
            length: field(record, 8),
            offset: field(record, 10),
        })
    }

    /// The string of `record`; `None` if it lies outside the table.
    pub fn string(&self, record: &NameRecord) -> Option<NameString<'a>> {
        let bytes = self.string_bytes(record.offset, record.length)?;
        let encoding = match (record.platform_id, record.encoding_id) {
            (0, _) | (3, 0 | 1 | 10) => Encoding::Utf16Be,
            (1, 0) => Encoding::MacRoman,
            _ => Encoding::Unknown,
        };
        Some(NameString { bytes, encoding })
    }

    /// Picks a decodable name by language, preferring US English, English,
    /// an unspecified language, and then the first remaining record.
    pub fn english_or_first(self, name_id: u16) -> Option<NameString<'a>> {
        let mut best = None;
        for record in self.records().filter(|record| record.name_id == name_id) {
            let Some(name) = self
                .string(&record)
                .filter(|name| name.encoding != Encoding::Unknown)
            else {
                continue;
            };
            let rank = self.language_rank(&record);
            if rank == 3 {
                return Some(name);
            }
            if best.is_none_or(|(best_rank, _)| rank > best_rank) {
                best = Some((rank, name));
            }
        }
        best.map(|(_, name)| name)
    }

    fn string_bytes(&self, offset: u16, length: u16) -> Option<&'a [u8]> {
        let storage = usize::from(field::<u16>(self.data, 4));
        let strings = self.data.get(storage..).unwrap_or_default();
        let start = usize::from(offset);
        strings.get(start..start + usize::from(length))
    }

    fn language_rank(&self, record: &NameRecord) -> u8 {
        let language = record.language_id;
        if field::<u16>(self.data, 0) == 1 && language >= 0x8000 {
            return self.language_tag(language - 0x8000).map_or(1, |tag| {
                if !tag.chars().all(|ch| ch.is_ascii()) {
                    1
                } else if tag.chars().eq("en-US".chars()) {
                    3
                } else if tag.chars().eq("en".chars()) {
                    2
                } else {
                    0
                }
            });
        }
        match (record.platform_id, language) {
            (3, 0x0409) => 3,
            (1, 0) => 2,
            (1, 1..=94 | 128..=151) => 0,
            (3, id) if WINDOWS_LANGUAGES.binary_search(&id).is_ok() => 0,
            _ => 1,
        }
    }

    fn language_tag(&self, index: u16) -> Option<NameString<'a>> {
        let count = usize::from(field::<u16>(self.data, 2));
        let tags = Self::SIZE + count * Self::RECORD;
        let tag_count = read::<u16>(self.data, tags)?;
        let records = Records::new(self.data, tags + 2, usize::from(tag_count), 4);
        let tag = records.get(usize::from(index))?;
        Some(NameString {
            bytes: self.string_bytes(field(tag, 2), field(tag, 0))?,
            encoding: Encoding::Utf16Be,
        })
    }
}

// Recognized OpenType Windows language IDs from read-fonts 0.47's name
// table (adapted from Skia). Only recognition is needed to rank names.
#[rustfmt::skip]
const WINDOWS_LANGUAGES: &[u16] = &[
    0x0401, 0x0402, 0x0403, 0x0404, 0x0405, 0x0406, 0x0407, 0x0408, 0x0409,
    0x040A, 0x040B, 0x040C, 0x040D, 0x040E, 0x040F, 0x0410, 0x0411, 0x0412,
    0x0413, 0x0414, 0x0415, 0x0416, 0x0417, 0x0418, 0x0419, 0x041A, 0x041B,
    0x041C, 0x041D, 0x041E, 0x041F, 0x0420, 0x0421, 0x0422, 0x0423, 0x0424,
    0x0425, 0x0426, 0x0427, 0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D,
    0x042E, 0x042F, 0x0432, 0x0434, 0x0435, 0x0436, 0x0437, 0x0438, 0x0439,
    0x043A, 0x043B, 0x043E, 0x043F, 0x0440, 0x0441, 0x0442, 0x0443, 0x0444,
    0x0445, 0x0446, 0x0447, 0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D,
    0x044E, 0x044F, 0x0450, 0x0451, 0x0452, 0x0453, 0x0454, 0x0456, 0x0457,
    0x045A, 0x045B, 0x045D, 0x045E, 0x0461, 0x0462, 0x0463, 0x0464, 0x0465,
    0x0468, 0x046A, 0x046B, 0x046C, 0x046D, 0x046E, 0x046F, 0x0470, 0x0478,
    0x047A, 0x047C, 0x047E, 0x0480, 0x0481, 0x0482, 0x0483, 0x0484, 0x0485,
    0x0486, 0x0487, 0x0488, 0x048C, 0x0491, 0x0801, 0x0804, 0x0807, 0x0809,
    0x080A, 0x080C, 0x0810, 0x0813, 0x0814, 0x0816, 0x081A, 0x081D, 0x082C,
    0x082E, 0x083B, 0x083C, 0x083E, 0x0843, 0x0845, 0x0850, 0x085D, 0x085F,
    0x086B, 0x0C01, 0x0C04, 0x0C07, 0x0C09, 0x0C0A, 0x0C0C, 0x0C1A, 0x0C3B,
    0x0C6B, 0x1001, 0x1004, 0x1007, 0x1009, 0x100A, 0x100C, 0x101A, 0x103B,
    0x1401, 0x1404, 0x1407, 0x1409, 0x140A, 0x140C, 0x141A, 0x143B, 0x1801,
    0x1809, 0x180A, 0x180C, 0x181A, 0x183B, 0x1C01, 0x1C09, 0x1C0A, 0x1C1A,
    0x1C3B, 0x2001, 0x2009, 0x200A, 0x201A, 0x203B, 0x2401, 0x2409, 0x240A,
    0x241A, 0x243B, 0x2801, 0x2809, 0x280A, 0x281A, 0x2C01, 0x2C09, 0x2C0A,
    0x2C1A, 0x3001, 0x3009, 0x300A, 0x301A, 0x3401, 0x3409, 0x340A, 0x3801,
    0x380A, 0x3C01, 0x3C0A, 0x4001, 0x4009, 0x400A, 0x4409, 0x440A, 0x4809,
    0x480A, 0x4C0A, 0x500A, 0x540A,
];

#[cfg(test)]
mod tests {
    use super::Name;

    #[test]
    #[allow(clippy::unwrap_used, reason = "the synthetic name table is valid")]
    fn prefers_english_language_tags_and_then_platform_english() {
        let mut table = Vec::new();
        let mut strings = Vec::new();
        let mut add_words = |words: &[u16]| {
            table.extend(words.iter().flat_map(|word| word.to_be_bytes()));
        };
        // Header, three name records, language tag count and one language tag.
        add_words(&[1, 3, 48]);
        for (platform, encoding, language, text) in [
            (3, 1, 0x040C, "French"),
            (0, 4, 0x8000, "US English"),
            (1, 0, 0, "English"),
        ] {
            let offset = strings.len();
            if platform == 1 {
                strings.extend_from_slice(text.as_bytes());
            } else {
                strings.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
            }
            add_words(&[
                platform,
                encoding,
                language,
                1,
                (strings.len() - offset) as u16,
                offset as u16,
            ]);
        }
        add_words(&[1, 10, strings.len() as u16]);
        table.extend(strings);
        let tag_offset = table.len();
        table.extend("en-US".encode_utf16().flat_map(u16::to_be_bytes));
        let preferred = |data: &[u8]| {
            Name::read(data)
                .unwrap()
                .english_or_first(1)
                .unwrap()
                .to_string()
        };
        assert_eq!(preferred(&table), "US English");
        table.truncate(tag_offset);
        table.extend("de-DE".encode_utf16().flat_map(u16::to_be_bytes));
        assert_eq!(preferred(&table), "English");
    }
}

/// An entry of the `name` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameRecord {
    /// The platform: 0 Unicode, 1 Macintosh, 3 Windows.
    pub platform_id: u16,
    /// The platform-specific encoding.
    pub encoding_id: u16,
    /// The platform-specific language.
    pub language_id: u16,
    /// What the string names, such as [`POSTSCRIPT_NAME`].
    pub name_id: u16,
    length: u16,
    offset: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Encoding {
    Utf16Be,
    MacRoman,
    /// An encoding the reader does not decode: the string reads as empty.
    #[default]
    Unknown,
}

/// A string of the `name` table in its encoding.
#[derive(Clone, Copy, Debug, Default)]
pub struct NameString<'a> {
    bytes: &'a [u8],
    encoding: Encoding,
}

impl<'a> NameString<'a> {
    /// The characters. A lone surrogate becomes U+FFFD and a trailing odd
    /// byte of UTF-16 is dropped; strings in other encodings than UTF-16
    /// and Mac Roman are empty.
    pub fn chars(self) -> impl Iterator<Item = char> + 'a {
        let (bytes, encoding) = (self.bytes, self.encoding);
        let mut pos = 0;
        std::iter::from_fn(move || {
            let unit = |pos: usize| -> Option<u32> {
                Some(u32::from(u16::from_be_bytes([
                    *bytes.get(pos)?,
                    *bytes.get(pos + 1)?,
                ])))
            };
            match encoding {
                Encoding::Utf16Be => {
                    let high = unit(pos)?;
                    pos += 2;
                    if !(0xD800..0xDC00).contains(&high) {
                        return Some(char::from_u32(high).unwrap_or(char::REPLACEMENT_CHARACTER));
                    }
                    let Some(low) = unit(pos) else {
                        return Some(char::REPLACEMENT_CHARACTER);
                    };
                    if !(0xDC00..=0xDFFF).contains(&low) {
                        // Decode the next unit on its own.
                        return Some(char::REPLACEMENT_CHARACTER);
                    }
                    pos += 2;
                    let code = ((high & 0x3FF) << 10) + (low & 0x3FF) + 0x10000;
                    Some(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
                }
                Encoding::MacRoman => {
                    let byte = *bytes.get(pos)?;
                    pos += 1;
                    Some(mac_roman_decode(byte))
                }
                Encoding::Unknown => None,
            }
        })
    }
}

impl Display for NameString<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.chars().try_for_each(|char| f.write_char(char))
    }
}

/// The character of a Mac Roman byte.
pub fn mac_roman_decode(byte: u8) -> char {
    match byte.checked_sub(0x80) {
        Some(index) => char::from_u32(u32::from(MAC_ROMAN[usize::from(index)]))
            .unwrap_or(char::REPLACEMENT_CHARACTER),
        None => char::from(byte),
    }
}

/// The Mac Roman byte of `char`, if Mac Roman has one.
pub fn mac_roman_encode(char: char) -> Option<u8> {
    let code = u16::try_from(u32::from(char)).ok()?;
    if code < 0x80 {
        return u8::try_from(code).ok();
    }
    let index = MAC_ROMAN.iter().position(|&mapped| mapped == code)?;
    u8::try_from(index + 0x80).ok()
}

/// The Unicode values of the Mac Roman bytes 0x80 to 0xFF.
#[rustfmt::skip]
static MAC_ROMAN: [u16; 128] = [
    196, 197, 199, 201, 209, 214, 220, 225, 224, 226, 228, 227, 229, 231, 233,
    232, 234, 235, 237, 236, 238, 239, 241, 243, 242, 244, 246, 245, 250, 249,
    251, 252, 8224, 176, 162, 163, 167, 8226, 182, 223, 174, 169, 8482, 180,
    168, 8800, 198, 216, 8734, 177, 8804, 8805, 165, 181, 8706, 8721, 8719,
    960, 8747, 170, 186, 937, 230, 248, 191, 161, 172, 8730, 402, 8776, 8710,
    171, 187, 8230, 160, 192, 195, 213, 338, 339, 8211, 8212, 8220, 8221, 8216,
    8217, 247, 9674, 255, 376, 8260, 8364, 8249, 8250, 64257, 64258, 8225, 183,
    8218, 8222, 8240, 194, 202, 193, 203, 200, 205, 206, 207, 204, 211, 212,
    63743, 210, 218, 219, 217, 305, 710, 732, 175, 728, 729, 730, 184, 733,
    731, 711,
];
