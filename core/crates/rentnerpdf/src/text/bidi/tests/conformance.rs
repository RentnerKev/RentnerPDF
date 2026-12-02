//! The Unicode conformance tests of UAX #9 for the Unicode version of
//! ICU's data (18.0.0): `BidiTest.txt` (class sequences without
//! brackets, every paragraph direction) and `BidiCharacterTest.txt`
//! (characters, brackets included). Both check the resolved levels after
//! rule L1, with the whole paragraph as one line, and the visual order of
//! rule L2 (`visual_order`).
//!
//! The files (15 MB) are not vendored: CI downloads them from
//! unicode.org, checks their SHA-256 (`.github/workflows/ci.yml`) and runs
//! these tests with the directory in `RENTNERPDF_UCD_DIR`:
//!
//! ```text
//! RENTNERPDF_UCD_DIR=/path/to/ucd cargo test -p rentnerpdf --lib conformance -- --ignored
//! ```

use std::path::PathBuf;

use super::super::algorithm::{Class, resolve};
use super::super::{data, visual_order};

fn read(file: &str) -> String {
    let dir = std::env::var_os("RENTNERPDF_UCD_DIR")
        .expect("RENTNERPDF_UCD_DIR names the directory with the conformance files");
    let text = std::fs::read_to_string(PathBuf::from(dir).join(file)).expect("conformance file");
    let version = format!("# {}-18.0.0.txt", file.trim_end_matches(".txt"));
    assert!(
        text.starts_with(&version),
        "{file} is not the Unicode 18.0.0 version"
    );
    text
}

/// L1 over a paragraph as one line: separators, and whitespace and isolate
/// controls before them or at the end, take the paragraph level. Characters
/// removed by X9 do not interrupt such a sequence (UAX #9, 5.2).
fn line_levels(classes: &[Class], levels: &mut [u8], level: u8) {
    let mut trailing = true;
    for index in (0..classes.len()).rev() {
        match classes[index] {
            Class::S | Class::B => {
                levels[index] = level;
                trailing = true;
            }
            Class::WS
            | Class::FSI
            | Class::LRI
            | Class::RLI
            | Class::PDI
            | Class::BN
            | Class::LRE
            | Class::RLE
            | Class::LRO
            | Class::RLO
            | Class::PDF => {
                if trailing {
                    levels[index] = level;
                }
            }
            _ => trailing = false,
        }
    }
}

fn removed(class: Class) -> bool {
    matches!(
        class,
        Class::BN | Class::LRE | Class::RLE | Class::LRO | Class::RLO | Class::PDF
    )
}

/// The levels after L1 (`None` for characters removed by X9), the visual
/// order of the others and the first paragraph's level.
fn run(
    classes: &[Class],
    bracket: &dyn Fn(usize) -> Option<super::super::algorithm::Bracket>,
    default: Option<u8>,
) -> (Vec<Option<u8>>, Vec<usize>, u8) {
    let mut levels = Vec::new();
    let mut paragraphs = Vec::new();
    resolve(classes, bracket, default, &mut levels, &mut paragraphs);
    for paragraph in &paragraphs {
        let range = paragraph.chars.clone();
        line_levels(&classes[range.clone()], &mut levels[range], paragraph.level);
    }
    let shown: Vec<usize> = (0..classes.len())
        .filter(|&i| !removed(classes[i]))
        .collect();
    let shown_levels: Vec<u8> = shown.iter().map(|&i| levels[i]).collect();
    let order = visual_order(&shown_levels)
        .into_iter()
        .map(|i| shown[i])
        .collect();
    let levels = classes
        .iter()
        .zip(&levels)
        .map(|(&class, &level)| (!removed(class)).then_some(level))
        .collect();
    (
        levels,
        order,
        paragraphs.first().map_or(0, |paragraph| paragraph.level),
    )
}

