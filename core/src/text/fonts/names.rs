//! The family that the weights of a font share, read from the names in its
//! file.
//!
//! A name table has room for a family with four styles: regular, italic, bold
//! and both (name IDs 1 and 2). Files with other weights call themselves a
//! family of their own there, such as `Poppins SemiBold`, and should state the
//! shared name in name ID 16. Many web fonts leave that out.

use crate::fonts::sfnt::{FontRef, Name, POSTSCRIPT_NAME};

const FAMILY: u16 = 1;
const STYLE: u16 = 2;
const TYPOGRAPHIC_FAMILY: u16 = 16;
const TYPOGRAPHIC_STYLE: u16 = 17;

/// The names of weights in font files, those that contain another one first.
const WEIGHTS: [(&str, u16); 19] = [
    ("extralight", 200),
    ("ultralight", 200),
    ("semilight", 350),
    ("demilight", 350),
    ("hairline", 100),
    ("thin", 100),
    ("light", 300),
    ("regular", 400),
    ("medium", 500),
    ("semibold", 600),
    ("demibold", 600),
    ("extrabold", 800),
    ("ultrabold", 800),
    ("demi", 600),
    ("bold", 700),
    ("extrablack", 950),
    ("ultrablack", 950),
    ("black", 900),
    ("heavy", 900),
];

/// The names of widths with their `font-stretch` percentage.
const WIDTHS: [(&str, f32); 8] = [
    ("ultracondensed", 50.0),
    ("extracondensed", 62.5),
    ("semicondensed", 87.5),
    ("condensed", 75.0),
    ("semiexpanded", 112.5),
    ("extraexpanded", 150.0),
    ("ultraexpanded", 200.0),
    ("expanded", 125.0),
];

const SLANTS: [&str; 6] = ["italic", "oblique", "ital", "obl", "it", ""];

/// Real names are far shorter. Longer ones are not split.
const MAX_NAME: usize = 256;

/// What a font file says about its family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FontNames {
    /// The family that all weights share.
    pub(super) family: String,
    /// The family of the file alone, if it is another one, such as
    /// `Poppins SemiBold`.
    pub(super) own_family: Option<String>,
    /// The weight, 1 to 1000.
    pub(super) weight: u16,
}

impl FontNames {
    /// `weight` and `stretch` are those of the `OS/2` table.
    pub(super) fn new(font: &FontRef<'_>, weight: u16, stretch: f32, is_variable: bool) -> Self {
        let names = font.name().ok();
        let text = |id| {
            names
                .and_then(|names: Name<'_>| names.english_or_first(id))
                .map(|name| name.to_string())
                .filter(|name| !name.trim().is_empty())
        };
        let shared = text(TYPOGRAPHIC_FAMILY);
        let own = if shared.is_none() { text(FAMILY) } else { None };
        let mut names = Self {
            family: String::new(),
            own_family: None,
            weight,
        };
        let style = if let Some(shared) = shared {
            names.family = shared;
            text(TYPOGRAPHIC_STYLE).and_then(|style| StyleName::parse(&style))
        } else if let Some(own) = own {
            let split = text(POSTSCRIPT_NAME).and_then(|postscript| {
                let is_bold = text(STYLE).is_some_and(|style| is_bold(&style));
                split_family(&own, &postscript, is_bold, (weight, stretch))
            });
            match split {
                Some((family, style)) => {
                    names.family = family.to_owned();
                    names.own_family = Some(own);
                    Some(style)
                }
                None => {
                    names.family = own;
                    None
                }
            }
        } else {
            None
        };
        if !is_variable && let Some(StyleName { weight: named, .. }) = style {
            names.weight = named.map_or(weight, |named| corrected_weight(named, weight));
        }
        names
    }
}

/// The weight and the width in the name of a style.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct StyleName {
    weight: Option<u16>,
    stretch: Option<f32>,
}

impl StyleName {
    /// Reads a name such as `SemiCondensed ExtraLight Italic`; `None` if it
    /// says something else, too, or nothing about the weight and the width.
    fn parse(name: &str) -> Option<Self> {
        let name = compact(name);
        SLANTS
            .iter()
            .find_map(|slant| Self::parse_upright(name.strip_suffix(slant)?))
    }

    fn parse_upright(mut name: &str) -> Option<Self> {
        let mut style = Self::default();
        while !name.is_empty() {
            let weight = WEIGHTS.iter().find_map(|&(word, weight)| {
                let rest = name.strip_prefix(word)?;
                style.weight.is_none().then_some((rest, weight))
            });
            if let Some((rest, weight)) = weight {
                (name, style.weight) = (rest, Some(weight));
                continue;
            }
            let (rest, stretch) = WIDTHS.iter().find_map(|&(word, stretch)| {
                let rest = name.strip_prefix(word)?;
                style.stretch.is_none().then_some((rest, stretch))
            })?;
            (name, style.stretch) = (rest, Some(stretch));
        }
        (style != Self::default()).then_some(style)
    }

    /// Whether the `OS/2` table says the same. The values at both ends vary
    /// there.
    fn fits(self, weight: u16, stretch: f32) -> bool {
        self.stretch.is_none_or(|named| named == stretch)
            && self.weight.is_none_or(|named| {
                named.abs_diff(weight) < 50
                    || (named <= 200 && weight <= 275)
                    || (named >= 900 && weight >= 800)
            })
    }
}

/// The weight of a file whose name says `named`. Thin files state 250 or 275
/// in `OS/2`, because old versions of Windows made text bold below that.
fn corrected_weight(named: u16, weight: u16) -> u16 {
    if named <= 200 && (250..=275).contains(&weight) {
        named
    } else {
        weight
    }
}

/// Splits a family name with a style at its end, such as `Poppins SemiBold`.
///
/// Families can be called like that, too, such as `Franklin Gothic Medium` or
/// `Archivo Black`. So the PostScript name must have the same style after its
/// hyphen (`Poppins-SemiBold`, but `ArchivoBlack-Regular`), and the weight and
/// the width must fit.
///
/// Such a family can have a bold style of its own, such as `Example-LightBold`
/// for the bold style of `Example Light`. Its weight is the one in `OS/2`.
fn split_family<'a>(
    family: &'a str,
    postscript: &str,
    is_bold: bool,
    (weight, stretch): (u16, f32),
) -> Option<(&'a str, StyleName)> {
    if family.len() > MAX_NAME {
        return None;
    }
    let style = compact(postscript.rsplit_once('-')?.1);
    family
        .match_indices(char::is_whitespace)
        .find_map(|(index, _)| {
            let (shared, own) = (family[..index].trim(), compact(&family[index..]));
            if shared.is_empty() || own.is_empty() {
                return None;
            }
            let rest = style.strip_prefix(own.as_str())?;
            let mut named = StyleName::parse(&own)?;
            if is_bold && weight >= 600 && self::is_bold(rest) {
                named.weight = None;
            } else if !SLANTS.contains(&rest) {
                return None;
            }
            named.fits(weight, stretch).then_some((shared, named))
        })
}

/// Whether a style within a family of four is `Bold` or `Bold Italic`.
fn is_bold(style: &str) -> bool {
    compact(style)
        .strip_prefix("bold")
        .is_some_and(|slant| SLANTS.contains(&slant))
}

/// The letters of a name without spaces and hyphens, in lower case.
fn compact(name: &str) -> String {
    name.chars()
        .filter(|character| !character.is_whitespace() && *character != '-')
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests;
