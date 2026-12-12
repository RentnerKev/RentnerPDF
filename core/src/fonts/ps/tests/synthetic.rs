//! Synthetic fonts: CFF and Type 1 fonts built around charstrings that
//! exercise every operator and its edge cases, random charstrings and
//! random variations of the tables and dictionaries, compared with
//! read-fonts and skrifa.

use std::fmt::Write as _;

use super::super::tables::STANDARD_ENCODING;
use super::{Random, Recorder, SIZES, compare_cff, compare_outlines, compare_type1};
use crate::fonts::ps::{CffFont, Error, GlyphId, Type1Font};

const TYPE2_OPERATORS: &[(&str, &[u8])] = &[
    ("hstem", &[1]),
    ("vstem", &[3]),
    ("vmoveto", &[4]),
    ("rlineto", &[5]),
    ("hlineto", &[6]),
    ("vlineto", &[7]),
    ("rrcurveto", &[8]),
    ("callsubr", &[10]),
    ("return", &[11]),
    ("endchar", &[14]),
    ("vsindex", &[15]),
    ("blend", &[16]),
    ("hstemhm", &[18]),
    ("hintmask", &[19]),
    ("cntrmask", &[20]),
    ("rmoveto", &[21]),
    ("hmoveto", &[22]),
    ("vstemhm", &[23]),
    ("rcurveline", &[24]),
    ("rlinecurve", &[25]),
    ("vvcurveto", &[26]),
    ("hhcurveto", &[27]),
    ("callgsubr", &[29]),
    ("vhcurveto", &[30]),
    ("hvcurveto", &[31]),
    ("dotsection", &[12, 0]),
    ("div", &[12, 12]),
    ("hflex", &[12, 34]),
    ("flex", &[12, 35]),
    ("hflex1", &[12, 36]),
    ("flex1", &[12, 37]),
];

const TYPE1_OPERATORS: &[(&str, &[u8])] = &[
    ("hstem", &[1]),
    ("vstem", &[3]),
    ("vmoveto", &[4]),
    ("rlineto", &[5]),
    ("hlineto", &[6]),
    ("vlineto", &[7]),
    ("rrcurveto", &[8]),
    ("closepath", &[9]),
    ("callsubr", &[10]),
    ("return", &[11]),
    ("hsbw", &[13]),
    ("endchar", &[14]),
    ("rmoveto", &[21]),
    ("hmoveto", &[22]),
    ("vhcurveto", &[30]),
    ("hvcurveto", &[31]),
    ("dotsection", &[12, 0]),
    ("vstem3", &[12, 1]),
    ("hstem3", &[12, 2]),
    ("seac", &[12, 6]),
    ("sbw", &[12, 7]),
    ("div", &[12, 12]),
    ("callothersubr", &[12, 16]),
    ("pop", &[12, 17]),
    ("setcurrentpoint", &[12, 33]),
];

/// Encodes an integer operand of a charstring.
fn push_int(data: &mut Vec<u8>, value: i32, type1: bool) {
    match value {
        -107..=107 => data.push((value + 139) as u8),
        108..=1131 => {
            let value = value - 108;
            data.extend([(value / 256 + 247) as u8, (value % 256) as u8]);
        }
        -1131..=-108 => {
            let value = -value - 108;
            data.extend([(value / 256 + 251) as u8, (value % 256) as u8]);
        }
        _ if type1 => {
            data.push(255);
            data.extend(value.to_be_bytes());
        }
        _ => match i16::try_from(value) {
            Ok(value) => {
                data.push(28);
                data.extend(value.to_be_bytes());
            }
            Err(_) => {
                data.push(255);
                data.extend(value.wrapping_shl(16).to_be_bytes());
            }
        },
    }
}

/// Assembles a charstring from operator names and numbers: `#xx` is a raw
/// byte, and a number with a fraction a Type 2 16.16 value.
fn assemble(program: &str, type1: bool) -> Vec<u8> {
    let operators = if type1 {
        TYPE1_OPERATORS
    } else {
        TYPE2_OPERATORS
    };
    let mut data = Vec::new();
    for token in program.split_whitespace() {
        if let Some(hex) = token.strip_prefix('#') {
            data.push(u8::from_str_radix(hex, 16).unwrap());
        } else if let Ok(value) = token.parse::<i32>() {
            push_int(&mut data, value, type1);
        } else if let Ok(value) = token.parse::<f64>() {
            assert!(!type1, "{token}");
            data.push(255);
            data.extend(((value * 65536.0).round() as i32).to_be_bytes());
        } else {
            let (_, bytes) = operators
                .iter()
                .find(|(name, _)| *name == token)
                .unwrap_or_else(|| panic!("unknown operator {token}"));
            data.extend_from_slice(bytes);
        }
    }
    data
}

fn type2(program: &str) -> Vec<u8> {
    assemble(program, false)
}

fn type1(program: &str) -> Vec<u8> {
    assemble(program, true)
}

/// An INDEX with 4-byte offsets.
fn index(items: &[Vec<u8>]) -> Vec<u8> {
    if items.is_empty() {
        return vec![0, 0];
    }
    let mut data = u16::try_from(items.len()).unwrap().to_be_bytes().to_vec();
    data.push(4);
    let mut offset = 1u32;
    data.extend(offset.to_be_bytes());
    for item in items {
        offset += u32::try_from(item.len()).unwrap();
        data.extend(offset.to_be_bytes());
    }
    for item in items {
        data.extend_from_slice(item);
    }
    data
}

/// A DICT integer operand in 5 bytes, so that offsets keep their size.
fn int(value: usize) -> Vec<u8> {
    let mut data = vec![29];
    data.extend(i32::try_from(value).unwrap().to_be_bytes());
    data
}

/// A DICT real operand, `-1.5e-3` as BCD nibbles.
fn real(value: &str) -> Vec<u8> {
    let mut nibbles = Vec::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        nibbles.push(match c {
            '0'..='9' => c as u8 - b'0',
            '.' => 0xA,
            'e' if chars.peek() == Some(&'-') => {
                chars.next();
                0xC
            }
            'e' => 0xB,
            '-' => 0xE,
            _ => panic!("{value}"),
        });
    }
    nibbles.push(0xF);
    if nibbles.len() % 2 == 1 {
        nibbles.push(0xF);
    }
    let mut data = vec![30];
    data.extend(nibbles.chunks(2).map(|pair| (pair[0] << 4) | pair[1]));
    data
}

/// A FontMatrix DICT entry.
fn font_matrix(values: [&str; 6]) -> Vec<u8> {
    let mut data: Vec<u8> = values.iter().flat_map(|value| real(value)).collect();
    data.extend([12, 7]);
    data
}

/// A charset or encoding: predefined by its offset, or custom data.
#[derive(Clone)]
enum Table {
    Predefined(usize),
    Custom(Vec<u8>),
}

/// A CFF font with one SID-keyed font and its charstrings and subroutines.
#[derive(Clone, Default)]
struct CffBuilder {
    charstrings: Vec<Vec<u8>>,
    subrs: Vec<Vec<u8>>,
    global_subrs: Vec<Vec<u8>>,
    strings: Vec<Vec<u8>>,
    /// Top DICT entries besides the offsets, such as a FontMatrix.
    top: Vec<u8>,
    /// Private DICT entries besides Subrs.
    private: Vec<u8>,
    charset: Option<Table>,
    encoding: Option<Table>,
}

