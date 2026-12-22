//! The text of pages whose fonts say only in their own tables, or in base `CMap`s of the file,
//! which characters they show.

use rentnerpdf::viewer::Document;

use crate::paint::{binary, page, render, stream};

/// The platform, the encoding and the mappings, sorted by code, of a `cmap` subtable.
type Subtable<'a> = (u16, u16, &'a [(u16, u16)]);

/// A TrueType font whose glyphs are boxes of increasing height.
#[derive(Default)]
struct BoxFont<'a> {
    cmaps: &'a [Subtable<'a>],
    /// The names of the glyphs after `.notdef`.
    names: Option<&'a [&'a str]>,
}

impl BoxFont<'_> {
    const GLYPHS: u16 = 5;

    fn build(&self) -> Vec<u8> {
        let head = words(&[
            1, 0, 0, 0, 0, 0, 0x5F0F, 0x3CF5, 0, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 500, 700, 0,
            8, 2, 1, 0,
        ]);
        let mut hhea = vec![0; 18];
        hhea[0] = 1;
        hhea[2] = 800;
        hhea[17] = Self::GLYPHS;
        let mut maxp = vec![0; 16];
        maxp[0] = 1;
        maxp[2] = Self::GLYPHS;
        maxp[3] = 4;
        maxp[4] = 1;
        maxp[7] = 2;

        let mut glyf = Vec::new();
        let mut loca = vec![0; 4];
        for glyph in 0..Self::GLYPHS {
            if glyph > 0 {
                let height = 100 * glyph;
                glyf.extend(words(&[1, 0, 0, 500, height, 3, 0, 0x0101, 0x0101]));
                glyf.extend(words(&[0, 500, 0, 500_u16.wrapping_neg()]));
                glyf.extend(words(&[0, 0, height, 0]));
            }
            loca.extend(u32::try_from(glyf.len()).unwrap().to_be_bytes());
        }

        let tables = [
            (b"cmap", self.cmap()),
            (b"glyf", glyf),
            (b"head", head),
            (b"hhea", words(&hhea)),
            (b"hmtx", words(&[600, 0].repeat(usize::from(Self::GLYPHS)))),
            (b"loca", loca),
            (b"maxp", words(&maxp)),
            (b"post", self.post()),
        ];
        let mut font = words(&[1, 0, 8, 128, 3, 0]);
        let mut offset = font.len() + 16 * tables.len();
        for (tag, table) in &tables {
            font.extend_from_slice(*tag);
            for value in [0, offset, table.len()] {
                font.extend(u32::try_from(value).unwrap().to_be_bytes());
            }
            offset += table.len().next_multiple_of(4);
        }
        for (_, table) in &tables {
            font.extend(table);
            font.resize(font.len().next_multiple_of(4), 0);
        }
        font
    }

    /// Each mapping is a segment of format 4.
    fn cmap(&self) -> Vec<u8> {
        let mut records = words(&[0, u16::try_from(self.cmaps.len()).unwrap()]);
        let mut subtables = Vec::new();
        for &(platform, encoding, mappings) in self.cmaps {
            let offset = 4 + 8 * self.cmaps.len() + subtables.len();
            records.extend(words(&[platform, encoding]));
            records.extend(u32::try_from(offset).unwrap().to_be_bytes());

            let mut codes: Vec<u16> = mappings.iter().map(|&(code, _)| code).collect();
            let mut deltas: Vec<u16> = mappings
                .iter()
                .map(|&(code, glyph)| glyph.wrapping_sub(code))
                .collect();
            codes.push(0xFFFF);
            deltas.push(1);
            let count = u16::try_from(codes.len()).unwrap();
            subtables.extend(words(&[4, 16 + 8 * count, 0, 2 * count, 0, 0, 0]));
            subtables.extend(words(&codes));
            subtables.extend(words(&[0]));
            subtables.extend(words(&codes));
            subtables.extend(words(&deltas));
            subtables.extend(words(&vec![0; codes.len()]));
        }
        records.extend(subtables);
        records
    }

    fn post(&self) -> Vec<u8> {
        let mut post = vec![0; 16];
        let Some(names) = self.names else {
            post[0] = 3;
            return words(&post);
        };
        post[0] = 2;
        post.push(Self::GLYPHS);
        // Names of the font come after the 258 standard ones, the first of which is `.notdef`.
        post.push(0);
        post.extend((1..Self::GLYPHS).map(|glyph| 257 + glyph));
        let mut post = words(&post);
        for name in (0..usize::from(Self::GLYPHS) - 1).map(|glyph| names.get(glyph).unwrap_or(&""))
        {
            post.push(u8::try_from(name.len()).unwrap());
            post.extend(name.as_bytes());
        }
        post
    }
}

