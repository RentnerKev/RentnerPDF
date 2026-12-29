//! Shapes form values with the text engine and unpacks web fonts for them.

use crate::ErrorCode;
use crate::cancel::CancelToken;
use crate::display::Fill;
use crate::fonts::webfont::{UnpackError, WebFont};
use crate::ir::OverflowWrap;
use crate::limits::Limits;
use crate::text::{
    FontOrigin, FontRegistry, LineHeight, ParagraphStyle, RunCache, TextAlign, TextContext,
    TextWrapMode, Typesetter, WhiteSpaceCollapse,
};

use super::Error;
use super::shaped::{Align, Face, FontFiles, Glyph, Line, Request, Run, Shape};

const FILL: Fill = Fill {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    opacity: 1.0,
};

/// A font file of the application, unpacked if it is a web font. The writer
/// embeds the file in the PDF, so it needs the font inside.
pub(in crate::viewer) fn unpacked_font(data: Vec<u8>) -> Result<Vec<u8>, Error> {
    let Some(format) = WebFont::of(&data) else {
        return Ok(data);
    };
    format
        .unpack(&data, Limits::default().max_font_bytes)
        .map_err(|error| match error {
            UnpackError::Damaged => Error::UnsupportedFont,
            UnpackError::TooLarge(_) => Error::Limit,
        })
}

#[derive(Default)]
pub(in crate::viewer) struct EngineShaper {
    fonts: Option<Registered>,
}

struct Registered {
    registry: FontRegistry,
    /// The file of every registered font.
    files: Vec<usize>,
}

impl Registered {
    fn new(fonts: &FontFiles) -> Result<Self, Error> {
        let mut registry = FontRegistry::default();
        let mut files = Vec::with_capacity(fonts.files.len());
        for (index, file) in fonts.files.iter().enumerate() {
            let is_supplied = index < fonts.supplied;
            let origin = if is_supplied {
                FontOrigin::User
            } else {
                FontOrigin::Default
            };
            match registry.register(file.as_ref().to_vec(), origin) {
                Ok(_) => files.push(index),
                Err(_) if is_supplied => return Err(Error::UnsupportedFont),
                // A program in the document can be good enough to show it only.
                Err(_) => {}
            }
        }
        Ok(Self { registry, files })
    }
}

impl Shape for EngineShaper {
    fn shape(&mut self, fonts: &FontFiles, request: &Request) -> Result<Vec<Line>, Error> {
        let Registered { registry, files } = match &mut self.fonts {
            Some(fonts) => fonts,
            None => self.fonts.insert(Registered::new(fonts)?),
        };
        let style = ParagraphStyle {
            font_size: request.size,
            line_height: LineHeight::Points(request.line_height),
            max_width: request.width,
            text_align: match request.align {
                Align::Start => TextAlign::Start,
                Align::Center => TextAlign::Center,
                Align::Right => TextAlign::Right,
            },
            overflow_wrap: OverflowWrap::Anywhere,
            white_space_collapse: WhiteSpaceCollapse::Preserve,
            text_wrap_mode: if request.multiline {
                TextWrapMode::Wrap
            } else {
                TextWrapMode::NoWrap
            },
            ..ParagraphStyle::default()
        };
        let shaped = Typesetter::new(TextContext {
            fonts: registry,
            runs: &RunCache::new(0),
            limits: &Limits::default(),
            cancel: &CancelToken::new(),
            progress: &crate::progress::NO_PROGRESS,
            hyphenation: None,
        })
        .shape(&request.text, &style, None)
        .map_err(text_error)?;
        if !shaped.missing().is_empty() {
            return Err(Error::MissingFormGlyph);
        }
        let layout = shaped.lines(&style);
        let paragraph = layout.paragraph.as_deref().unwrap_or(&shaped.paragraph);
        let lines = layout.lines.iter().map(|line| {
            let mut text = String::new();
            let runs = paragraph
                .glyph_runs(line, 0.0, 0.0, FILL)
                .map_err(text_error)?
                .into_iter()
                .map(|run| {
                    let start = text.len();
                    text.push_str(&run.text);
                    let mut pen = 0.0;
                    let glyphs = run.glyphs.iter().map(|glyph| {
                        let x = pen + glyph.x_offset;
                        pen += glyph.advance;
                        let range = glyph.text();
                        Glyph {
                            id: glyph.id,
                            x,
                            y: glyph.y_offset,
                            text: start + range.start..start + range.end,
                        }
                    });
                    Ok(Run {
                        glyphs: glyphs.collect(),
                        face: Face {
                            file: *files.get(run.font.id.index()).ok_or(Error::InvalidPdf)?,
                            coordinates: run.font.coordinates(),
                        },
                        x: run.x,
                    })
                })
                .collect::<Result<_, Error>>()?;
            Ok(Line { text, runs })
        });
        lines.collect()
    }
}

fn text_error(error: crate::Error) -> Error {
    match error.code() {
        ErrorCode::LimitExceeded => Error::Limit,
        ErrorCode::Aborted => Error::Cancelled,
        ErrorCode::FontNotFound => Error::MissingFormFont,
        _ => Error::UnsupportedFont,
    }
}