impl CffBuilder {
    fn build(&self) -> Vec<u8> {
        let name = index(&[b"Synthetic".to_vec()]);
        let strings = index(&self.strings);
        let global_subrs = index(&self.global_subrs);
        let charstrings = index(&self.charstrings);
        let subrs = index(&self.subrs);
        let mut private = self.private.clone();
        if !self.subrs.is_empty() {
            // The subroutines follow the Private DICT.
            private.extend(int(self.private.len() + 6));
            private.push(19);
        }
        let custom = |table: &Option<Table>| match table {
            Some(Table::Custom(data)) => data.clone(),
            _ => Vec::new(),
        };
        let (charset, encoding) = (custom(&self.charset), custom(&self.encoding));
        let top_len = self.top.len()
            + 6 * usize::from(self.charset.is_some())
            + 6 * usize::from(self.encoding.is_some())
            + 6
            + 11;
        let charstrings_offset = 4 + name.len() + 11 + top_len + strings.len() + global_subrs.len();
        let private_offset = charstrings_offset + charstrings.len();
        let charset_offset = private_offset + private.len() + subrs.len();
        let encoding_offset = charset_offset + charset.len();
        let mut top = self.top.clone();
        for (table, offset, operator) in [
            (&self.charset, charset_offset, 15),
            (&self.encoding, encoding_offset, 16),
        ] {
            match table {
                Some(Table::Predefined(offset)) => top.extend(int(*offset)),
                Some(Table::Custom(_)) => top.extend(int(offset)),
                None => continue,
            }
            top.push(operator);
        }
        top.extend(int(charstrings_offset));
        top.push(17);
        top.extend(int(private.len()));
        top.extend(int(private_offset));
        top.push(18);
        assert_eq!(top.len(), top_len);

        let mut data = vec![1, 0, 4, 4];
        for part in [
            name,
            index(&[top]),
            strings,
            global_subrs,
            charstrings,
            private,
            subrs,
            charset,
            encoding,
        ] {
            data.extend(part);
        }
        data
    }
}

/// An OpenType font with the `CFF ` table `cff` and the tables that CFF
/// outlines need.
fn sfnt(cff: &[u8], units_per_em: u16, advances: &[u16]) -> Vec<u8> {
    sfnt_with_outline_tag(b"CFF ", cff, units_per_em, advances)
}

