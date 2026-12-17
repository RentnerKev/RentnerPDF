//! Carries form text between the WebAssembly modules of the browser: the
//! reader collects the values that need shaping, the layout module answers
//! them, and the reader writes the file with the answers.
//!
//! All numbers are 32-bit and little-endian. Texts and fonts follow their
//! length in bytes.

use std::collections::VecDeque;

use crate::fonts::sfnt::Tag;

use super::Error;
use super::shaped::{Face, FontFiles, Glyph, Line, Request, Run, Shape};

/// The reader's side. Without an answer, a value stays empty and becomes a
/// request; the file of such a pass is incomplete.
#[derive(Default)]
pub(in crate::viewer) struct Relay {
    requests: Vec<u8>,
    answers: VecDeque<Result<Vec<Line>, Error>>,
}

impl Relay {
    pub(in crate::viewer) fn with_answers(bytes: &[u8]) -> Result<Self, Error> {
        let mut input = Input(bytes);
        let mut answers = VecDeque::new();
        while !input.0.is_empty() {
            answers.push_back(match input.word()?.checked_sub(1) {
                Some(lines) => Ok(input.list(lines, Input::line)?),
                None => Err(Error::MissingFormGlyph),
            });
        }
        Ok(Self {
            requests: Vec::new(),
            answers,
        })
    }

    /// What [`answer`] needs; empty if every value had its answer.
    pub(in crate::viewer) fn into_requests(self) -> Vec<u8> {
        self.requests
    }
}

impl Shape for Relay {
    fn shape(&mut self, fonts: &FontFiles, request: &Request) -> Result<Vec<Line>, Error> {
        if let Some(answer) = self.answers.pop_front() {
            return answer;
        }
        let out = &mut self.requests;
        if out.is_empty() {
            word(out, fonts.files.len());
            word(out, fonts.supplied);
            for file in &fonts.files {
                bytes(out, file.as_ref());
            }
        }
        bytes(out, request.text.as_bytes());
        for value in [request.width, request.size, request.line_height] {
            number(out, value);
        }
        word(out, usize::from(request.multiline));
        Ok(Vec::new())
    }
}

/// The layout module's side: the answers to the requests of a [`Relay`].
#[cfg(any(rentnerpdf_layout_viewer, test))]
pub(in crate::viewer) fn answer(
    requests: &[u8],
    shaper: &mut impl Shape,
) -> Result<Vec<u8>, Error> {
    let mut input = Input(requests);
    let count = input.word()?;
    let fonts = FontFiles {
        supplied: input.word()?,
        files: input.list(count, |input| Ok(input.bytes()?.to_vec().into()))?,
    };
    let mut out = Vec::new();
    while !input.0.is_empty() {
        let request = Request {
            text: input.text()?,
            width: input.number()?,
            size: input.number()?,
            line_height: input.number()?,
            multiline: input.word()? != 0,
        };
        match shaper.shape(&fonts, &request) {
            Ok(lines) => {
                word(&mut out, lines.len() + 1);
                lines.iter().for_each(|line| write_line(&mut out, line));
            }
            Err(Error::MissingFormGlyph) => word(&mut out, 0),
            Err(error) => return Err(error),
        }
    }
    Ok(out)
}

#[cfg(any(rentnerpdf_layout_viewer, test))]
fn write_line(out: &mut Vec<u8>, line: &Line) {
    bytes(out, line.text.as_bytes());
    word(out, line.runs.len());
    for run in &line.runs {
        word(out, run.face.file);
        word(out, run.face.coordinates.len());
        for (tag, value) in &run.face.coordinates {
            out.extend(tag.get());
            number(out, *value);
        }
        number(out, run.x);
        word(out, run.glyphs.len());
        for glyph in &run.glyphs {
            word(out, usize::from(glyph.id));
            number(out, glyph.x);
            number(out, glyph.y);
            word(out, glyph.text.start);
            word(out, glyph.text.end);
        }
    }
}

// The input limits of both modules are far below 4 GiB.
fn word(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(value as u32).to_le_bytes());
}

