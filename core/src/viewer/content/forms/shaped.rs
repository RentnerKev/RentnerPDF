//! Form values whose glyphs depend on each other: right-to-left and Indic
//! scripts, combining marks and other text that needs the shaping engine.
//!
//! A [`Shape`] places the glyphs and the [`Writer`] puts them into the
//! appearance. In the browser the engine is in another module than the
//! reader that writes the file, so the two only share the types here.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::ops::Range;

use crate::data::Data;
use crate::fonts::sfnt::{GlyphId, Tag};
use crate::pdf::syntax::object::ObjRef;
use crate::pdf::text::{CidFont, Font};

use super::Error;
use super::appearance::{write_actual_text, write_code};
use super::export::Update;
use super::fonts::{Resource, embed};

/// How far the glyphs of a text depend on each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Need {
    /// One glyph per character is right.
    None,
    /// One glyph per character is readable: marks may be off their place.
    Marks,
    /// One glyph per character is wrong: joined or reordered letters, or
    /// text from right to left.
    Shaping,
}

impl Need {
    pub(super) fn of(text: &str) -> Self {
        text.chars().map(Self::of_char).max().unwrap_or(Self::None)
    }

    fn of_char(c: char) -> Self {
        match c {
            // Combining marks, variation selectors, Thai, Lao and
            // conjoining Hangul.
            '\u{300}'..='\u{36f}'
            | '\u{483}'..='\u{489}'
            | '\u{e00}'..='\u{eff}'
            | '\u{1100}'..='\u{11ff}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{3099}'..='\u{309a}'
            | '\u{a66f}'..='\u{a67d}'
            | '\u{a960}'..='\u{a97f}'
            | '\u{d7b0}'..='\u{d7ff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{fe20}'..='\u{fe2f}' => Self::Marks,
            // Hebrew, Arabic and their neighbors, Indic scripts, Tibetan and
            // Myanmar.
            '\u{590}'..='\u{dff}'
            | '\u{f00}'..='\u{109f}'
            // Philippine scripts, Khmer, Mongolian and Limbu to Vedic.
            | '\u{1700}'..='\u{1cff}'
            // Joiners and direction controls.
            | '\u{200c}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{a800}'..='\u{abff}'
            // Presentation forms of Hebrew and Arabic.
            | '\u{fb1d}'..='\u{fdff}'
            | '\u{fe70}'..='\u{feff}'
            | '\u{10800}'..='\u{11fff}'
            | '\u{16a40}'..='\u{16fff}'
            | '\u{1e000}'..='\u{1efff}' => Self::Shaping,
            _ => Self::None,
        }
    }
}

/// Whole font files that can shape text, in the order of their preference.
/// The subsets that PDF writers embed usually have neither the glyph forms
/// nor the tables for new text.
pub(in crate::viewer) struct FontFiles {
    pub(super) files: Vec<Data>,
    /// How many of the first files the application passed.
    pub(super) supplied: usize,
}

/// A value to shape, with lengths in points.
pub(in crate::viewer) struct Request {
    pub(super) text: String,
    pub(super) width: f32,
    pub(super) size: f32,
    pub(super) line_height: f32,
    pub(super) multiline: bool,
}

/// A line with its logical text.
#[derive(Debug, PartialEq)]
pub(in crate::viewer) struct Line {
    pub(super) text: String,
    pub(super) runs: Vec<Run>,
}

/// Glyphs of one font from left to right.
#[derive(Debug, PartialEq)]
pub(super) struct Run {
    pub(super) face: Face,
    /// The left edge in the line, in points.
    pub(super) x: f32,
    pub(super) glyphs: Vec<Glyph>,
}

/// One of the [`FontFiles`] at a position of its variation axes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Face {
    pub(super) file: usize,
    pub(super) coordinates: Vec<(Tag, f32)>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Glyph {
    pub(super) id: u16,
    /// The origin from the start of the run, in ems.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The bytes of the line's text that the glyph stands for.
    pub(super) text: Range<usize>,
}

/// Places the glyphs of values. The fonts stay the same for all of them.
pub(in crate::viewer) trait Shape {
    fn shape(&mut self, fonts: &FontFiles, request: &Request) -> Result<Vec<Line>, Error>;
}

/// Writes shaped lines and embeds the glyphs they use.
pub(super) struct Writer {
    pub(super) fonts: FontFiles,
    embedded: Vec<Embedded>,
}

struct Embedded {
    face: Face,
    reference: ObjRef,
    font: CidFont,
}

impl Writer {
    pub(super) fn new(fonts: FontFiles) -> Self {
        Self {
            fonts,
            embedded: Vec::new(),
        }
    }