fn sfnt_with_outline_tag(
    outline_tag: &[u8; 4],
    cff: &[u8],
    units_per_em: u16,
    advances: &[u16],
) -> Vec<u8> {
    let mut head = vec![0; 54];
    head[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5_u32.to_be_bytes());
    head[18..20].copy_from_slice(&units_per_em.to_be_bytes());
    let mut hhea = vec![0; 36];
    hhea[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    hhea[34..36].copy_from_slice(&u16::try_from(advances.len()).unwrap().to_be_bytes());
    let hmtx: Vec<u8> = advances
        .iter()
        .flat_map(|advance| [advance.to_be_bytes(), [0, 0]].concat())
        .collect();
    let mut maxp = 0x0000_5000_u32.to_be_bytes().to_vec();
    maxp.extend(u16::try_from(advances.len()).unwrap().to_be_bytes());
    let tables: [(&[u8; 4], &[u8]); 5] = [
        (outline_tag, cff),
        (b"head", &head),
        (b"hhea", &hhea),
        (b"hmtx", &hmtx),
        (b"maxp", &maxp),
    ];
    let mut data = b"OTTO\0\x05\0\0\0\0\0\0".to_vec();
    let mut offset = 12 + 16 * tables.len();
    for (tag, table) in tables {
        data.extend(tag);
        data.extend([0; 4]);
        data.extend(u32::try_from(offset).unwrap().to_be_bytes());
        data.extend(u32::try_from(table.len()).unwrap().to_be_bytes());
        offset += table.len().next_multiple_of(4);
    }
    for (_, table) in tables {
        data.extend(table);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    data
}

/// A miniature CFF2 font with two variation regions, a Private DICT that
/// selects a region set, and charstrings that blend and call a subroutine.
fn cff2() -> Vec<u8> {
    // Two variation data subtables (offsets 16 and 24), each addressing
    // one region. The region list at offset 32 describes one axis, with
    // peaks at +1 and -1.
    let store: [u8; 48] = [
        0, 1, 0, 0, 0, 32, 0, 2, 0, 0, 0, 16, 0, 0, 0, 24, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0,
        1, 0, 1, 0, 1, 0, 2, 0, 0, 64, 0, 64, 0, 192, 0, 192, 0, 0, 0,
    ];
    let private = [140, 22]; // 1 vsindex
    let index2 = |items: &[Vec<u8>]| [vec![0, 0], index(items)].concat();
    let globals = index2(&[type2("0 50 30 1 blend rlineto return")]);
    let glyphs = index2(&[
        type2("0 vsindex 10 20 1 blend 5 rmoveto 39 0 rlineto 1 vsindex -107 callgsubr"),
        type2("5 7 rmoveto -107 callgsubr 5 0 rlineto"),
    ]);
    let top_size = 23; // CharStrings, VarStore, and the Private DICT range.
    let glyphs_at = 5 + top_size + globals.len();
    let store_at = glyphs_at + glyphs.len();
    let private_at = store_at + 2 + store.len();
    let mut table = vec![2, 0, 5, 0, top_size as u8];
    table.extend(int(glyphs_at));
    table.push(17);
    table.extend(int(store_at));
    table.push(24);
    table.extend(int(private.len()));
    table.extend(int(private_at));
    table.push(18);
    table.extend(globals);
    table.extend(glyphs);
    table.extend(u16::try_from(store.len()).unwrap().to_be_bytes());
    table.extend(store);
    table.extend(private);
    table
}

#[test]
fn cff2_instances_draw_as_with_skrifa() {
    let synthetic = sfnt_with_outline_tag(b"CFF2", &cff2(), 1000, &[500, 530]);
    assert_eq!(compare_cff2(&synthetic), 2);
    let cantarell =
        include_bytes!("../../../../../fixtures/fonts/fontations/cantarell_vf_trimmed.ttf");
    assert!(compare_cff2(cantarell) > 0);
}

fn compare_cff2(data: &[u8]) -> u32 {
    use super::{RawFont, RawGlyphId, compare_drawing, draw_error};
    use crate::fonts::ps::CffOutlines;
    use crate::fonts::sfnt::{F2Dot14, FontRef};
    use skrifa::instance::{LocationRef, NormalizedCoord, Size};
    use skrifa::outline::{DrawSettings, OutlineGlyphCollection, OutlineGlyphFormat};

    let expected_font = RawFont::new(data).unwrap();
    let expected =
        OutlineGlyphCollection::with_format(&expected_font, OutlineGlyphFormat::Cff2).unwrap();
    let font = FontRef::new(data).unwrap();
    let outlines = CffOutlines::new(&font).unwrap();
    for coord in [-16384, -8192, 0, 4096, 16384] {
        let expected_coords = [NormalizedCoord::from_bits(coord)];
        let coords = [F2Dot14::from_bits(coord)];
        for glyph in 0..outlines.glyph_count() {
            let expected_glyph = expected.get(RawGlyphId::new(glyph)).unwrap();
            for size in SIZES {
                let settings = DrawSettings::unhinted(
                    size.map_or_else(Size::unscaled, Size::new),
                    LocationRef::new(&expected_coords),
                );
                compare_drawing(
                    false,
                    &|| format!("CFF2 glyph {glyph}, coordinate {coord}, size {size:?}"),
                    |pen| {
                        expected_glyph
                            .draw(settings, pen)
                            .map(|metrics| metrics.advance_width)
                    },
                    draw_error,
                    |pen| outlines.draw_at(GlyphId::new(glyph), size, &coords, pen),
                );
            }
        }
    }
    outlines.glyph_count()
}

/// Encrypts eexec or charstring data with the key `seed`.
fn encrypt(data: &[u8], mut seed: u32) -> Vec<u8> {
    data.iter()
        .map(|&plain| {
            let cipher = u32::from(plain) ^ (seed >> 8);
            seed = (cipher + seed).wrapping_mul(52845).wrapping_add(22719) & 0xFFFF;
            cipher as u8
        })
        .collect()
}

fn decrypt(data: &[u8], mut seed: u32) -> Vec<u8> {
    data.iter()
        .map(|&cipher| {
            let plain = u32::from(cipher) ^ (seed >> 8);
            seed = (u32::from(cipher) + seed)
                .wrapping_mul(52845)
                .wrapping_add(22719)
                & 0xFFFF;
            plain as u8
        })
        .collect()
}

const EEXEC_SEED: u32 = 55665;
const CHARSTRING_SEED: u32 = 4330;

/// How a Type 1 font is stored.
#[derive(Clone, Copy, Debug)]
pub(super) enum Form {
    /// PFA with the encrypted part in hexadecimal.
    Hex,
    /// PFA with the encrypted part in binary.
    Binary,
    /// PFB segments.
    Pfb,
}

/// A Type 1 font as its clear text and its decrypted private part, which
/// starts with four random bytes.
#[derive(Clone)]
pub(super) struct Type1Parts {
    pub(super) base: Vec<u8>,
    pub(super) private: Vec<u8>,
    pub(super) form: Form,
}

impl Type1Parts {
    /// Splits a PFA or PFB font.
    pub(super) fn from_font(data: &[u8]) -> Self {
        if data[0] == 0x80 {
            let mut base = None;
            let mut encrypted = Vec::new();
            let mut position = 0;
            while data[position + 1] != 3 {
                let length =
                    u32::from_le_bytes(data[position + 2..position + 6].try_into().unwrap());
                let segment = &data[position + 6..position + 6 + length as usize];
                match data[position + 1] {
                    1 if base.is_none() => base = Some(segment.to_vec()),
                    2 => encrypted.extend_from_slice(segment),
                    _ => {}
                }
                position += 6 + length as usize;
            }
            return Self {
                base: base.unwrap(),
                private: decrypt(&encrypted, EEXEC_SEED),
                form: Form::Pfb,
            };
        }
        let eexec = data
            .windows(17)
            .position(|window| window == b"currentfile eexec")
            .unwrap();
        let mut start = eexec + 17;
        while data[start].is_ascii_whitespace() {
            start += 1;
        }
        let digits: Vec<u8> = data[start..]
            .iter()
            .copied()
            .take_while(|c| c.is_ascii_hexdigit() || c.is_ascii_whitespace())
            .filter(u8::is_ascii_hexdigit)
            .collect();
        let encrypted: Vec<u8> = digits
            .chunks(2)
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()
                    << (4 * (2 - pair.len()))
            })
            .collect();
        Self {
            base: data[..start].to_vec(),
            private: decrypt(&encrypted, EEXEC_SEED),
            form: Form::Hex,
        }
    }

    /// The font in its form.
    pub(super) fn font(&self) -> Vec<u8> {
        let encrypted = encrypt(&self.private, EEXEC_SEED);
        let trailer = format!("\n{}cleartomark\n", "0".repeat(64).repeat(2));
        match self.form {
            Form::Hex => {
                let mut data = self.base.clone();
                for line in encrypted.chunks(32) {
                    for byte in line {
                        data.extend(format!("{byte:02x}").bytes());
                    }
                    data.push(b'\n');
                }
                data.extend(trailer.as_bytes());
                data
            }
            Form::Binary => [&self.base[..], &encrypted, trailer.as_bytes()].concat(),
            Form::Pfb => {
                let mut data = Vec::new();
                for (kind, segment) in [
                    (1, &self.base[..]),
                    (2, &encrypted[..]),
                    (1, trailer.as_bytes()),
                ] {
                    data.extend([0x80, kind]);
                    data.extend(u32::try_from(segment.len()).unwrap().to_le_bytes());
                    data.extend_from_slice(segment);
                }
                data.extend([0x80, 3]);
                data
            }
        }
    }

    /// Changes a few bytes or tokens of the clear text or the private part,
    /// or cuts one short, and returns the font in a random form.
    pub(super) fn mutate(&mut self, random: &mut Random) -> Vec<u8> {
        const TOKENS: &[&str] = &[
            " 0 ",
            " -1 ",
            " 8#17 ",
            " 36#zz ",
            " 1.5 ",
            " -0.001 ",
            " 1e3 ",
            " 2E-2 ",
            " 99999999999 ",
            " RD ",
            " -| ",
            " dup ",
            " put ",
            " def ",
            " end ",
            " array ",
            " /.notdef ",
            " /A ",
            " { ",
            " } ",
            " [ ",
            " ] ",
            " ( ",
            " ) ",
            " <",
            "> ",
            " << ",
            " >> ",
            "%",
            "\n",
            " /Subrs ",
            " /CharStrings ",
            " /Encoding ",
            " /FontMatrix ",
            " /lenIV ",
            " /WeightVector ",
            " StandardEncoding ",
            " ExpertEncoding ",
            " ISOLatin1Encoding ",
            " 256 ",
            " 4 ",
            " 100000 ",
            " eexec ",
            " \\",
        ];
        for _ in 0..1 + random.below(3) {
            let part = if random.below(3) == 0 {
                &mut self.base
            } else {
                &mut self.private
            };
            if part.is_empty() {
                continue;
            }
            let position = random.below(part.len());
            match random.below(6) {
                0 => part[position] = random.byte(),
                1 => part[position] = *random.pick(b"0123456789-.#/[]{}()<>% \n\r"),
                2 => {
                    let token = random.pick(TOKENS);
                    for (offset, byte) in token.bytes().enumerate() {
                        part.insert(position + offset, byte);
                    }
                }
                3 => {
                    let end = (position + 1 + random.below(8)).min(part.len());
                    part.drain(position..end);
                }
                4 => {
                    // A digit of a number, such as a count or a length.
                    if let Some(digit) = part[position..].iter().position(u8::is_ascii_digit) {
                        part[position + digit] = b'0' + random.below(10) as u8;
                    }
                }
                _ => part.truncate(position),
            }
        }
        self.form = *random.pick(&[Form::Hex, Form::Binary, Form::Pfb]);
        self.font()
    }
}

/// A Type 1 font with its charstrings and subroutines.
#[derive(Clone)]
struct Type1Builder {
    charstrings: Vec<(String, Vec<u8>)>,
    subrs: Vec<(u32, Vec<u8>)>,
    /// The random bytes before each charstring; negative for unencrypted
    /// charstrings.
    len_iv: i32,
    matrix: String,
    encoding: String,
    /// More entries of the clear text, such as a WeightVector.
    base: String,
    form: Form,
}

impl Default for Type1Builder {
    fn default() -> Self {
        Self {
            charstrings: Vec::new(),
            subrs: Vec::new(),
            len_iv: 4,
            matrix: "[0.001 0 0 0.001 0 0]".to_string(),
            encoding: "StandardEncoding".to_string(),
            base: String::new(),
            form: Form::Hex,
        }
    }
}

impl Type1Builder {
    fn charstring(&self, data: &[u8]) -> Vec<u8> {
        match usize::try_from(self.len_iv) {
            Ok(len_iv) => {
                let mut plain = vec![0x5A; len_iv];
                plain.extend_from_slice(data);
                encrypt(&plain, CHARSTRING_SEED)
            }
            Err(_) => data.to_vec(),
        }
    }

