//! The IR path of a position in IR JSON, for decoding errors. serde_json
//! reports where it stopped reading (line and column); scanning the text up
//! to there gives the object keys and array indices around that position.
//! Valid documents never get here, so decoding itself tracks nothing.

use std::fmt::Write;

/// The path of the value serde_json read last before it stopped at `line`
/// and `column` (serde_json counts lines from 1 and columns as the bytes
/// read on the line), for example `pages[0].children[1].className`; `None`
/// at the top level.
pub(super) fn at(input: &[u8], line: usize, column: usize) -> Option<String> {
    let end = offset(input, line, column)?;
    let mut scanner = Scanner {
        input,
        index: 0,
        frames: Vec::new(),
    };
    while scanner.skip_whitespace() < end && scanner.token() {}
    scanner.path()
}

/// The byte offset of a serde_json position.
fn offset(input: &[u8], line: usize, column: usize) -> Option<usize> {
    let start = if line <= 1 {
        0
    } else {
        input
            .iter()
            .enumerate()
            .filter(|&(_, &byte)| byte == b'\n')
            .nth(line - 2)
            .map(|(index, _)| index + 1)?
    };
    start.checked_add(column).filter(|&end| end <= input.len())
}

/// A key or an index within an object or an array.
enum Segment {
    Key(String),
    Index(usize),
}

/// An object or an array being read, and the member being read in it.
struct Frame {
    array: bool,
    /// The next array index.
    next: usize,
    member: Option<Segment>,
    /// In an object, whether the next string is a key.
    expects_key: bool,
}

struct Scanner<'a> {
    input: &'a [u8],
    index: usize,
    frames: Vec<Frame>,
}

impl Scanner<'_> {
    /// Skips whitespace and returns where the next token starts.
    fn skip_whitespace(&mut self) -> usize {
        while self
            .input
            .get(self.index)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.index += 1;
        }
        self.index
    }

    /// Reads the token at the current position; `false` at the end.
    fn token(&mut self) -> bool {
        let start = self.index;
        let Some(&byte) = self.input.get(start) else {
            return false;
        };
        self.index += 1;
        match byte {
            b'{' | b'[' => {
                self.value();
                self.frames.push(Frame {
                    array: byte == b'[',
                    next: 0,
                    member: None,
                    expects_key: byte == b'{',
                });
            }
            b'}' | b']' => {
                self.frames.pop();
            }
            b':' => {}
            b',' => {
                if let Some(frame) = self.frames.last_mut() {
                    frame.member = None;
                    frame.expects_key = !frame.array;
                }
            }
            b'"' => {
                self.skip_string();
                match self.frames.last_mut() {
                    Some(frame) if frame.expects_key => {
                        let key = self.input.get(start..self.index).unwrap_or_default();
                        let key = serde_json::from_slice(key)
                            .unwrap_or_else(|_| String::from_utf8_lossy(key).into_owned());
                        frame.member = Some(Segment::Key(key));
                        frame.expects_key = false;
                    }
                    _ => self.value(),
                }
            }
            _ => {
                while self
                    .input
                    .get(self.index)
                    .is_some_and(|byte| !b",:]}\"[{".contains(byte) && !byte.is_ascii_whitespace())
                {
                    self.index += 1;
                }
                self.value();
            }
        }
        true
    }

    /// A value starts: in an array, it is the next element.
    fn value(&mut self) {
        if let Some(frame) = self.frames.last_mut()
            && frame.array
        {
            frame.member = Some(Segment::Index(frame.next));
            frame.next += 1;
        }
    }

    /// Skips the rest of a string after its opening quote.
    fn skip_string(&mut self) {
        while let Some(&byte) = self.input.get(self.index) {
            self.index += 1;
            match byte {
                b'\\' => self.index += 1,
                b'"' => return,
                _ => {}
            }
        }
    }

    fn path(&self) -> Option<String> {
        let mut path = String::new();
        for segment in self.frames.iter().filter_map(|frame| frame.member.as_ref()) {
            // Writing to a `String` cannot fail.
            let _ = match segment {
                Segment::Key(key) if path.is_empty() => write!(path, "{key}"),
                Segment::Key(key) => write!(path, ".{key}"),
                Segment::Index(index) => write!(path, "[{index}]"),
            };
        }
        (!path.is_empty()).then_some(path)
    }
}
