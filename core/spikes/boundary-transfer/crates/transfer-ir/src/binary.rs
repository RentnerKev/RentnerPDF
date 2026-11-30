//! Candidate c: compact binary IR with a string table.
//!
//! Layout (all integers little-endian, `varint` = unsigned LEB128 ≤ 5 bytes):
//!
//! ```text
//! header   magic "RPIR", version u8, 3 reserved bytes,
//!          u32 start of string bytes, u32 start of string lengths
//! document title (varint: 0 = none, n = string n − 1), page count (varint), pages
//! node     kind u8 (0 page, 1 view, 2 text, 3 table), flags u8 (1 class, 2 style, 4 role)
//!          [class: varint string], [style], [role: u8], then by kind:
//!          page/view: child count (varint), children
//!          text:      varint string
//!          table:     column count, row count (varints), columns
//! style    mask u8 (1 w, 2 h, 4 p, 8 m, 16 fs, 32 fw, 64 color, 128 bg),
//!          f32 for w h p m fs, varint for fw, varint string for color bg
//! column   varint header string, flags u8 (1 width, 2 align, 4 integer values),
//!          [width f32], [align u8], text values: row count × varint string,
//!          integer values: zero padding to an 8-byte offset, row count × f64
//! strings  UTF-8 bytes of all strings (one `encodeInto` in JavaScript),
//!          then count (varint) and count × varint UTF-16 length
//! ```

use std::borrow::Cow;

use crate::buffers::utf8_ends;
use crate::error::DecodeError;
use crate::ir::{
    Align, Column, ColumnValues, Document, Element, IR_VERSION, Node, Role, Style, Table, Text,
    to_int, validate_columns, validate_document,
};

/// Magic bytes at the start of every binary payload.
pub const BINARY_MAGIC: [u8; 4] = *b"RPIR";
/// Binary format version understood by [`decode_binary`].
pub const BINARY_VERSION: u8 = 1;

const HEADER_LEN: usize = 16;
/// Same nesting limit as serde_json's default recursion limit.
const MAX_DEPTH: usize = 128;

const FLAG_CLASS: u8 = 1;
const FLAG_STYLE: u8 = 2;
const FLAG_ROLE: u8 = 4;

const COLUMN_WIDTH: u8 = 1;
const COLUMN_ALIGN: u8 = 2;
const COLUMN_INT: u8 = 4;

fn error(message: &'static str, offset: usize) -> DecodeError {
    DecodeError::new(format!("{message} at byte {offset}"))
}

/// Decodes a binary payload; all strings borrow from `bytes`.
///
/// # Errors
///
/// Returns [`DecodeError`] for a malformed payload or an invalid document.
pub fn decode_binary(bytes: &[u8]) -> Result<Document<'_>, DecodeError> {
    if bytes.len() < HEADER_LEN || bytes[..4] != BINARY_MAGIC {
        return Err(DecodeError::new("not a binary RentnerPDF IR payload"));
    }
    if bytes[4] != BINARY_VERSION {
        return Err(DecodeError::new("unsupported binary format version"));
    }
    let strings_start = read_u32(bytes, 8) as usize;
    let lengths_start = read_u32(bytes, 12) as usize;
    if !(HEADER_LEN <= strings_start
        && strings_start <= lengths_start
        && lengths_start <= bytes.len())
    {
        return Err(DecodeError::new("binary section offsets out of range"));
    }
    let strings = StringTable::read(
        &bytes[strings_start..lengths_start],
        &bytes[lengths_start..],
        lengths_start,
    )?;
    let mut reader = Decoder {
        cursor: Cursor {
            bytes: &bytes[..strings_start],
            pos: HEADER_LEN,
        },
        strings,
    };
    let title = match reader.cursor.varint()? {
        0 => None,
        index => Some(reader.string(index - 1)?),
    };
    let page_count = reader.cursor.varint()? as usize;
    let mut pages = Vec::with_capacity(page_count.min(4096));
    for _ in 0..page_count {
        pages.push(reader.node(0)?);
    }
    if reader.cursor.pos != strings_start {
        return Err(error(
            "unexpected bytes after the node stream",
            reader.cursor.pos,
        ));
    }
    let document = Document {
        version: IR_VERSION,
        title,
        pages,
    };
    validate_document(&document).map_err(DecodeError::new)?;
    Ok(document)
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// All strings of the document, sliced from one UTF-8 buffer.
struct StringTable<'a> {
    text: &'a str,
    /// Cumulative end byte offset of each string.
    ends: Vec<u32>,
}