    fn parts(&self) -> Type1Parts {
        let base = format!(
            "%!PS-AdobeFont-1.0: Synthetic 001.000\n%%Title: Synthetic\n12 dict begin\n\
             /FontInfo 2 dict dup begin\n/Weight (Regular) readonly def\nend readonly def\n\
             /FontName /Synthetic def\n/PaintType 0 def\n/FontType 1 def\n\
             /FontMatrix {} readonly def\n/Encoding {} def\n\
             /FontBBox {{0 -200 1000 900}} readonly def\n{}\n\
             currentdict end\ncurrentfile eexec\n",
            self.matrix, self.encoding, self.base,
        );
        let mut private = vec![0x11, 0x22, 0x33, 0x44];
        private.extend(
            format!(
                "dup /Private 8 dict dup begin\n\
                 /RD{{string currentfile exch readstring pop}}executeonly def\n\
                 /ND{{noaccess def}}executeonly def\n/NP{{noaccess put}}executeonly def\n\
                 /lenIV {} def\n",
                self.len_iv
            )
            .bytes(),
        );
        if !self.subrs.is_empty() {
            private.extend(format!("/Subrs {} array\n", self.subrs.len()).bytes());
            for (number, data) in &self.subrs {
                let data = self.charstring(data);
                private.extend(format!("dup {number} {} RD ", data.len()).bytes());
                private.extend(data);
                private.extend(b" NP\n");
            }
            private.extend(b"ND\n");
        }
        private.extend(
            format!(
                "2 index /CharStrings {} dict dup begin\n",
                self.charstrings.len()
            )
            .bytes(),
        );
        for (name, data) in &self.charstrings {
            let data = self.charstring(data);
            private.extend(format!("/{name} {} RD ", data.len()).bytes());
            private.extend(data);
            private.extend(b" ND\n");
        }
        private.extend(
            b"end\nend\nreadonly put\nnoaccess put\ndup /FontName get exch definefont pop\n\
              mark currentfile closefile\n",
        );
        Type1Parts {
            base: base.into_bytes(),
            private,
            form: self.form,
        }
    }

    fn build(&self) -> Vec<u8> {
        self.parts().font()
    }
}

/// The glyph of the standard encoding's `code` in a CFF font with the
/// ISOAdobe charset, where glyphs are SIDs.
fn standard_glyph(code: u8) -> usize {
    usize::from(STANDARD_ENCODING[usize::from(code)])
}

/// Charstrings for every Type 2 operator and its edge cases, by name.
fn type2_programs() -> Vec<(&'static str, String)> {
    let programs: Vec<(&str, &str)> = vec![
        (
            "lines",
            "40 100 200 rmoveto 300 hlineto 200 vlineto -300 hlineto -200 vlineto endchar",
        ),
        (
            "line runs",
            "0 0 rmoveto 10 20 30 hlineto 10 20 30 40 vlineto 1 2 3 4 5 6 rlineto endchar",
        ),
        ("no moveto", "10 20 rlineto 1 2 3 4 5 6 rrcurveto"),
        (
            "curves",
            "0 0 rmoveto 10 20 30 40 50 60 rrcurveto 10 20 30 40 50 60 70 80 90 100 110 120 rrcurveto \
             5 10 20 30 40 hhcurveto 10 20 30 40 hhcurveto 10 20 30 40 50 60 70 80 hhcurveto \
             10 20 30 40 vvcurveto 5 10 20 30 40 vvcurveto 10 20 30 40 hvcurveto \
             10 20 30 40 50 hvcurveto 10 20 30 40 50 60 70 80 hvcurveto \
             10 20 30 40 50 60 70 80 90 hvcurveto 10 20 30 40 vhcurveto 10 20 30 40 50 vhcurveto \
             10 20 30 40 50 60 70 80 90 vhcurveto 1 2 3 4 5 6 7 8 rcurveline \
             1 2 3 4 5 6 7 8 9 10 rcurveline 1 2 3 4 5 6 7 8 rlinecurve \
             1 2 3 4 5 6 7 8 9 10 rlinecurve 1 2 3 rrcurveto 1 2 hhcurveto 1 2 3 4 5 6 7 rcurveline endchar",
        ),
        (
            "flex",
            "0 0 rmoveto 10 20 30 40 50 60 70 80 90 100 110 120 50 flex 10 20 30 40 50 60 70 hflex \
             10 20 30 40 50 60 70 80 90 hflex1 10 20 30 40 50 60 70 80 90 100 110 flex1 \
             10 50 30 60 50 70 70 80 90 100 110 flex1 -10 -50 -30 -60 -50 -70 -70 -80 -90 -100 -110 flex1 \
             1 2 3 flex 1 2 hflex endchar",
        ),
        (
            "hints",
            "10 20 30 40 hstemhm 50 60 70 80 vstemhm 1 2 3 4 hintmask #ff #f0 0 0 rmoveto 100 hlineto \
             cntrmask #aa #55 100 vlineto hintmask #0f #00 endchar",
        ),
        (
            "stems with width",
            "33 10 20 hstem 30 40 vstem 0 0 rmoveto 1 1 rlineto endchar",
        ),
        ("hintmask at end", "10 20 hstem hintmask"),
        (
            "many stems",
            "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 hstemhm hintmask #01 #02 #03 0 0 rmoveto endchar",
        ),
        (
            "moves",
            "77 10 hmoveto 20 vmoveto 5 6 rmoveto 100 hlineto 7 8 rmoveto 50 vlineto 9 hmoveto 3 vmoveto endchar",
        ),
        (
            "numbers",
            "0 0 rmoveto 1.5 -2.25 rlineto 30000 -30000 rlineto 0.0001 32767.99 rlineto \
             -1131 1131 -108 108 rlineto 107 -107 rlineto -32768 32767 rlineto endchar",
        ),
        (
            "div",
            "0 0 rmoveto 10 3 div 7 -2 div rlineto 1 0 div 0 0 div rlineto -5 0 div 1.5 0.25 div rlineto endchar",
        ),
        ("div underflow", "0 0 rmoveto 5 div endchar"),
        (
            "subroutines",
            "0 0 rmoveto -107 callsubr -106 callgsubr endchar",
        ),
        (
            "endchar in subroutine",
            "0 0 rmoveto -105 callsubr 999 999 rlineto",
        ),
        ("recursion", "0 0 rmoveto -104 callsubr endchar"),
        ("nesting 11", "0 0 rmoveto -102 callsubr endchar"),
        ("nesting 10", "0 0 rmoveto -101 callsubr endchar"),
        ("nesting 9", "0 0 rmoveto -100 callsubr endchar"),
        ("missing subroutine", "0 0 rmoveto 5000 callsubr endchar"),
        (
            "missing global subroutine",
            "0 0 rmoveto -2000 callgsubr endchar",
        ),
        ("subroutine without number", "callsubr"),
        (
            "return",
            "0 0 rmoveto 10 10 rlineto return 20 20 rlineto endchar",
        ),
        ("seac", "50 20 65 193 endchar"),
        ("seac with width", "300 50 20 65 193 endchar"),
        (
            "seac after path",
            "0 0 rmoveto 100 hlineto 50 20 65 194 endchar",
        ),
        ("nested seac", "0 0 66 194 endchar"),
        ("seac without glyph", "0 0 300 0 endchar"),
        ("seac with large code", "0 0 65 1000 endchar"),
        ("seac with negative code", "0 0 -1 65 endchar"),
        (
            "unknown operators",
            "0 0 rmoveto 1 2 #02 3 4 rlineto 1 2 #0c #63 5 6 rlineto #00 #11 endchar",
        ),
        ("escape at end", "0 0 rmoveto #0c"),
        ("vsindex", "0 0 rmoveto 1 vsindex endchar"),
        ("blend", "0 0 rmoveto 1 2 1 blend endchar"),
        ("short fixed", "0 0 rmoveto #ff #00"),
        ("short integer", "#1c #01"),
        ("short two-byte number", "#f7"),
        (
            "type 1 operators",
            "0 0 rmoveto #0d 10 10 rlineto #0c #07 #09 1 2 #0c #10 #0c #11 #0c #21 endchar",
        ),
        ("empty", ""),
        ("dotsection", "0 0 rmoveto dotsection 10 10 rlineto endchar"),
        (
            "zero lengths",
            "0 0 rmoveto 0 0 rlineto 0 0 rlineto 0 0 0 0 0 0 rrcurveto 0 hlineto 0 0 rmoveto endchar",
        ),
        ("operands left", "0 0 rmoveto 10 10 rlineto 5 5 5"),
        ("endchar operands", "0 0 rmoveto 10 10 rlineto 7 endchar"),
    ];
    let mut programs: Vec<(&str, String)> = programs
        .into_iter()
        .map(|(name, program)| (name, program.to_string()))
        .collect();
    programs.push((
        "stack full",
        format!("{} rlineto endchar", "1 ".repeat(48 * 10 + 33)),
    ));
    programs.push((
        "stack overflow",
        format!("{} rlineto endchar", "1 ".repeat(514)),
    ));
    programs
}

