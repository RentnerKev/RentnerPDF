use super::{Bytes, Stop, WINDOW};

/// The same window holds the pending output and history from the last emission.
pub(super) struct Output {
    window: Box<[u8]>,
    cursor: usize,
    wrapped: bool,
    adler: Option<Adler32>,
}

impl Output {
    pub(super) fn new(zlib: bool) -> Self {
        Self {
            window: vec![0; WINDOW].into_boxed_slice(),
            cursor: 0,
            wrapped: false,
            adler: zlib.then_some(Adler32 { a: 1, b: 0 }),
        }
    }

    pub(super) fn literal(&mut self, byte: u8, emit: &mut Bytes<'_>) -> Result<(), Stop> {
        self.window[self.cursor] = byte;
        self.advance(1, emit)
    }

    pub(super) fn stored(&mut self, mut bytes: &[u8], emit: &mut Bytes<'_>) -> Result<(), Stop> {
        while !bytes.is_empty() {
            let count = bytes.len().min(WINDOW - self.cursor);
            let (chunk, rest) = bytes.split_at(count);
            self.window[self.cursor..self.cursor + count].copy_from_slice(chunk);
            self.advance(count, emit)?;
            bytes = rest;
        }
        Ok(())
    }

    pub(super) fn copy(
        &mut self,
        distance: usize,
        mut len: usize,
        emit: &mut Bytes<'_>,
    ) -> Result<(), Stop> {
        let history = if self.wrapped { WINDOW } else { self.cursor };
        if distance == 0 || distance > history {
            return Err(Stop::Irregular);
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
            self.advance(count, emit)?;
            len -= count;
        }
        Ok(())
    }

    fn advance(&mut self, count: usize, emit: &mut Bytes<'_>) -> Result<(), Stop> {
        self.cursor += count;
        if self.cursor == WINDOW {
            self.wrapped = true;
            self.flush(emit)?;
        }
        Ok(())
    }

    /// Emits a full window during decoding, or the remaining prefix at the end.
    pub(super) fn flush(&mut self, emit: &mut Bytes<'_>) -> Result<(), Stop> {
        let count = std::mem::take(&mut self.cursor);
        if count == 0 {
            return Ok(());
        }
        let bytes = &self.window[..count];
        if let Some(adler) = &mut self.adler {
            adler.update(bytes);
        }
        emit(bytes)
    }

    pub(super) fn checksum(&self) -> u32 {
        self.adler
            .as_ref()
            .map_or(1, |adler| adler.b << 16 | adler.a)
    }
}

struct Adler32 {
    a: u32,
    b: u32,
}

impl Adler32 {
    fn update(&mut self, bytes: &[u8]) {
        const MODULUS: u32 = 65_521;
        // The worst-case sum for 5,552 bytes fits in u32 before reduction.
        for chunk in bytes.chunks(5_552) {
            for &byte in chunk {
                self.a += u32::from(byte);
                self.b += self.a;
            }
            self.a %= MODULUS;
            self.b %= MODULUS;
        }
    }
}