impl<'a> StringTable<'a> {
    fn read(utf8: &'a [u8], lengths: &[u8], offset: usize) -> Result<Self, DecodeError> {
        let text = std::str::from_utf8(utf8)
            .map_err(|_| DecodeError::new("string table is not valid UTF-8"))?;
        let mut reader = Cursor {
            bytes: lengths,
            pos: 0,
        };
        let count = reader.varint()? as usize;
        if count > lengths.len() {
            return Err(error("string count exceeds the length table", offset));
        }
        let mut utf16_ends = Vec::with_capacity(count);
        let mut end = 0_u32;
        for _ in 0..count {
            end = end
                .checked_add(reader.varint()?)
                .ok_or_else(|| error("string lengths overflow", offset + reader.pos))?;
            utf16_ends.push(end);
        }
        if reader.pos != lengths.len() {
            return Err(error("unexpected bytes after the length table", offset));
        }
        let ends = utf8_ends(text, &utf16_ends)?.into_owned();
        Ok(Self { text, ends })
    }

    fn get(&self, index: u32) -> Option<&'a str> {
        let index = index as usize;
        let end = *self.ends.get(index)? as usize;
        let start = if index == 0 {
            0
        } else {
            self.ends[index - 1] as usize
        };
        self.text.get(start..end)
    }
}