fn words(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

/// A page that shows `codes`, given as hexadecimal digits, in a simple TrueType font.
fn simple_font_page(font: &BoxFont<'_>, flags: u32, entries: &str, codes: &str) -> Vec<u8> {
    page(
        "/Font << /F 5 0 R >>",
        &format!("BT /F 20 Tf 5 50 Td <{codes}> Tj ET"),
        &[
            &format!(
                "<< /Type /Font /Subtype /TrueType /BaseFont /Boxes /FontDescriptor 6 0 R {entries} >>"
            ),
            &format!(
                "<< /Type /FontDescriptor /FontName /Boxes /Flags {flags} /FontFile2 7 0 R >>"
            ),
            &binary("", &font.build()),
            &stream("", "2 beginbfchar <01> <0058> <21> <0059> endbfchar"),
        ],
    )
}

fn page_text(pdf: &[u8]) -> String {
    let document = Document::open(pdf.to_vec()).unwrap();
    let content = document.page_content(0).unwrap();
    content.text.iter().map(|run| run.text.as_str()).collect()
}

const SYMBOLIC: u32 = 4;
const NON_SYMBOLIC: u32 = 32;
/// Codes of a subset that numbers its glyphs, in the subtable for them.
const NUMBERED: Subtable<'_> = (1, 0, &[(1, 1), (2, 2), (3, 3)]);
const UNICODE: Subtable<'_> = (3, 1, &[(0x48, 1), (0x69, 2), (0xFB01, 3)]);

#[test]
fn embedded_true_type_fonts_tell_the_text_of_symbolic_codes() {
    let text = |font: BoxFont<'_>, codes| page_text(&simple_font_page(&font, SYMBOLIC, "", codes));
    let names: Option<&[&str]> = Some(&["H", "i.alt", "f_i"]);

    // By name, by character and, for the glyphs without a usable name, by both.
    assert_eq!(
        text(
            BoxFont {
                cmaps: &[NUMBERED],
                names
            },
            "010203"
        ),
        "Hifi"
    );
    let cmaps = &[NUMBERED, UNICODE];
    assert_eq!(text(BoxFont { cmaps, names: None }, "010203"), "Hi\u{FB01}");
    let cmaps = &[(0, 3, UNICODE.2), NUMBERED];
    assert_eq!(text(BoxFont { cmaps, names: None }, "010203"), "Hi\u{FB01}");
    let some = Some(&["H", "g2", "uniE003"][..]);
    let cmaps = &[NUMBERED, (3, 1, &[(0x21, 1), (0x69, 2), (0xFB01, 3)])];
    assert_eq!(text(BoxFont { cmaps, names: some }, "010203"), "Hi\u{FB01}");

    // The tables also correct codes that the standard encoding would read as other characters.
    let printable: &[(u16, u16)] = &[(0x21, 1), (0x22, 2), (0x23, 3)];
    let cmaps = &[(1, 0, printable)];
    assert_eq!(text(BoxFont { cmaps, names }, "212223"), "Hifi");

    // The first character of a glyph is the usual one.
    let cmaps = &[
        NUMBERED,
        (3, 1, &[(0x20, 1), (0x2D, 2), (0xA0, 1), (0xAD, 2)]),
    ];
    assert_eq!(text(BoxFont { cmaps, names: None }, "020102"), "- -");
}

#[test]
fn fonts_without_text_in_their_tables_keep_the_standard_encoding() {
    let text = |font: BoxFont<'_>, codes| page_text(&simple_font_page(&font, SYMBOLIC, "", codes));

    // Codes, private use characters and controls are no text.
    let symbol: &[(u16, u16)] = &[(0xF021, 1), (0xF022, 2), (0xF023, 3)];
    let private: &[(u16, u16)] = &[(1, 1), (2, 2), (0xE003, 3)];
    let names = Some(&["glyph1", "uniF002", "controlSTX"][..]);
    assert_eq!(
        text(
            BoxFont {
                cmaps: &[(3, 0, symbol)],
                names
            },
            "212223"
        ),
        "!\"#"
    );
    assert_eq!(
        text(
            BoxFont {
                cmaps: &[NUMBERED, (3, 1, private)],
                names
            },
            "010203"
        ),
        "\u{FFFD}\u{FFFD}\u{FFFD}"
    );
    // Codes without a glyph.
    assert_eq!(
        text(
            BoxFont {
                cmaps: &[NUMBERED, UNICODE],
                names
            },
            "0441"
        ),
        "\u{FFFD}A"
    );
}

#[test]
fn the_pdf_comes_before_the_tables_of_its_true_type_font() {
    let names = Some(&["A", "B", "C"][..]);
    let cmaps = &[
        (1, 0, &[(1, 1), (0x21, 2)][..]),
        (3, 1, &[(0x48, 1), (0x69, 2)]),
    ];
    let text = |flags, entries: &str, codes| {
        page_text(&simple_font_page(
            &BoxFont { cmaps, names },
            flags,
            entries,
            codes,
        ))
    };

    assert_eq!(text(SYMBOLIC, "/ToUnicode 8 0 R", "0121"), "XY");
    assert_eq!(text(SYMBOLIC, "/Encoding /WinAnsiEncoding", "0121"), "A!");
    for flags in [SYMBOLIC, NON_SYMBOLIC] {
        assert_eq!(
            text(flags, "/Encoding << /Differences [1 /H 33 /i] >>", "0121"),
            "Hi"
        );
    }
    // Without an encoding, the glyphs of a nonsymbolic font are selected by the standard one.
    assert_eq!(text(NON_SYMBOLIC, "", "4869"), "Hi");
    // Names that only number the glyphs.
    let numbers = "/Encoding << /Differences [1 /g1 /g2 /g3 /g200 /unknown] >>";
    assert_eq!(
        text(NON_SYMBOLIC, numbers, "0102030405"),
        "ABC\u{FFFD}\u{FFFD}"
    );
}

/// A page that shows the codes 1 to 3 in a composite font with the `streams` as its objects 9
/// and up: the encoding, the map to Unicode, and more.
fn composite_font_page(streams: &[String]) -> Vec<u8> {
    let font = BoxFont {
        cmaps: &[UNICODE],
        names: None,
    };
    let font = binary("", &font.build());
    let mut objects = vec![
        "<< /Type /Font /Subtype /Type0 /BaseFont /Boxes /Encoding 9 0 R /DescendantFonts [6 0 R] /ToUnicode 10 0 R >>",
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Boxes /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /DW 600 /CIDToGIDMap /Identity >>",
        "<< /Type /FontDescriptor /FontName /Boxes /Flags 4 /FontFile2 8 0 R >>",
        &font,
    ];
    objects.extend(streams.iter().map(String::as_str));
    page(
        "/Font << /F 5 0 R >>",
        "BT /F 20 Tf 5 50 Td <010203> Tj ET",
        &objects,
    )
}

#[test]
fn composite_fonts_use_the_base_cmaps_of_the_file() {
    let whole = composite_font_page(&[
        stream("", "3 begincidchar <01> 4 <02> 3 <03> 1 endcidchar"),
        stream(
            "",
            "3 beginbfchar <01> <0041> <02> <0062> <03> <0063> endbfchar",
        ),
    ]);
    assert_eq!(page_text(&whole), "Abc");

    for operator in ["", "/Base usecmap"] {
        let split = composite_font_page(&[
            stream(
                "/UseCMap 11 0 R",
                &format!("{operator} 1 begincidchar <01> 4 endcidchar"),
            ),
            stream(
                "/UseCMap 13 0 R",
                &format!("{operator} 1 beginbfchar <01> <0041> endbfchar"),
            ),
            // Each base refers back to the map that uses it.
            stream("/UseCMap 12 0 R", "2 begincidchar <01> 2 <02> 3 endcidchar"),
            stream("/UseCMap 9 0 R", "1 begincidchar <03> 1 endcidchar"),
            stream(
                "/UseCMap 10 0 R",
                "2 beginbfchar <02> <0062> <03> <0063> endbfchar",
            ),
        ]);
        assert_eq!(page_text(&split), "Abc");
        assert_eq!(render(&split, 2.0).rgba(), render(&whole, 2.0).rgba());
    }
}
