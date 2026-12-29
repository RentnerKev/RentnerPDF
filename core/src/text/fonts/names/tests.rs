use crate::fonts::sfnt::write::FontTables;
use crate::fonts::sfnt::{FontRef, Os2};
use crate::text::{FontId, FontOrigin, FontRegistry, FontStyle, ParagraphStyle};

const NOTO_SANS: &[u8] = include_bytes!("../../../../../web/src/fonts/NotoSans-Regular.ttf");

/// The names of a font file and its values in `OS/2`.
#[derive(Clone, Copy)]
struct File {
    family: &'static str,
    style: &'static str,
    shared: Option<(&'static str, &'static str)>,
    postscript: &'static str,
    weight: u16,
    width: u16,
}

const fn file(
    family: &'static str,
    style: &'static str,
    postscript: &'static str,
    weight: u16,
) -> File {
    File {
        family,
        style,
        shared: None,
        postscript,
        weight,
        width: 5,
    }
}

const fn with_shared(file: File, family: &'static str, style: &'static str) -> File {
    File {
        shared: Some((family, style)),
        ..file
    }
}

const fn with_width(file: File, width: u16) -> File {
    File { width, ..file }
}

/// The files of Poppins 5.3 from `@fontsource/poppins`, by weight.
const POPPINS: [(u16, File); 18] = [
    (100, file("Poppins Thin", "Regular", "Poppins-Thin", 250)),
    (
        100,
        file("Poppins Thin", "Italic", "Poppins-ThinItalic", 250),
    ),
    (
        200,
        file("Poppins ExtraLight", "Regular", "Poppins-ExtraLight", 275),
    ),
    (
        200,
        file(
            "Poppins ExtraLight",
            "Italic",
            "Poppins-ExtraLightItalic",
            275,
        ),
    ),
    (300, file("Poppins Light", "Regular", "Poppins-Light", 300)),
    (
        300,
        file("Poppins Light", "Italic", "Poppins-LightItalic", 300),
    ),
    (400, file("Poppins", "Regular", "Poppins-Regular", 400)),
    (400, file("Poppins", "Italic", "Poppins-Italic", 400)),
    (
        500,
        file("Poppins Medium", "Regular", "Poppins-Medium", 500),
    ),
    (
        500,
        file("Poppins Medium", "Italic", "Poppins-MediumItalic", 500),
    ),
    (
        600,
        file("Poppins SemiBold", "Regular", "Poppins-SemiBold", 600),
    ),
    (
        600,
        file("Poppins SemiBold", "Italic", "Poppins-SemiBoldItalic", 600),
    ),
    (700, file("Poppins", "Bold", "Poppins-Bold", 700)),
    (
        700,
        file("Poppins", "Bold Italic", "Poppins-BoldItalic", 700),
    ),
    (
        800,
        file("Poppins ExtraBold", "Regular", "Poppins-ExtraBold", 800),
    ),
    (
        800,
        file(
            "Poppins ExtraBold",
            "Italic",
            "Poppins-ExtraBoldItalic",
            800,
        ),
    ),
    (900, file("Poppins Black", "Regular", "Poppins-Black", 900)),
    (
        900,
        file("Poppins Black", "Italic", "Poppins-BlackItalic", 900),
    ),
];

/// Noto Sans with other names.
fn font(file: File) -> Vec<u8> {
    renamed(NOTO_SANS, file)
}

#[allow(clippy::expect_used, reason = "the font fixtures are valid")]
fn renamed(source: &[u8], file: File) -> Vec<u8> {
    let source = FontRef::new(source).expect("font fixture");
    let mut names = vec![(1, file.family), (2, file.style), (6, file.postscript)];
    if let Some((family, style)) = file.shared {
        names.extend([(16, family), (17, style)]);
    }
    let mut records = Vec::new();
    let mut strings = Vec::new();
    for (id, text) in &names {
        let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for field in [3, 1, 0x0409, *id, text.len() as u16, strings.len() as u16] {
            records.extend_from_slice(&u16::to_be_bytes(field));
        }
        strings.extend(text);
    }
    let count = names.len() as u16;
    let mut name = Vec::new();
    for field in [0, count, 6 + count * 12] {
        name.extend_from_slice(&u16::to_be_bytes(field));
    }
    name.extend(records);
    name.extend(strings);

    let mut tables = FontTables::default();
    for tag in source.table_tags() {
        tables.add(tag.get(), source.table_data(tag).unwrap_or_default());
    }
    let mut os2 = tables.get(b"OS/2").expect("OS/2").to_vec();
    os2[4..6].copy_from_slice(&file.weight.to_be_bytes());
    os2[6..8].copy_from_slice(&file.width.to_be_bytes());
    let slant = if file.style.contains("Italic") {
        Os2::ITALIC
    } else {
        0
    };
    os2[62..64].copy_from_slice(&slant.to_be_bytes());
    tables.add(b"name", name).add(b"OS/2", os2);
    tables.finish().expect("font file")
}