/// The subroutines that the Type 2 programs call.
fn type2_subrs() -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut subrs = vec![
        type2("10 20 rlineto -106 callsubr return"),
        type2("1 2 3 4 5 6 rrcurveto -107 callgsubr return"),
        type2("5 5 rlineto endchar"),
        type2("1 1 rlineto -104 callsubr return"),
        type2("hintmask #ff 1 1 rlineto return"),
    ];
    // A chain of subroutines 5 to 15, each calling the next.
    for subr in 5..15 {
        subrs.push(type2(&format!(
            "1 0 rlineto {} callsubr return",
            subr + 1 - 107
        )));
    }
    subrs.push(type2("1 1 rlineto return"));
    let global_subrs = vec![type2("7 7 rlineto return"), type2("-107 callsubr return")];
    (subrs, global_subrs)
}

/// A CFF font with the Type 2 programs and simple glyphs between them, so
/// that the glyphs of `seac` exist.
fn type2_font(programs: &[(&str, String)]) -> CffBuilder {
    let (subrs, global_subrs) = type2_subrs();
    let mut charstrings: Vec<Vec<u8>> = (0..200)
        .map(|glyph| {
            type2(&format!(
                "{glyph} 0 rmoveto 100 hlineto 50 vlineto -100 hlineto endchar"
            ))
        })
        .collect();
    charstrings[standard_glyph(66)] = type2("0 0 65 193 endchar");
    for (index, (_, program)) in programs.iter().enumerate() {
        charstrings[130 + index] = type2(program);
    }
    CffBuilder {
        charstrings,
        subrs,
        global_subrs,
        ..CffBuilder::default()
    }
}

#[test]
fn type2_charstrings_draw_as_with_read_fonts() {
    let programs = type2_programs();
    assert!(130 + programs.len() <= 200);
    let base = type2_font(&programs);
    // Widths from the Private DICT, a FontMatrix with another em and a skewed one.
    let variants = [
        (Vec::new(), Vec::new()),
        ([int(500), vec![20], int(30), vec![21]].concat(), Vec::new()),
        (
            Vec::new(),
            font_matrix(["0.0005", "0", "0", "0.0005", "0", "0"]),
        ),
        (
            Vec::new(),
            font_matrix(["0.001", "0.0002", "-0.0003", "0.001", "10", "-20"]),
        ),
    ];
    for (private, top) in variants {
        let builder = CffBuilder {
            private,
            top,
            ..base.clone()
        };
        let data = builder.build();
        assert_eq!(compare_cff(&data, &SIZES, false), 1);
        let advances: Vec<u16> = (0..200).map(|glyph| glyph * 3).collect();
        for units_per_em in [1000, 2048] {
            assert!(compare_outlines(
                &sfnt(&data, units_per_em, &advances),
                &SIZES,
                false
            ));
        }
    }

    // The comparisons cover the failures.
    let data = base.build();
    let font = CffFont::new(&data, 0).unwrap();
    let subfont = font.subfont(0).unwrap();
    let draw = |name: &str| {
        let index = programs
            .iter()
            .position(|(program, _)| *program == name)
            .unwrap();
        let glyph = GlyphId::new(130 + index as u32);
        font.draw(&subfont, glyph, None, &mut Recorder::default())
    };
    assert_eq!(draw("stack overflow"), Err(Error::StackOverflow));
    assert!(draw("stack full").is_ok());
    assert_eq!(
        draw("recursion"),
        Err(Error::CharstringNestingDepthLimitExceeded)
    );
    assert_eq!(
        draw("nesting 11"),
        Err(Error::CharstringNestingDepthLimitExceeded)
    );
    assert!(draw("nesting 9").is_ok());
    assert_eq!(draw("missing subroutine"), Err(Error::OutOfBounds));
    assert_eq!(draw("vsindex"), Err(Error::MissingBlendState));
    assert_eq!(
        draw("seac with large code"),
        Err(Error::InvalidSeacCode(1000))
    );
    // An accented glyph is drawn; one whose base is accented is not.
    let mut pen = Recorder::default();
    let index = programs
        .iter()
        .position(|(name, _)| *name == "seac")
        .unwrap();
    font.draw(&subfont, GlyphId::new(130 + index as u32), None, &mut pen)
        .unwrap();
    assert!(pen.0.len() > 8);
    assert_eq!(
        draw("nested seac"),
        Err(Error::CharstringNestingDepthLimitExceeded)
    );
}

#[test]
fn charstring_work_is_bounded() {
    let data = CffBuilder {
        charstrings: vec![vec![0; (1 << 20) + 1]],
        ..CffBuilder::default()
    }
    .build();
    let font = CffFont::new(&data, 0).unwrap();
    let subfont = font.subfont(0).unwrap();
    assert_eq!(
        font.draw(&subfont, GlyphId::new(0), None, &mut Recorder::default()),
        Err(Error::CharstringWorkLimitExceeded)
    );
}

