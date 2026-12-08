use super::super::WINDOW;
use super::InflateError;

/// The same window holds the pending output and history from the last emission.
pub(super) struct Output<F> {
    window: Vec<u8>,
    cursor: usize,
    emit: F,
}

impl<E, F: FnMut(&[u8]) -> Result<(), E>> Output<F> {
    pub(super) fn new(emit: F) -> Self {
        Self {
            window: Vec::new(),
            cursor: 0,
            emit,
        }
    }

    pub(super) fn start_block(&mut self) -> Result<(), E> {
        (self.emit)(&[])
    }

    pub(super) fn literal(&mut self, byte: u8) -> Result<(), E> {
        if self.cursor == self.window.len() {
            self.window.push(byte);
        } else {
            self.window[self.cursor] = byte;
        }
        self.advance(1)
    }

    pub(super) fn stored(&mut self, mut bytes: &[u8]) -> Result<(), E> {
        while !bytes.is_empty() {
            let count = bytes.len().min(WINDOW - self.cursor);
            let (chunk, rest) = bytes.split_at(count);
            if self.cursor == self.window.len() {
                self.window.extend_from_slice(chunk);
            } else {
                self.window[self.cursor..self.cursor + count].copy_from_slice(chunk);
            }
            self.advance(count)?;
            bytes = rest;
        }
        Ok(())
    }

    pub(super) fn copy(&mut self, distance: usize, mut len: usize) -> Result<(), InflateError<E>> {
        if distance == 0 || distance > self.window.len() {
            return Err(InflateError::Invalid);
        }

        while len != 0 {
            let start = self.cursor;
            let count = len.min(WINDOW - start);
            let source = (WINDOW + start - distance) % WINDOW;
            if start == self.window.len() {
                // Before the first wrap, append initialized bytes and stop
                // growing the history as soon as the first window is full.
                if distance == 1 {
                    self.window.resize(start + count, self.window[source]);
                } else {
                    let mut copied = distance.min(count);
                    self.window.extend_from_within(source..source + copied);
                    while copied < count {
                        let chunk = copied.min(count - copied);
                        self.window.extend_from_within(start..start + chunk);
                        copied += chunk;
                    }
                }
            } else if distance == 1 {
                let byte = self.window[source];
                self.window[start..start + count].fill(byte);
            } else {
                // Seed the match with up to one period from history, which may wrap.
                let mut copied = distance.min(count);
                let first = copied.min(WINDOW - source);
                self.window.copy_within(source..source + first, start);
                if first < copied {
                    self.window.copy_within(..copied - first, start + first);
                }
                // Extend overlapping matches using the bytes already copied.
                while copied < count {
                    let chunk = copied.min(count - copied);
                    self.window
                        .copy_within(start..start + chunk, start + copied);
                    copied += chunk;
                }
            }
            self.advance(count).map_err(InflateError::Output)?;
            len -= count;
        }
        Ok(())
    }

    fn advance(&mut self, count: usize) -> Result<(), E> {
        self.cursor += count;
        if self.cursor == WINDOW {
            self.flush()?;
        }
        Ok(())
    }

    /// Emits a full window during decoding, or the remaining prefix at the end.
    #[cold]
    pub(super) fn flush(&mut self) -> Result<(), E> {
        let count = std::mem::take(&mut self.cursor);
        if count == 0 {
            return Ok(());
        }
        (self.emit)(&self.window[..count])
    }
}