#[allow(clippy::expect_used, reason = "the renamed fonts are valid")]
fn registry(files: impl IntoIterator<Item = File>) -> FontRegistry {
    let mut fonts = FontRegistry::default();
    for file in files {
        fonts
            .register(font(file), FontOrigin::User)
            .expect("renamed font");
    }
    fonts
}

fn style(family: &str, weight: u16) -> ParagraphStyle {
    ParagraphStyle {
        font_family: vec![family.to_owned()],
        font_weight: weight,
        ..ParagraphStyle::default()
    }
}

fn faces(fonts: &FontRegistry, style: &ParagraphStyle) -> Vec<FontId> {
    let chain = fonts.font_chain(style);
    chain.faces.iter().map(|face| face.id).collect()
}

/// The index of the file that draws the text.
#[allow(clippy::expect_used, reason = "the registry has a font")]
fn chosen(fonts: &FontRegistry, style: &ParagraphStyle) -> usize {
    faces(fonts, style).first().expect("a font").index()
}

#[test]
fn files_with_a_weight_in_their_name_share_a_family() {
    let fonts = registry(POPPINS.map(|(_, file)| file));
    for (index, (weight, file)) in POPPINS.into_iter().enumerate() {
        let is_italic = file.style.contains("Italic");
        let style = ParagraphStyle {
            font_style: if is_italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
            ..style("poppins", weight)
        };
        assert_eq!(chosen(&fonts, &style), index, "{}", file.postscript);
    }
    for (info, (weight, file)) in fonts.infos().zip(POPPINS) {
        assert_eq!(
            (info.family(), info.weight()),
            ("Poppins", weight),
            "{}",
            file.postscript
        );
    }
}

#[test]
fn the_name_of_a_single_file_still_works() {
    let fonts = registry(POPPINS.map(|(_, file)| file));
    for (index, (_, file)) in POPPINS.into_iter().enumerate() {
        if file.style != "Regular" || file.family == "Poppins" {
            continue;
        }
        // Without a class for the weight, too.
        for weight in [400, 700] {
            let chosen = chosen(&fonts, &style(file.family, weight));
            assert_eq!(chosen, index, "{}", file.family);
        }
    }
}

#[test]
fn thin_and_extra_light_files_have_the_weight_of_their_name() {
    // As in the files of Noto Sans and Roboto Mono, both state 250.
    let thin = file("Noto Sans Thin", "Regular", "NotoSans-Thin", 250);
    let extra_light = file(
        "Noto Sans ExtraLight",
        "Regular",
        "NotoSans-ExtraLight",
        250,
    );
    let fonts = registry([
        with_shared(thin, "Noto Sans", "Thin"),
        with_shared(extra_light, "Noto Sans", "ExtraLight"),
    ]);
    assert_eq!(chosen(&fonts, &style("Noto Sans", 100)), 0);
    assert_eq!(chosen(&fonts, &style("Noto Sans", 200)), 1);
    // Another weight in the file is the weight.
    let light = file("A Light", "Regular", "A-Light", 290);
    let odd = with_shared(file("A Thin", "Regular", "A-Thin", 300), "A", "Thin");
    let weights: Vec<u16> = registry([light, odd])
        .infos()
        .map(|info| info.weight())
        .collect();
    assert_eq!(weights, [290, 300]);
}

#[test]
fn widths_belong_to_the_family_too() {
    let files = [
        file("A", "Regular", "A-Regular", 400),
        with_width(file("A Condensed", "Regular", "A-Condensed", 400), 3),
        with_width(
            file(
                "A SemiCondensed Black",
                "Italic",
                "A-SemiCondensedBlackItalic",
                900,
            ),
            4,
        ),
        // The family of the file is `B Condensed`: its name has no hyphen there.
        with_width(
            file("B Condensed Light", "Regular", "BCondensed-Light", 300),
            3,
        ),
    ];
    let fonts = registry(files);
    let families: Vec<&str> = fonts.infos().map(|info| info.family()).collect();
    assert_eq!(families, ["A", "A", "A", "B Condensed"]);
    let condensed = |stretch| ParagraphStyle {
        font_stretch: stretch,
        ..style("A", 400)
    };
    assert_eq!(chosen(&fonts, &condensed(100.0)), 0);
    assert_eq!(chosen(&fonts, &condensed(75.0)), 1);
    assert_eq!(chosen(&fonts, &condensed(87.5)), 2);
}