    /// Writes the lines from `x` and the first `baseline` down.
    pub(super) fn write(
        &mut self,
        content: &mut String,
        lines: &[Line],
        request: &Request,
        (x, baseline): (f64, f64),
        update: &mut Update,
        resources: &mut BTreeSet<Resource>,
    ) -> Result<(), Error> {
        for (row, line) in lines.iter().enumerate() {
            if line.runs.is_empty() {
                continue;
            }
            let y = baseline - row as f64 * f64::from(request.line_height);
            // Several glyphs can stand for one character and the other way
            // round, so the text goes with them.
            write_actual_text(content, &line.text);
            content.push_str("0 g BT\n");
            for run in &line.runs {
                let font = self.embedded(&run.face, update)?;
                let resource = Resource::Composite(font.reference);
                resources.insert(resource);
                resource.write_name(content);
                let x = x + f64::from(run.x);
                let _ = write!(
                    content,
                    " {:.4} Tf 1 0 0 1 {x:.4} {y:.4} Tm\n[",
                    request.size
                );
                write_glyphs(content, &mut font.font, run, line, request.size)?;
            }
            content.push_str("ET\nEMC\n");
        }
        Ok(())
    }

    fn embedded(&mut self, face: &Face, update: &mut Update) -> Result<&mut Embedded, Error> {
        let index = match self.embedded.iter().position(|font| font.face == *face) {
            Some(index) => index,
            None => {
                let file = self.fonts.files.get(face.file).ok_or(Error::InvalidPdf)?;
                let font = Font::new_variable(file.clone(), 0, &face.coordinates)
                    .filter(Font::is_pure_cid)
                    .ok_or(Error::UnsupportedFont)?;
                self.embedded.push(Embedded {
                    face: face.clone(),
                    reference: update.reserve()?,
                    font: CidFont::new(font),
                });
                self.embedded.len() - 1
            }
        };
        self.embedded.get_mut(index).ok_or(Error::InvalidPdf)
    }

    pub(super) fn finish(&self, update: &mut Update) -> Result<(), Error> {
        self.embedded
            .iter()
            .try_for_each(|font| embed(&font.font, font.reference, update))
    }
}

/// Ends the array of a `TJ` operator that `content` has started.
fn write_glyphs(
    content: &mut String,
    font: &mut CidFont,
    run: &Run,
    line: &Line,
    size: f32,
) -> Result<(), Error> {
    // Where the advances of the PDF font lead, in ems.
    let mut cursor = 0.0_f32;
    let mut rise = 0.0_f32;
    let mut cluster = None;
    for glyph in &run.glyphs {
        let code = font.add_glyph(GlyphId::new(u32::from(glyph.id)));
        if code == 0 {
            return Err(Error::MissingFormGlyph);
        }
        // The first glyph of a cluster carries its text.
        if cluster != Some(&glyph.text) {
            cluster = Some(&glyph.text);
            if font.get_codepoints(code).is_none()
                && let Some(text) = line.text.get(glyph.text.clone())
                && !text.is_empty()
            {
                font.set_codepoints(code, text.to_owned(), None);
            }
        }
        if glyph.y != rise {
            rise = glyph.y;
            let _ = write!(content, "] TJ\n{:.4} Ts\n[", rise * size);
        }
        let adjustment = (cursor - glyph.x) * 1000.0;
        if adjustment.abs() >= 0.005 {
            let _ = write!(content, "{adjustment:.2}");
            cursor = glyph.x;
        }
        content.push('<');
        write_code(content, code);
        content.push('>');
        cursor += font.pdf_advance(code).unwrap_or(0.0) / 1000.0;
    }
    content.push_str("] TJ\n");
    if rise != 0.0 {
        content.push_str("0 Ts\n");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Need;

    #[test]
    fn scripts_need_shaping_as_far_as_their_glyphs_depend_on_each_other() {
        for (need, texts) in [
            (
                Need::None,
                &[
                    "",
                    "Zoë Łukasz",
                    "Ελλάδα",
                    "Москва",
                    "漢字かな",
                    "한글",
                    "€ – …",
                ][..],
            ),
            (
                Need::Marks,
                &["e\u{301}", "ไทย", "\u{1112}\u{1161}\u{11ab}"],
            ),
            (
                Need::Shaping,
                &["سلام", "Order שלום", "हिन्दी", "မြန်မာ", "ខ្មែរ", "\u{1e900}"],
            ),
        ] {
            for text in texts {
                assert_eq!(Need::of(text), need, "{text}");
            }
        }
    }
}
