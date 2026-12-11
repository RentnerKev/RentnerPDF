//! The `name` table: the font's names and other strings.

use std::fmt::{self, Display, Formatter, Write as _};

use super::ReadError;
use super::read::{Records, field};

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
        let storage: u16 = field(self.data, 4);
        let strings = self
            .data
            .get(usize::from(storage)..)
            .unwrap_or_default();
        let start = usize::from(record.offset);
        let bytes = strings.get(start..start + usize::from(record.length))?;
        let encoding = match (record.platform_id, record.encoding_id) {
            (0, _) | (3, 0 | 1 | 10) => Encoding::Utf16Be,
            (1, 0) => Encoding::MacRoman,
            _ => Encoding::Unknown,
        };
        Some(NameString { bytes, encoding })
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
