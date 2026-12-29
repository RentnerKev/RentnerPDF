//! Carries form text between the WebAssembly modules of the browser: the
//! reader collects the values that need shaping, the layout module answers
//! them, and the reader writes the file with the answers.
//!
//! All numbers are 32-bit and little-endian. Texts and fonts follow their
//! length in bytes.

use std::collections::VecDeque;

use crate::fonts::sfnt::Tag;

use super::super::input::Input;
use super::Error;
#[cfg(any(rentnerpdf_layout_viewer, test))]
use super::shaped::Align;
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
        word(out, request.align as usize);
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
            align: Align::new(input.word()? as u32),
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

impl Input<'_> {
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
mod tests;