fn number(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn bytes(out: &mut Vec<u8>, value: &[u8]) {
    word(out, value.len());
    out.extend_from_slice(value);
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn chunk(&mut self) -> Result<[u8; 4], Error> {
        let (chunk, rest) = self.0.split_first_chunk().ok_or(Error::InvalidPdf)?;
        self.0 = rest;
        Ok(*chunk)
    }

    fn word(&mut self) -> Result<usize, Error> {
        Ok(u32::from_le_bytes(self.chunk()?) as usize)
    }

    fn number(&mut self) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.chunk()?))
    }

    fn bytes(&mut self) -> Result<&'a [u8], Error> {
        let length = self.word()?;
        let (value, rest) = self.0.split_at_checked(length).ok_or(Error::InvalidPdf)?;
        self.0 = rest;
        Ok(value)
    }

    fn text(&mut self) -> Result<String, Error> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| Error::InvalidPdf)
    }

    /// Every item takes some of the input, which bounds a wrong `count`.
    fn list<T>(
        &mut self,
        count: usize,
        mut item: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        (0..count).map(|_| item(self)).collect()
    }

    fn line(&mut self) -> Result<Line, Error> {
        let text = self.text()?;
        let runs = self.word()?;
        let runs = self.list(runs, Self::run)?;
        Ok(Line { text, runs })
    }

    fn run(&mut self) -> Result<Run, Error> {
        let file = self.word()?;
        let coordinates = self.word()?;
        let coordinates = self.list(coordinates, |input| {
            Ok((Tag::new(&input.chunk()?), input.number()?))
        })?;
        let x = self.number()?;
        let glyphs = self.word()?;
        let glyphs = self.list(glyphs, |input| {
            Ok(Glyph {
                id: input.word()? as u16,
                x: input.number()?,
                y: input.number()?,
                text: input.word()?..input.word()?,
            })
        })?;
        Ok(Run {
            face: Face { file, coordinates },
            x,
            glyphs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers with one glyph per character, or not at all.
    struct Fake;

    impl Shape for Fake {
        fn shape(&mut self, fonts: &FontFiles, request: &Request) -> Result<Vec<Line>, Error> {
            assert_eq!((fonts.supplied, fonts.files.len()), (1, 2));
            assert_eq!(fonts.files[1].as_ref(), b"two");
            let glyphs = request.text.char_indices().map(|(start, c)| Glyph {
                id: c as u16,
                x: start as f32 * 0.5,
                y: -0.25,
                text: start..start + c.len_utf8(),
            });
            match request.text.as_str() {
                "?" => Err(Error::MissingFormGlyph),
                "!" => Err(Error::Limit),
                text => Ok(vec![Line {
                    text: text.to_owned(),
                    runs: vec![Run {
                        face: Face {
                            file: 1,
                            coordinates: vec![(Tag::new(b"wght"), 450.5)],
                        },
                        x: request.width,
                        glyphs: glyphs.collect(),
                    }],
                }]),
            }
        }
    }

    fn request(text: &str) -> Request {
        Request {
            text: text.to_owned(),
            width: 120.5,
            size: 12.0,
            line_height: 14.4,
            multiline: true,
        }
    }

    fn fonts() -> FontFiles {
        FontFiles {
            files: vec![b"one".to_vec().into(), b"two".to_vec().into()],
            supplied: 1,
        }
    }

    #[test]
    fn answers_reach_the_values_in_their_order() -> Result<(), Error> {
        let texts = ["سلام", "?", "Zoë"];
        let mut relay = Relay::default();
        for text in texts {
            assert_eq!(relay.shape(&fonts(), &request(text)), Ok(Vec::new()));
        }
        let answers = answer(&relay.into_requests(), &mut Fake)?;
        let mut relay = Relay::with_answers(&answers)?;
        for text in texts {
            assert_eq!(
                relay.shape(&fonts(), &request(text)),
                Fake.shape(&fonts(), &request(text))
            );
        }
        assert!(relay.into_requests().is_empty());
        Ok(())
    }

    #[test]
    fn errors_and_damaged_input_end_the_exchange() {
        let mut relay = Relay::default();
        let _ = relay.shape(&fonts(), &request("!"));
        let requests = relay.into_requests();
        assert_eq!(answer(&requests, &mut Fake), Err(Error::Limit));
        // The fonts alone are a valid list without requests.
        let fonts_end = 2 * 4 + 2 * (4 + 3);
        for end in (0..requests.len()).filter(|end| *end != fonts_end) {
            assert!(answer(&requests[..end], &mut Fake).is_err(), "{end}");
        }
        for bytes in [&[2_u8, 0, 0][..], &[255; 4], &[2, 0, 0, 0, 9, 0, 0, 0]] {
            assert!(Relay::with_answers(bytes).is_err());
        }
    }
}