fn parse_levels(field: &str) -> Vec<Option<u8>> {
    field
        .split_whitespace()
        .map(|level| (level != "x").then(|| level.parse().expect("level")))
        .collect()
}

fn parse_order(field: &str) -> Vec<usize> {
    field
        .split_whitespace()
        .map(|index| index.parse().expect("index"))
        .collect()
}

fn class_named(name: &str) -> Class {
    match name {
        "L" => Class::L,
        "R" => Class::R,
        "AL" => Class::AL,
        "EN" => Class::EN,
        "ES" => Class::ES,
        "ET" => Class::ET,
        "AN" => Class::AN,
        "CS" => Class::CS,
        "NSM" => Class::NSM,
        "BN" => Class::BN,
        "B" => Class::B,
        "S" => Class::S,
        "WS" => Class::WS,
        "ON" => Class::ON,
        "LRE" => Class::LRE,
        "LRO" => Class::LRO,
        "RLE" => Class::RLE,
        "RLO" => Class::RLO,
        "PDF" => Class::PDF,
        "LRI" => Class::LRI,
        "RLI" => Class::RLI,
        "FSI" => Class::FSI,
        "PDI" => Class::PDI,
        other => panic!("unknown class {other}"),
    }
}

#[test]
#[ignore = "needs the downloaded conformance files, see the module documentation"]
fn bidi_test() {
    let text = read("BidiTest.txt");
    let mut expected_levels = Vec::new();
    let mut expected_order = Vec::new();
    let (mut passed, mut failed) = (0usize, Vec::new());
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if let Some(levels) = line.strip_prefix("@Levels:") {
            expected_levels = parse_levels(levels);
        } else if let Some(order) = line.strip_prefix("@Reorder:") {
            expected_order = parse_order(order);
        } else if let Some((input, bitset)) = line.split_once(';') {
            let classes: Vec<Class> = input.split_whitespace().map(class_named).collect();
            let bitset = u8::from_str_radix(bitset.trim(), 16).expect("bitset");
            for (bit, default) in [(1, None), (2, Some(0)), (4, Some(1))] {
                if bitset & bit == 0 {
                    continue;
                }
                let (levels, order, _) = run(&classes, &|_| None, default);
                if levels == expected_levels && order == expected_order {
                    passed += 1;
                } else if failed.len() < 20 {
                    failed.push(format!(
                        "line {}: {line} ({default:?}): {levels:?} {order:?}",
                        number + 1
                    ));
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{passed} passed, failures:\n{}",
        failed.join("\n")
    );
    assert!(passed > 700_000, "{passed} cases");
}

#[test]
#[ignore = "needs the downloaded conformance files, see the module documentation"]
fn bidi_character_test() {
    let text = read("BidiCharacterTest.txt");
    let (mut passed, mut failed) = (0usize, Vec::new());
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let fields: Vec<&str> = line.split(';').collect();
        let [codes, direction, level, levels, order] = fields[..] else {
            continue;
        };
        let chars: Vec<char> = codes
            .split_whitespace()
            .map(|code| {
                char::from_u32(u32::from_str_radix(code, 16).expect("hex")).expect("scalar")
            })
            .collect();
        let classes: Vec<Class> = chars.iter().map(|&c| data::class(c)).collect();
        let default = match direction.trim() {
            "0" => Some(0),
            "1" => Some(1),
            _ => None,
        };
        let actual = run(&classes, &|index| data::bracket(chars[index]), default);
        let expected = (
            parse_levels(levels),
            parse_order(order),
            level.trim().parse().expect("paragraph level"),
        );
        if actual == expected {
            passed += 1;
        } else if failed.len() < 20 {
            failed.push(format!("line {}: {line}: {actual:?}", number + 1));
        }
    }
    assert!(
        failed.is_empty(),
        "{passed} passed, failures:\n{}",
        failed.join("\n")
    );
    assert!(passed > 90_000, "{passed} cases");
}