#[test]
fn families_that_are_called_like_a_weight_stay_apart() {
    let files = [
        // Windows has this family; its file states a normal weight.
        file(
            "Franklin Gothic Medium",
            "Regular",
            "FranklinGothic-Medium",
            400,
        ),
        // The PostScript name tells where the family ends.
        file("Archivo Black", "Regular", "ArchivoBlack-Regular", 900),
        file("Example Light", "Regular", "ExampleLight", 300),
        // The width does not fit.
        file("Example Condensed", "Regular", "Example-Condensed", 400),
        // Not the name of a weight.
        file("Example Black Sea", "Regular", "Example-BlackSea", 900),
        file("Sitka Text", "Regular", "Sitka-Text", 400),
        // Nothing is left for the family.
        file("Black", "Regular", "Black-Black", 900),
        file(" Black", "Regular", "-Black", 900),
        // A shared name is not split any further.
        with_shared(
            file("C Light Bold", "Regular", "CLight-Bold", 700),
            "C Light",
            "Bold",
        ),
    ];
    let families: Vec<String> = registry(files)
        .infos()
        .map(|info| info.family().to_owned())
        .collect();
    let expected = files.map(|file| file.shared.map_or(file.family, |(family, _)| family));
    assert_eq!(families, expected);
}

#[test]
fn other_weights_supply_characters_that_the_best_match_lacks() {
    let mut fonts = registry([
        file("Poppins", "Regular", "Poppins-Regular", 400),
        file("Poppins SemiBold", "Regular", "Poppins-SemiBold", 600),
        file("Other", "Regular", "Other-Regular", 400),
    ]);
    let order = |fonts: &FontRegistry, weight| -> Vec<usize> {
        let faces = faces(fonts, &style("Poppins", weight));
        faces.into_iter().map(FontId::index).collect()
    };
    assert_eq!(order(&fonts, 600), [1, 0, 2]);
    assert_eq!(order(&fonts, 400), [0, 1, 2]);
    // A family whose files share its name has only its best match, as before.
    let bold = font(file("Other", "Bold", "Other-Bold", 700));
    assert!(fonts.register(bold, FontOrigin::User).is_ok());
    assert_eq!(order(&fonts, 600), [1, 0, 3]);
}

#[test]
fn a_file_with_another_weight_keeps_a_common_name_in_use() {
    // Only the first file fits its name, but both are `Example Light`.
    let fonts = registry([
        file("Example Light", "Regular", "Example-Light", 300),
        file("Example Light", "Bold", "Example-LightBold", 600),
    ]);
    assert_eq!(chosen(&fonts, &style("Example", 700)), 0);
    assert_eq!(chosen(&fonts, &style("Example Light", 400)), 0);
    assert_eq!(chosen(&fonts, &style("Example Light", 700)), 1);
}

#[test]
fn the_first_file_sets_the_default_family() {
    let fonts = registry([
        file("Poppins SemiBold", "Regular", "Poppins-SemiBold", 600),
        file("Poppins", "Regular", "Poppins-Regular", 400),
    ]);
    let default = |weight| ParagraphStyle {
        font_family: Vec::new(),
        ..style("", weight)
    };
    assert_eq!(chosen(&fonts, &default(400)), 1);
    assert_eq!(chosen(&fonts, &default(600)), 0);
}

#[test]
fn a_warning_lists_a_family_once_with_its_weights() {
    let mut files = POPPINS.map(|(_, file)| file).to_vec();
    files.push(file("Other", "Regular", "Other-Regular", 400));
    let warning = registry(files).unregistered_warning("Popins Semibold");
    assert_eq!(
        warning.message(),
        "no font of the family `Popins Semibold` is registered, so the text uses `Poppins`; \
         registered families: `Poppins` (100, 200, 300, 400, 500, 600, 700, 800, 900), `Other` (400)"
    );
    assert_eq!(warning.suggestion(), Some("Poppins SemiBold"));
}

#[test]
fn compact_font_format_works_too() {
    let source = include_bytes!("../../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf");
    let light = file("Example Light", "Regular", "Example-Light", 300);
    let mut fonts = FontRegistry::default();
    assert!(
        fonts
            .register(renamed(source, light), FontOrigin::User)
            .is_ok()
    );
    let info = fonts
        .infos()
        .next()
        .map(|info| (info.family(), info.weight()));
    assert_eq!(info, Some(("Example", 300)));
}
