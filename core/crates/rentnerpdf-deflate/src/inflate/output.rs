use super::{Bytes, InflateError};
use crate::WINDOW;

/// The same window holds the pending output and history from the last emission.
pub(super) struct Output {
    window: Box<[u8]>,
    cursor: usize,
    wrapped: bool,
}

impl Output {
    pub(super) fn new() -> Self {
        Self {
            window: vec![0; WINDOW].into_boxed_slice(),
            cursor: 0,
            wrapped: false,
        }
    }

    pub(super) fn literal<E>(&mut self, byte: u8, emit: &mut Bytes<'_, E>) -> Result<(), E> {
        self.window[self.cursor] = byte;
        self.advance(1, emit)
    }

    pub(super) fn stored<E>(&mut self, mut bytes: &[u8], emit: &mut Bytes<'_, E>) -> Result<(), E> {
        while !bytes.is_empty() {
            let count = bytes.len().min(WINDOW - self.cursor);
            let (chunk, rest) = bytes.split_at(count);
            self.window[self.cursor..self.cursor + count].copy_from_slice(chunk);
            self.advance(count, emit)?;
            bytes = rest;
        }
        Ok(())
    }

    pub(super) fn copy<E>(
        &mut self,
        distance: usize,
        mut len: usize,
        emit: &mut Bytes<'_, E>,
    ) -> Result<(), InflateError<E>> {
        let history = if self.wrapped { WINDOW } else { self.cursor };
        if distance == 0 || distance > history {
            return Err(InflateError::Invalid);
        }

        while len != 0 {
            let start = self.cursor;
            let count = len.min(WINDOW - start);
            let source = (WINDOW + start - distance) % WINDOW;
            if distance == 1 {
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
            self.advance(count, emit).map_err(InflateError::Output)?;
            len -= count;
        }
        Ok(())
    }

    fn advance<E>(&mut self, count: usize, emit: &mut Bytes<'_, E>) -> Result<(), E> {
        self.cursor += count;
        if self.cursor == WINDOW {
            self.wrapped = true;
            self.flush(emit)?;
        }
        Ok(())
    }

    /// Emits a full window during decoding, or the remaining prefix at the end.
    pub(super) fn flush<E>(&mut self, emit: &mut Bytes<'_, E>) -> Result<(), E> {
        let count = std::mem::take(&mut self.cursor);
        if count == 0 {
            return Ok(());
        }
        emit(&self.window[..count])
    }
}