/// Charstrings for every Type 1 operator and its edge cases, by glyph name.
fn type1_programs() -> Vec<(String, String)> {
    let mut flex = String::from("0 500 hsbw 100 100 rmoveto 0 1 callothersubr");
    for (dx, dy) in [
        (10, 0),
        (10, 5),
        (10, 5),
        (10, 0),
        (10, -5),
        (10, -5),
        (10, 0),
    ] {
        write!(flex, " {dx} {dy} rmoveto 0 2 callothersubr").unwrap();
    }
    flex.push_str(" 50 170 100 3 0 callothersubr pop pop setcurrentpoint 100 hlineto endchar");
    let programs = [
        (".notdef", "0 500 hsbw endchar"),
        (
            "A",
            "20 600 hsbw 0 0 rmoveto 300 700 rlineto 300 -700 rlineto closepath endchar",
        ),
        (
            "grave",
            "0 300 hsbw 50 600 rmoveto 100 -100 rlineto closepath endchar",
        ),
        (
            "acute",
            "0 300 hsbw 50 500 rmoveto 100 100 rlineto closepath endchar",
        ),
        ("B", "0 100 50 65 193 seac"),
        ("C", "10 0 0 66 194 seac"),
        ("seac-missing", "0 0 0 65 66 seac"),
        ("seac-code", "0 0 0 300 65 seac"),
        ("seac-notdef", "0 0 0 65 255 seac"),
        ("seac-negative", "0 0 0 -1 65 seac"),
        (
            "sbw",
            "10 20 600 30 sbw 0 0 rmoveto 100 hlineto 50 vlineto closepath endchar",
        ),
        (
            "curves",
            "0 500 hsbw 10 20 rmoveto 100 hlineto 100 vlineto 10 20 30 40 50 60 rrcurveto \
             10 20 30 40 hvcurveto 10 20 30 40 vhcurveto 5 hmoveto 5 vmoveto 1 2 rlineto closepath endchar",
        ),
        (
            "hints",
            "0 500 hsbw 10 20 hstem 30 40 vstem 1 2 3 4 5 6 hstem3 1 2 3 4 5 6 vstem3 dotsection \
             0 0 rmoveto 10 10 rlineto endchar",
        ),
        (
            "hint-replacement",
            "0 500 hsbw 4 1 3 callothersubr pop callsubr 10 10 rmoveto 5 5 rlineto endchar",
        ),
        (
            "blend",
            "0 500 hsbw 100 200 2 14 callothersubr pop 0 rmoveto 1 2 3 4 4 15 callothersubr pop pop rlineto \
             1 2 3 4 5 6 6 16 callothersubr pop pop pop 0 rmoveto \
             1 2 3 4 5 6 7 8 8 17 callothersubr pop pop pop pop rlineto rlineto \
             1 2 3 4 5 6 7 8 9 10 11 12 12 18 callothersubr pop pop pop pop pop pop rrcurveto endchar",
        ),
        (
            "blend-count",
            "0 500 hsbw 100 200 300 3 14 callothersubr pop 0 rmoveto endchar",
        ),
        (
            "div",
            "0 500 hsbw 0 0 rmoveto 100000 3 div 50000 7 div rlineto 1000000 2000000 div 0 rlineto 33000 32001 div 0 rlineto endchar",
        ),
        (
            "div-zero",
            "0 500 hsbw 1 0 div 0 rmoveto -7 0 div 0 rlineto endchar",
        ),
        ("div-underflow", "0 500 hsbw div endchar"),
        ("recursion", "0 500 hsbw 0 0 rmoveto 5 callsubr endchar"),
        ("subr-missing", "0 500 hsbw 0 0 rmoveto 50 callsubr endchar"),
        (
            "subr-negative",
            "0 500 hsbw 0 0 rmoveto -1 callsubr endchar",
        ),
        ("subr-chain", "0 500 hsbw 0 0 rmoveto 6 callsubr endchar"),
        (
            "othersubr-unknown",
            "0 500 hsbw 1 2 2 99 callothersubr pop pop rmoveto 1 0 98 callothersubr endchar",
        ),
        ("othersubr-short", "0 500 hsbw 5 callothersubr endchar"),
        (
            "flex-short",
            "0 500 hsbw 0 0 rmoveto 0 1 callothersubr 10 0 rmoveto 0 2 callothersubr 50 170 100 3 0 callothersubr pop pop setcurrentpoint endchar",
        ),
        (
            "setcurrentpoint",
            "0 500 hsbw 100 100 setcurrentpoint 10 10 rlineto endchar",
        ),
        ("no-hsbw", "0 0 rmoveto 10 10 rlineto endchar"),
        (
            "closepath",
            "0 500 hsbw 0 0 rmoveto 100 0 rlineto closepath 0 100 rlineto closepath closepath endchar",
        ),
        (
            "type2-operators",
            "0 500 hsbw 0 0 rmoveto 1 2 3 4 5 6 7 8 #18 10 20 30 40 #1b 1 2 #13 #ff 3 4 rlineto endchar",
        ),
        (
            "large-numbers",
            "0 500 hsbw 0 0 rmoveto 100000 -100000 rlineto 2147483647 0 rlineto -2147483648 0 rlineto endchar",
        ),
        ("empty", ""),
        ("operands-left", "0 500 hsbw 0 0 rmoveto 1 2 3"),
        ("pop-empty", "0 500 hsbw pop pop rmoveto endchar"),
    ];
    let mut programs: Vec<(String, String)> = programs
        .into_iter()
        .map(|(name, program)| (name.to_string(), program.to_string()))
        .collect();
    programs.push(("flex".to_string(), flex));
    programs.push((
        "stack-overflow".to_string(),
        format!("0 500 hsbw {} rlineto endchar", "1 ".repeat(514)),
    ));
    programs
}

fn type1_subrs() -> Vec<(u32, Vec<u8>)> {
    let mut subrs = vec![
        (0, type1("3 0 callothersubr pop pop setcurrentpoint return")),
        (1, type1("0 1 callothersubr return")),
        (2, type1("0 2 callothersubr return")),
        (3, type1("return")),
        (4, type1("10 20 hstem 30 40 vstem return")),
        (5, type1("1 1 rlineto 5 callsubr return")),
    ];
    for subr in 6..16 {
        subrs.push((
            subr,
            type1(&format!("1 0 rlineto {} callsubr return", subr + 1)),
        ));
    }
    subrs.push((16, type1("1 1 rlineto return")));
    subrs
}

fn type1_font() -> Type1Builder {
    Type1Builder {
        charstrings: type1_programs()
            .iter()
            .map(|(name, program)| (name.clone(), type1(program)))
            .collect(),
        subrs: type1_subrs(),
        base: "/WeightVector [0.25 0.75] def".to_string(),
        ..Type1Builder::default()
    }
}

#[test]
fn type1_charstrings_draw_as_with_read_fonts() {
    let base = type1_font();
    let variants = [
        (4, "[0.001 0 0 0.001 0 0]", Form::Hex),
        (-1, "[0.001 0 0 0.001 0 0]", Form::Pfb),
        (0, "[0.0005 0 0 0.0005 0 0]", Form::Binary),
        (4, "[0.001 0.0002 0 0.001 10 0]", Form::Pfb),
        (2, "[0.002 0 0 -0.002 0 0]", Form::Hex),
    ];
    for (len_iv, matrix, form) in variants {
        let builder = Type1Builder {
            len_iv,
            matrix: matrix.to_string(),
            form,
            ..base.clone()
        };
        println!("lenIV {len_iv}, matrix {matrix}, {form:?}");
        assert!(compare_type1(&builder.build(), &SIZES, false));
    }

    let data = base.build();
    let font = Type1Font::new(&data).unwrap();
    let programs = type1_programs();
    let draw = |name: &str| {
        let glyph = programs
            .iter()
            .position(|(program, _)| program == name)
            .unwrap();
        let mut pen = Recorder::default();
        font.draw(GlyphId::new(glyph as u32), None, &mut pen)
            .map(|_| pen.0.len())
    };
    // An accented glyph is drawn; one whose base is accented is not.
    assert!(draw("B").unwrap() > 6);
    assert_eq!(draw("C"), Err(Error::CharstringNestingDepthLimitExceeded));
    assert!(draw("flex").unwrap() > 3);
    assert!(draw("blend").is_ok());
    assert_eq!(draw("blend-count"), Err(Error::InvalidBlendArguments));
    assert_eq!(
        draw("recursion"),
        Err(Error::CharstringNestingDepthLimitExceeded)
    );
    assert_eq!(draw("subr-missing"), Err(Error::OutOfBounds));
    assert_eq!(draw("seac-code"), Err(Error::InvalidSeacCode(300)));
    assert_eq!(draw("stack-overflow"), Err(Error::StackOverflow));
}