/// Reads primitive values from a byte slice.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn u8(&mut self) -> Result<u8, DecodeError> {
        let value = *self
            .bytes
            .get(self.pos)
            .ok_or_else(|| error("unexpected end of payload", self.pos))?;
        self.pos += 1;
        Ok(value)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], DecodeError> {
        let slice = self
            .pos
            .checked_add(len)
            .and_then(|end| self.bytes.get(self.pos..end))
            .ok_or_else(|| error("unexpected end of payload", self.pos))?;
        self.pos += len;
        Ok(slice)
    }

    fn varint(&mut self) -> Result<u32, DecodeError> {
        let mut value = 0_u32;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.u8()?;
            let bits = u32::from(byte & 0x7f);
            if shift == 28 && bits > 0x0f {
                return Err(error("varint overflows u32", self.pos - 1));
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(error("varint longer than 5 bytes", self.pos))
    }

    fn f32(&mut self) -> Result<f32, DecodeError> {
        let bytes = self.take(4)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// Reads nodes; strings resolve against the string table.
struct Decoder<'a> {
    cursor: Cursor<'a>,
    strings: StringTable<'a>,
}

impl<'a> Decoder<'a> {
    fn string(&self, index: u32) -> Result<Cow<'a, str>, DecodeError> {
        self.strings
            .get(index)
            .map(Cow::Borrowed)
            .ok_or_else(|| error("string index out of range", self.cursor.pos))
    }

    fn string_ref(&mut self) -> Result<Cow<'a, str>, DecodeError> {
        let index = self.cursor.varint()?;
        self.string(index)
    }

    fn node(&mut self, depth: usize) -> Result<Node<'a>, DecodeError> {
        if depth >= MAX_DEPTH {
            return Err(error("nodes nested too deeply", self.cursor.pos));
        }
        let kind = self.cursor.u8()?;
        let flags = self.cursor.u8()?;
        let class_name = if flags & FLAG_CLASS != 0 {
            Some(self.string_ref()?)
        } else {
            None
        };
        let style = if flags & FLAG_STYLE != 0 {
            Some(Box::new(self.style()?))
        } else {
            None
        };
        let role = if flags & FLAG_ROLE != 0 {
            Some(self.role()?)
        } else {
            None
        };
        match kind {
            0 | 1 => {
                let count = self.cursor.varint()? as usize;
                let mut children = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    children.push(self.node(depth + 1)?);
                }
                let element = Element {
                    class_name,
                    style,
                    role,
                    children,
                };
                Ok(if kind == 0 {
                    Node::Page(element)
                } else {
                    Node::View(element)
                })
            }
            2 => Ok(Node::Text(Text {
                class_name,
                style,
                role,
                text: self.string_ref()?,
            })),
            3 => {
                let column_count = self.cursor.varint()? as usize;
                let rows = self.cursor.varint()? as usize;
                let mut columns = Vec::with_capacity(column_count.min(64));
                for _ in 0..column_count {
                    columns.push(self.column(rows)?);
                }
                validate_columns(&columns).map_err(|message| error(message, self.cursor.pos))?;
                Ok(Node::Table(Box::new(Table {
                    class_name,
                    style,
                    columns,
                })))
            }
            _ => Err(error("unknown node kind", self.cursor.pos - 2)),
        }
    }

    fn style(&mut self) -> Result<Style<'a>, DecodeError> {
        let mask = self.cursor.u8()?;
        let mut style = Style::default();
        for (bit, field) in [
            (1, &mut style.width),
            (2, &mut style.height),
            (4, &mut style.padding),
            (8, &mut style.margin),
            (16, &mut style.font_size),
        ] {
            if mask & bit != 0 {
                *field = Some(self.cursor.f32()?);
            }
        }
        if mask & 32 != 0 {
            let weight = self.cursor.varint()?;
            style.font_weight = Some(
                u16::try_from(weight)
                    .map_err(|_| error("font weight out of range", self.cursor.pos))?,
            );
        }
        if mask & 64 != 0 {
            style.color = Some(self.string_ref()?);
        }
        if mask & 128 != 0 {
            style.background = Some(self.string_ref()?);
        }
        Ok(style)
    }

    fn role(&mut self) -> Result<Role, DecodeError> {
        Ok(match self.cursor.u8()? {
            0 => Role::H1,
            1 => Role::H2,
            2 => Role::H3,
            3 => Role::P,
            4 => Role::Figure,
            5 => Role::Artifact,
            _ => return Err(error("unknown role", self.cursor.pos - 1)),
        })
    }

    fn column(&mut self, rows: usize) -> Result<Column<'a>, DecodeError> {
        let header = self.string_ref()?;
        let flags = self.cursor.u8()?;
        let width = if flags & COLUMN_WIDTH != 0 {
            Some(self.cursor.f32()?)
        } else {
            None
        };
        let align = if flags & COLUMN_ALIGN != 0 {
            Some(match self.cursor.u8()? {
                0 => Align::Start,
                1 => Align::Center,
                2 => Align::End,
                _ => return Err(error("unknown alignment", self.cursor.pos - 1)),
            })
        } else {
            None
        };
        let values = if flags & COLUMN_INT != 0 {
            let padding = (8 - self.cursor.pos % 8) % 8;
            self.cursor.take(padding)?;
            let bytes = self.cursor.take(
                rows.checked_mul(8)
                    .ok_or_else(|| error("row count too large", self.cursor.pos))?,
            )?;
            let (chunks, _) = bytes.as_chunks::<8>();
            let values = chunks
                .iter()
                .map(|&chunk| to_int(f64::from_le_bytes(chunk)))
                .collect::<Result<Vec<_>, _>>()
                .map_err(DecodeError::new)?;
            ColumnValues::Int(values)
        } else {
            if rows > self.cursor.bytes.len() - self.cursor.pos {
                return Err(error("row count exceeds the payload", self.cursor.pos));
            }
            let mut values = Vec::with_capacity(rows);
            for _ in 0..rows {
                values.push(self.string_ref()?);
            }
            ColumnValues::Text(values)
        };
        Ok(Column {
            header,
            width,
            align,
            values,
        })
    }
}