/// A random Type 2 charstring that calls the given numbers of subroutines.
fn random_type2(random: &mut Random, subrs: usize, global_subrs: usize) -> Vec<u8> {
    let mut data = Vec::new();
    for _ in 0..random.below(48) {
        match random.below(16) {
            0..=6 => {
                let value = match random.below(8) {
                    0 => random.below(70_000) as i32 - 35_000,
                    1 => random.below(2400) as i32 - 1200,
                    _ => random.below(200) as i32 - 100,
                };
                push_int(&mut data, value, false);
            }
            7 => {
                data.push(255);
                data.extend((random.below(1 << 24) as i32 - (1 << 23)).to_be_bytes());
            }
            8..=12 => {
                let (name, bytes) = random.pick(TYPE2_OPERATORS);
                match *name {
                    "callsubr" => push_int(&mut data, random.below(subrs + 2) as i32 - 108, false),
                    "callgsubr" => {
                        push_int(
                            &mut data,
                            random.below(global_subrs + 2) as i32 - 108,
                            false,
                        );
                    }
                    "endchar" if random.below(4) == 0 => {
                        for code in [0, 0, 65 + random.below(3), 193 + random.below(3)] {
                            push_int(&mut data, code as i32, false);
                        }
                    }
                    _ => {}
                }
                data.extend_from_slice(bytes);
                if matches!(*name, "hintmask" | "cntrmask") {
                    for _ in 0..random.below(3) {
                        data.push(random.byte());
                    }
                }
            }
            13 => data.push(random.byte()),
            _ => data.extend_from_slice(&type2("0 0 rmoveto")),
        }
    }
    data
}

#[test]
fn random_type2_charstrings_draw_as_with_read_fonts() {
    let mut random = Random(0x6A09_E667_F3BC_C908);
    for round in 0..600 {
        println!("round {round}");
        let subr_count = random.below(24);
        let global_subr_count = random.below(12);
        let mut random_charstrings = |count: usize| -> Vec<Vec<u8>> {
            (0..count)
                .map(|_| random_type2(&mut random, subr_count, global_subr_count))
                .collect()
        };
        let mut builder = CffBuilder {
            subrs: random_charstrings(subr_count),
            global_subrs: random_charstrings(global_subr_count),
            charstrings: random_charstrings(40),
            ..CffBuilder::default()
        };
        // Base and accent glyphs for seac.
        for code in [65u8, 66, 67, 193, 194, 195] {
            let glyph = standard_glyph(code);
            if glyph < builder.charstrings.len() {
                continue;
            }
            builder
                .charstrings
                .resize(glyph + 1, type2("0 0 rmoveto 10 hlineto endchar"));
            builder.charstrings[glyph] = random_type2(&mut random, subr_count, global_subr_count);
        }
        if random.below(3) == 0 {
            builder.private = [
                int(random.below(1000)),
                vec![20],
                int(random.below(100)),
                vec![21],
            ]
            .concat();
        }
        let data = builder.build();
        assert_eq!(compare_cff(&data, &SIZES[..2], false), 1);
        if round % 4 == 0 {
            let advances = vec![500; random.below(250)];
            assert!(compare_outlines(
                &sfnt(&data, 1000, &advances),
                &SIZES[..2],
                false
            ));
        }
    }
}

/// A random Type 1 charstring that calls the given number of subroutines.
fn random_type1(random: &mut Random, subrs: usize) -> Vec<u8> {
    let mut data = Vec::new();
    if random.below(4) != 0 {
        data.extend(type1("0 500 hsbw"));
    }
    for _ in 0..random.below(40) {
        match random.below(16) {
            0..=6 => {
                let value = match random.below(8) {
                    0 => random.below(200_000) as i32 - 100_000,
                    1 => random.below(2400) as i32 - 1200,
                    _ => random.below(200) as i32 - 100,
                };
                push_int(&mut data, value, true);
            }
            7..=11 => {
                let (name, bytes) = random.pick(TYPE1_OPERATORS);
                match *name {
                    "callsubr" => push_int(&mut data, random.below(subrs + 2) as i32 - 1, true),
                    "callothersubr" => {
                        let othersubr =
                            *random.pick(&[0, 1, 2, 3, 12, 13, 14, 15, 16, 17, 18, 19, 99]);
                        let count = random.below(8);
                        for _ in 0..count {
                            push_int(&mut data, random.below(200) as i32 - 100, true);
                        }
                        push_int(&mut data, count as i32, true);
                        push_int(&mut data, othersubr, true);
                    }
                    "seac" => {
                        for code in [0, 0, 0, 65 + random.below(3), 193 + random.below(3)] {
                            push_int(&mut data, code as i32, true);
                        }
                    }
                    _ => {}
                }
                data.extend_from_slice(bytes);
            }
            12 => data.push(random.byte()),
            13 => data.extend(type1("0 1 callothersubr")),
            14 => data.extend(type1("0 2 callothersubr")),
            _ => data.extend(type1("50 10 20 3 0 callothersubr pop pop setcurrentpoint")),
        }
    }
    data
}

#[test]
fn random_type1_charstrings_draw_as_with_read_fonts() {
    let mut random = Random(0xBB67_AE85_84CA_A73B);
    let names = ["A", "B", "C", "grave", "acute", "circumflex"];
    for round in 0..600 {
        println!("round {round}");
        let subr_count = random.below(20);
        let mut builder = Type1Builder {
            subrs: (0..subr_count as u32)
                .map(|subr| (subr, random_type1(&mut random, subr_count)))
                .collect(),
            len_iv: *random.pick(&[4, -1]),
            form: *random.pick(&[Form::Hex, Form::Binary, Form::Pfb]),
            ..Type1Builder::default()
        };
        if random.below(2) == 0 {
            builder.base = "/WeightVector [0.5 0.3 0.2] def".to_string();
        }
        builder.charstrings = (0..30)
            .map(|glyph| {
                let name = names
                    .get(glyph)
                    .map_or_else(|| format!("g{glyph}"), |name| name.to_string());
                (name, random_type1(&mut random, subr_count))
            })
            .collect();
        assert!(compare_type1(&builder.build(), &SIZES[..2], false));
    }
}

/// A random charset of one of the three formats for `glyphs` glyphs.
fn random_charset(random: &mut Random, glyphs: usize) -> Vec<u8> {
    let format = random.below(4) as u8;
    let mut data = vec![format];
    let mut covered = 1;
    let sid = |random: &mut Random| -> u16 {
        match random.below(3) {
            0 => random.below(400) as u16,
            1 => random.below(0x1_0000) as u16,
            _ => 391 + random.below(20) as u16,
        }
    };
    let target = glyphs + random.below(4);
    while covered < target {
        match format {
            0 => {
                data.extend(sid(random).to_be_bytes());
                covered += 1;
            }
            1 => {
                let left = random.below(8) as u8;
                data.extend(sid(random).to_be_bytes());
                data.push(left);
                covered += usize::from(left) + 1;
            }
            _ => {
                let left = random.below(300) as u16;
                data.extend(sid(random).to_be_bytes());
                data.extend(left.to_be_bytes());
                covered += usize::from(left) + 1;
            }
        }
    }
    data
}

/// A random encoding of format 0 or 1, with or without supplements.
fn random_encoding(random: &mut Random) -> Vec<u8> {
    let format = random.below(2) as u8;
    let supplements = random.below(2) == 0;
    let mut data = vec![format | if supplements { 0x80 } else { 0 }];
    let count = random.below(12) as u8;
    data.push(count);
    for _ in 0..count {
        if format == 0 {
            data.push(random.below(256) as u8);
        } else {
            data.extend([random.below(256) as u8, random.below(8) as u8]);
        }
    }
    if supplements {
        let count = random.below(6) as u8;
        data.push(count);
        for _ in 0..count {
            data.push(random.below(256) as u8);
            data.extend((random.below(420) as u16).to_be_bytes());
        }
    }
    data
}

#[test]
fn random_cff_tables_read_as_with_read_fonts() {
    let mut random = Random(0x3C6E_F372_FE94_F82B);
    for round in 0..1000 {
        let glyphs = 1 + random.below(40);
        let builder = CffBuilder {
            charstrings: (0..glyphs)
                .map(|glyph| type2(&format!("{glyph} 0 rmoveto 10 hlineto endchar")))
                .collect(),
            strings: (0..random.below(30))
                .map(|string| format!("custom{string}").into_bytes())
                .collect(),
            charset: match random.below(5) {
                0 => None,
                1 => Some(Table::Predefined(random.below(3))),
                _ => Some(Table::Custom(random_charset(&mut random, glyphs))),
            },
            encoding: match random.below(4) {
                0 => None,
                1 => Some(Table::Predefined(random.below(2))),
                _ => Some(Table::Custom(random_encoding(&mut random))),
            },
            ..CffBuilder::default()
        };
        if round % 200 == 0 {
            println!("round {round}");
        }
        assert_eq!(compare_cff(&builder.build(), &[None], false), 1);
    }
}

/// Variants of each part of a Type 1 font's dictionaries.
const TYPE1_DICT_VARIANTS: [&[&str]; 6] = [
    // The encoding.
    &[
        "/Encoding StandardEncoding def",
        "/Encoding ExpertEncoding def",
        "/Encoding ISOLatin1Encoding def",
        "/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\n\
         dup 65 /A put\ndup 8#141 /grave put\ndup 300 /B put\ndup -1 /B put\ndup 66 /missing put\nreadonly def",
        "/Encoding 300 array dup 299 /A put dup 255 /B put readonly def",
        "/Encoding -5 array dup 1 /A put def",
        "/Encoding [ /.notdef /A /B /grave ] def",
        "/Encoding [ /A 5 /B ] def",
        "/Encoding UnknownEncoding def",
        "% /Encoding in a comment\n/Encoding 2 array dup 0 /A put dup 1 /g1 put def",
    ],
    // The font matrix.
    &[
        "/FontMatrix [0.001 0 0 0.001 0 0] readonly def",
        "/FontMatrix [1 0 0 1 0 0] readonly def",
        "/FontMatrix {0.000488 0 0 0.000488 0 0} readonly def",
        "/FontMatrix [0.001 0 0.0003 0.001 5.5 -7] readonly def",
        "/FontMatrix [1e-3 0 0 1E-3 0 0] readonly def",
        "/FontMatrix [0 0 0 0 0 0] readonly def",
        "/FontMatrix [0.001 0 0] readonly def",
        "/FontMatrix [0.001 0 0 -0.001 0 0] readonly def",
        "/FontMatrix [99999 0 0 0.001 0 0] readonly def",
    ],
    // Other entries of the clear text.
    &[
        "/FontBBox {0 -200 1000 900} readonly def /ItalicAngle -12.5 def",
        "/FontBBox [0 -200 1000.5 900] readonly def /IsFixedPitch true def",
        "/WeightVector [0.25 0.75] def /Weight (Bold) def /Weight (Light) def",
        "/WeightVector {1 0} def",
        "(a string with \\) and (nested) parens) <48656c6c6f> << /Key 1 >> /UnderlinePosition -100 def",
        "% a comment with eexec\n/FullName (Synthetic Regular) readonly def",
        "/Notice (unterminated",
    ],
    // lenIV.
    &[
        "",
        "/lenIV 4 def",
        "/lenIV -1 def",
        "/lenIV 0 def",
        "/lenIV x def",
    ],
    // Subroutines.
    &[
        "",
        "/Subrs 2 array\ndup 0 SUBR NP\ndup 1 SUBR NP\nND",
        "/Subrs 3 array\ndup 2 SUBR NP\ndup 0 SUBR NP\ndup 2 SUBR NP\nND",
        "/Subrs [ ] ND",
        "/Subrs 1 array\ndup 0 SUBR noaccess put\nND /Subrs 1 array\ndup 0 SUBR NP\nND",
        "/Subrs 1 array\ndup -1 SUBR NP\nND",
        "/Subrs 1 array\ndup 0 5 NP\nND",
    ],
    // Charstrings.
    &[
        "/CharStrings 4 dict dup begin\n/.notdef GLYPH ND\n/A GLYPH ND\n/grave GLYPH ND\n/B GLYPH ND\nend",
        "/CharStrings 3 dict dup begin\n/A GLYPH ND\n/.notdef GLYPH ND\n/A GLYPH ND\nend",
        "/CharStrings 2 dict dup begin\n/A GLYPH ND\n/B GLYPH ND\nend",
        "/CharStrings 2 dict dup begin\n/A GLYPH ND\nend /CharStrings 1 dict dup begin\n/B GLYPH ND\nend",
        "/CharStrings 2 dict dup begin\n/A GLYPH ND\nendx /B GLYPH ND\ndef",
        "/CharStrings 1 dict dup begin\nend",
        "/CharStrings 1 dict dup begin\n/A 5 ND\nend",
        "",
    ],
];

#[test]
fn random_type1_dictionaries_read_as_with_read_fonts() {
    let mut random = Random(0xA54F_F53A_5F1D_36F1);
    let glyph = |random: &mut Random| {
        *random.pick(&[
            "0 500 hsbw 10 10 rmoveto 100 hlineto 100 vlineto endchar",
            "0 500 hsbw 0 callsubr 1 callsubr endchar",
            "0 0 0 65 193 seac",
        ])
    };
    let mut read = 0;
    for round in 0..1500 {
        // The first variant of each part is valid and the most common.
        let parts: Vec<&str> = TYPE1_DICT_VARIANTS
            .iter()
            .map(|variants| match random.below(2) {
                0 => variants[0],
                _ => *random.pick(variants),
            })
            .collect();
        let len_iv = match parts[3] {
            "/lenIV -1 def" => -1,
            "/lenIV 0 def" => 0,
            _ => 4,
        };
        let builder = Type1Builder {
            len_iv,
            ..Type1Builder::default()
        };
        // The binary data of `SUBR` and `GLYPH`, encrypted for lenIV.
        let binary = |program: &str| {
            let data = builder.charstring(&type1(program));
            let mut entry = format!("{} RD ", data.len()).into_bytes();
            entry.extend(data);
            entry
        };
        let substitute = |text: &str, random: &mut Random| {
            let mut data = Vec::new();
            for (index, piece) in text.split("SUBR").enumerate() {
                if index > 0 {
                    data.extend(binary("1 1 rlineto return"));
                }
                for (index, piece) in piece.split("GLYPH").enumerate() {
                    if index > 0 {
                        data.extend(binary(glyph(random)));
                    }
                    data.extend(piece.bytes());
                }
            }
            data
        };
        let base = format!(
            "%!FontType1-1.0: Synthetic\n12 dict begin\n{}\n{}\n{}\ncurrentdict end\ncurrentfile eexec\r\n",
            parts[0], parts[1], parts[2],
        );
        let mut private = b"\x01\x02\x03\x04dup /Private 8 dict dup begin\n".to_vec();
        for part in &parts[3..] {
            private.extend(substitute(part, &mut random));
            private.push(b'\n');
        }
        private.extend(b"end\nmark currentfile closefile\n");
        let data = Type1Parts {
            base: base.into_bytes(),
            private,
            form: *random.pick(&[Form::Hex, Form::Binary, Form::Pfb]),
        }
        .font();
        if round % 300 == 0 {
            println!("round {round}");
        }
        read += usize::from(compare_type1(&data, &SIZES[..2], false));
    }
    assert!(read > 1500 / 4, "{read}");
}

#[test]
fn cff_data_cut_short_reads_as_with_read_fonts() {
    // Every prefix of a small font: each structure ends early somewhere.
    let mut builder = type2_font(&type2_programs()[..4]);
    builder.charstrings.truncate(8);
    builder.strings = vec![b"custom".to_vec()];
    builder.charset = Some(Table::Custom(vec![2, 0, 1, 0, 6]));
    builder.encoding = Some(Table::Custom(vec![0x80, 1, 65, 1, 66, 0, 1]));
    let data = builder.build();
    for length in 0..=data.len() {
        compare_cff(&data[..length], &SIZES[..2], true);
    }
}
